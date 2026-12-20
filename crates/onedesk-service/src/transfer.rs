//! File transfer between paired devices. One QUIC bidirectional stream per file:
//! sender: [u16 name length][name][u64 size][bytes]; receiver answers one byte, 0 = saved.
use crate::{discovery, store, task::{run_thread, Handle, On}};
use onedesk_net::{pairing::Fingerprint, quic::{self, Trust}};
use std::{collections::HashMap, net::SocketAddr, path::{Path, PathBuf}, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub const PORT: u16 = 24804;
const CHUNK: usize = 256 * 1024;

/// Default folder for received files.
pub fn downloads() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| ".".into());
    home.join("Downloads").join("OneDesk")
}

/// The sender picks the name, so it must never be able to leave the folder or hit a device name.
pub fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let n: String = base.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).take(180).collect();
    let n = n.trim().trim_matches('.').trim().to_string();
    if n.is_empty() { return "file".into(); }
    let stem = n.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    if reserved { format!("_{n}") } else { n }
}

/// A sender's relative path ("folder/sub/file"), reduced to harmless components.
fn safe_parts(name: &str) -> Vec<String> {
    let mut v: Vec<String> = name.split(['/', '\\']).filter(|p| !p.is_empty() && *p != "." && *p != "..").map(safe_name).collect();
    if v.is_empty() { v.push("file".into()); }
    if v.len() > 32 { v.drain(..v.len() - 32); }
    v
}

/// Never overwrite: "a.txt", "a (1).txt", "a (2).txt"…
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() { return p; }
    let (stem, ext) = match name.rsplit_once('.') { Some((s, e)) if !s.is_empty() => (s, format!(".{e}")), _ => (name, String::new()) };
    (1..).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).unwrap()
}

/// `folders` maps the sender's top folder name to the new folder made for this connection.
async fn receive_one(mut tx: quinn::SendStream, mut rx: quinn::RecvStream, dir: &Path, folders: &mut HashMap<String, String>, on: &On) -> Result<(), String> {
    let e = |e: std::io::Error| e.to_string();
    let cut = |_| "transfer interrupted".to_string();
    let mut l = [0u8; 2]; rx.read_exact(&mut l).await.map_err(cut)?;
    let n = u16::from_be_bytes(l) as usize;
    if n > 4096 { return Err("bad file name".into()); }
    let mut name = vec![0u8; n]; rx.read_exact(&mut name).await.map_err(cut)?;
    let mut parts = safe_parts(&String::from_utf8_lossy(&name));
    let name = parts.pop().unwrap_or_default();
    let mut s = [0u8; 8]; rx.read_exact(&mut s).await.map_err(cut)?;
    let size = u64::from_be_bytes(s);
    tokio::fs::create_dir_all(dir).await.map_err(e)?;
    let mut dir = dir.to_path_buf();
    if let Some(top) = parts.first().cloned() {
        // A folder never merges into one that is already there.
        let made = folders.entry(top.clone()).or_insert_with(|| free_path(&dir, &top).file_name().unwrap().to_string_lossy().into_owned());
        dir.push(made);
        dir.extend(&parts[1..]);
        tokio::fs::create_dir_all(&dir).await.map_err(e)?;
    }
    let part = dir.join(format!("{}.part", uuid::Uuid::new_v4().simple()));
    let copy = async {
        let mut f = tokio::fs::File::create(&part).await.map_err(e)?;
        let (mut got, mut buf, mut shown) = (0u64, vec![0u8; CHUNK], 101u64);
        while got < size {
            let want = CHUNK.min((size - got) as usize);
            let Ok(Some(k)) = rx.read(&mut buf[..want]).await else { return Err("transfer interrupted".to_string()) };
            f.write_all(&buf[..k]).await.map_err(e)?;
            got += k as u64;
            let pct = got * 100 / size;
            if pct != shown { shown = pct; on("receiving", &format!("{pct}\t{name}")); }
        }
        f.flush().await.map_err(e)
    };
    if let Err(err) = copy.await { let _ = tokio::fs::remove_file(&part).await; return Err(err); }
    let dest = free_path(&dir, &name);
    tokio::fs::rename(&part, &dest).await.map_err(e)?;
    on("received", &dest.to_string_lossy());
    tx.write_all(&[0]).await.map_err(|e| e.to_string())?;
    tx.finish().map_err(|e| e.to_string())
}

/// Accept files from paired devices into `dir` until the handle is dropped.
pub fn start_receiver(bind: &str, dir: PathBuf, on: On) -> Result<Handle, String> {
    let id = store::identity()?;
    let bind: SocketAddr = bind.parse().map_err(|e| format!("bad address: {e}"))?;
    let on2 = on.clone();
    Ok(run_thread(on, move |mut stop| async move {
        let trust = Trust::pinned(store::peers());
        let ep = quic::endpoint(&id, trust.clone(), bind)?;
        let port = ep.local_addr().map(|a| a.port()).unwrap_or(0);
        let _ad = discovery::advertise("files", port, None).map_err(|e| eprintln!("discovery unavailable: {e}")).ok();
        on2("listening", "");
        loop {
            let inc = tokio::select! { i = ep.accept() => match i { Some(i) => i, None => break }, _ = stop.changed() => break };
            trust.set(store::peers()); // pairing and removals apply without a restart
            let (dir, on) = (dir.clone(), on2.clone());
            tokio::spawn(async move {
                let Ok(conn) = inc.await else { return };
                let mut folders = HashMap::new();
                while let Ok((tx, rx)) = conn.accept_bi().await {
                    if let Err(e) = receive_one(tx, rx, &dir, &mut folders, &on).await { on("failed", &e); }
                }
            });
        }
        ep.close(0u32.into(), b"");
        Ok(())
    }))
}

const MAX_FILES: usize = 20_000;

/// Files under `path` as (file, name to send). Links are skipped so nothing outside the folder is read.
fn collect(path: &Path, rel: String, depth: u32, out: &mut Vec<(PathBuf, String, u64)>) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.is_file() {
        if out.len() >= MAX_FILES { return Err(format!("too many files (over {MAX_FILES})")); }
        out.push((path.into(), rel, meta.len()));
    } else if meta.is_dir() && depth < 30 {
        for e in std::fs::read_dir(path).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            collect(&e.path(), format!("{rel}/{}", e.file_name().to_string_lossy()), depth + 1, out)?;
        }
    }
    Ok(())
}

async fn send_one(conn: &quinn::Connection, path: &Path, name: &str, size: u64, mut progress: impl FnMut(u64)) -> Result<(), String> {
    let mut file = tokio::fs::File::open(path).await.map_err(|e| e.to_string())?;
    let (mut tx, mut rx) = conn.open_bi().await.map_err(|e| e.to_string())?;
    let io = |e: quinn::WriteError| e.to_string();
    tx.write_all(&(name.len() as u16).to_be_bytes()).await.map_err(io)?;
    tx.write_all(name.as_bytes()).await.map_err(io)?;
    tx.write_all(&size.to_be_bytes()).await.map_err(io)?;
    let (mut sent, mut buf) = (0u64, vec![0u8; CHUNK]);
    while sent < size {
        let want = CHUNK.min((size - sent) as usize);
        let k = file.read(&mut buf[..want]).await.map_err(|e| e.to_string())?;
        if k == 0 { return Err("the file changed while sending".into()); }
        tx.write_all(&buf[..k]).await.map_err(io)?;
        sent += k as u64;
        progress(k as u64);
    }
    tx.finish().map_err(|e| e.to_string())?;
    let mut ack = [1u8];
    rx.read_exact(&mut ack).await.map_err(|_| "the other device did not confirm the file".to_string())?;
    if ack[0] == 0 { Ok(()) } else { Err("the other device could not save the file".into()) }
}

/// Send a file or a whole folder to the paired device `to`. `addr` = None finds it on the network.
pub async fn send_path(to: Fingerprint, path: &Path, addr: Option<SocketAddr>, progress: impl Fn(u64, u64)) -> Result<(), String> {
    let top = path.file_name().ok_or("no file name")?.to_string_lossy().into_owned();
    let mut list = vec![];
    collect(path, top, 0, &mut list)?;
    if list.is_empty() { return Err("there are no files to send".into()); }
    if list.iter().any(|f| f.1.len() > 4096) { return Err("a file path is too long".into()); }
    let total: u64 = list.iter().map(|f| f.2).sum();
    let ep = quic::endpoint(&store::identity()?, Trust::pinned([to]), "0.0.0.0:0".parse().unwrap())?;
    let cands = match addr { Some(a) => vec![a], None => discovery::find_async("files", None, Duration::from_secs(3)).await };
    let mut conn = None;
    for a in cands { if let Ok(Ok(c)) = tokio::time::timeout(Duration::from_secs(4), quic::dial(&ep, a)).await { conn = Some(c); break } }
    let conn = conn.ok_or("that device is not reachable (is OneDesk open on it?)")?;
    let mut sent = 0u64;
    for (file, name, size) in &list { send_one(&conn, file, name, *size, |k| { sent += k; progress(sent, total); }).await?; }
    conn.close(0u32.into(), b""); ep.close(0u32.into(), b"");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn hostile_names_stay_inside_the_folder() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("..\\..\\evil.exe"), "evil.exe");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name("C:x?.txt"), "C_x_.txt");
        assert_eq!(safe_name("con.txt"), "_con.txt");
        assert_eq!(safe_name("com1"), "_com1");
        assert_eq!(safe_name("রিপোর্ট.pdf"), "রিপোর্ট.pdf");
    }

    #[tokio::test]
    async fn sends_a_file_and_never_overwrites() {
        let _g = crate::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("onedesk-files-{}", uuid::Uuid::new_v4()));
        std::env::set_var("ONEDESK_DIR", &d);
        let me = store::identity().unwrap();
        store::add_peer(me.fp, "self").unwrap(); // one identity plays both roles
        let src = d.join("data.bin");
        let body: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &body).unwrap();
        let out = d.join("in");
        let got: Arc<Mutex<Vec<String>>> = Default::default();
        let g2 = got.clone();
        let _r = start_receiver("127.0.0.1:24871", out.clone(), Arc::new(move |s, p| if s == "received" { g2.lock().unwrap().push(p.into()) })).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let addr = Some("127.0.0.1:24871".parse().unwrap());
        for _ in 0..2 { send_path(me.fp, &src, addr, |_, _| {}).await.unwrap(); }
        assert_eq!(std::fs::read(out.join("data.bin")).unwrap(), body);
        assert_eq!(std::fs::read(out.join("data (1).bin")).unwrap(), body);
        assert_eq!(got.lock().unwrap().len(), 2);
        assert_eq!(safe_parts("../x/..\\..\\y"), ["x", "y"]);
        let folder = d.join("Photos");
        std::fs::create_dir_all(folder.join("2026")).unwrap();
        std::fs::write(folder.join("a.txt"), b"a").unwrap();
        std::fs::write(folder.join("2026").join("b.txt"), b"bb").unwrap();
        for _ in 0..2 { send_path(me.fp, &folder, addr, |_, _| {}).await.unwrap(); }
        for top in ["Photos", "Photos (1)"] {
            assert_eq!(std::fs::read(out.join(top).join("a.txt")).unwrap(), b"a");
            assert_eq!(std::fs::read(out.join(top).join("2026").join("b.txt")).unwrap(), b"bb");
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
