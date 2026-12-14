//! onedesk pair-host [bind-addr]              show a one-time code; accept ONE pairing attempt
//! onedesk pair <code>                        find the device showing that code automatically
//! onedesk pair <addr> <code>                 ... or give its address
//! onedesk host <bind-addr> [--side left|right|top|bottom]   (side of the host the client sits on; default right)
//! onedesk client <host-addr>
//! onedesk receive <bind-addr>               let a paired phone control this PC
//! onedesk name [new name]                   show or set this device's name
//! onedesk nearby                             list OneDesk devices on this network
//! onedesk peers | onedesk unpair <fingerprint-prefix>
//! SAFETY: while the cursor is on the client, the host's keyboard/mouse are swallowed.
//! Emergency exit: press Ctrl+Alt+Esc on the host. Unencrypted, unauthenticated: trusted LAN only.
use onedesk_service::store;
use onedesk_net::quic::{self, Trust};
use onedesk_core::Side;
use onedesk_proto::Msg;
use tokio::sync::mpsc;

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(|s| s.as_str()) {
        Some("name") => { match a.get(2) { Some(_) => match store::set_device_name(&a[2..].join(" ")) { Ok(n) => println!("This device is now called \"{n}\""), Err(e) => eprintln!("error: {e}") }, None => println!("{}", store::device_name()) } return; }
        Some("nearby") => {
            let found = onedesk_service::discovery::scan_async(std::time::Duration::from_secs(3)).await;
            if found.is_empty() { println!("no OneDesk devices found on this network"); }
            let paired: Vec<String> = store::peers().iter().map(|f| store::hex(f)[..8].to_string()).collect();
            for n in found { println!("{:<24} {:<8} {}{}", n.name, n.kind, n.addr, if paired.contains(&n.id) { "  (paired)" } else { "" }); }
            return;
        }
        _ => {}
    }
    if a.get(1).map(|s| s.as_str()) == Some("peers") { if let Err(e) = peers_cmd() { eprintln!("error: {e}"); } return; }
    let default_addr = match a.get(1).map(|s| s.as_str()) { Some("pair-host") | Some("host") => Some("0.0.0.0:24800"), Some("receive") => Some("0.0.0.0:24801"), Some("client") => Some("auto"), _ => None };
    let mut a = a;
    if let Some(d) = default_addr { if a.len() == 2 || a[2].starts_with("--") { a.insert(2, d.to_string()); } }
    let (Some(mode), Some(addr)) = (a.get(1), a.get(2)) else { eprintln!("usage: onedesk host <addr> [--side right] | onedesk client <addr>"); return; };
    let side = match a.iter().position(|x| x == "--side").and_then(|i| a.get(i + 1)).map(|s| s.as_str()) {
        Some("left") => Side::Left, Some("top") => Side::Top, Some("bottom") => Side::Bottom, _ => Side::Right };
    let r = match mode.as_str() { "host" => host(addr, side).await, "client" => client(addr).await,
        "pair-host" => pair_host(addr).await, "receive" => receive(addr).await, "unpair" => unpair(addr), "pair" => match a.get(3) { Some(code) => pair_with(addr, code).await, None => pair_auto(addr).await }, _ => Err("mode must be host or client".into()) };
    if let Err(e) = r { eprintln!("error: {e}"); std::process::exit(1); }
}

fn printer() -> onedesk_service::task::On {
    std::sync::Arc::new(|s, d| println!("{s} {d}"))
}

async fn host(bind: &str, side: Side) -> Result<(), String> {
    let _h = onedesk_service::sharing::start_host(bind, side, true, printer())?;
    println!("hosting on {bind}; client sits on the {side:?}. Emergency exit: Ctrl+Alt+Esc. Ctrl+C here to stop.");
    tokio::signal::ctrl_c().await.map_err(|e| e.to_string())
}

async fn client(addr: &str) -> Result<(), String> {
    let _h = onedesk_service::sharing::start_client(addr, true, printer())?;
    tokio::signal::ctrl_c().await.map_err(|e| e.to_string())
}

/// One-time code, ONE attempt: any failure ends pairing, so a code can't be brute-forced online.
async fn pair_host(bind: &str) -> Result<(), String> {
    let (code, h) = onedesk_service::pair_host(bind, 120)?;
    println!("Pairing code: {} {}   (listening on {bind}, one attempt, 2 min)", &code[..3], &code[3..]);
    let (fp, name) = h.await.map_err(|e| e.to_string())??;
    println!("Paired with {name}. Fingerprint {}...", &store::hex(&fp)[..16]);
    Ok(())
}

/// `onedesk pair <code>`: find the device showing that code on the LAN automatically.
async fn pair_auto(code: &str) -> Result<(), String> {
    println!("looking for a device showing that code...");
    let (fp, name) = onedesk_service::pair_auto(code).await?;
    println!("Paired with {name}. Fingerprint {}...", &store::hex(&fp)[..16]);
    Ok(())
}

async fn pair_with(addr: &str, code: &str) -> Result<(), String> {
    let (fp, name) = onedesk_service::pair_with(addr, code).await?;
    println!("Paired with {name}. Fingerprint {}...", &store::hex(&fp)[..16]);
    Ok(())
}

fn peers_cmd() -> Result<(), String> {
    for (fp, label) in store::peers_labelled() { println!("{}  {}", store::hex(&fp), label); }
    Ok(())
}

/// Revoke a paired device by fingerprint prefix (>= 8 hex chars). Restart the host afterwards.
fn unpair(prefix: &str) -> Result<(), String> {
    if prefix.len() < 8 { return Err("give at least 8 hex characters of the fingerprint (see `onedesk peers`)".into()); }
    let m: Vec<_> = store::peers().into_iter().filter(|f| store::hex(f).starts_with(prefix)).collect();
    match m.as_slice() { [f] => { store::remove_peer(f)?; println!("Removed. Restart the host to apply."); Ok(()) }, [] => Err("no such peer".into()), _ => Err("ambiguous prefix".into()) }
}

/// Apply everything the peer sends (reliable stream + datagrams) until it disconnects.
/// recv() is not cancel-safe, so the stream is read in its own task and we select on a channel.
async fn pump(conn: &quinn::Connection, mut rx: quinn::RecvStream, inj: &mut onedesk_input::Injector) {
    let (mtx, mut mrx) = mpsc::unbounded_channel();
    let reader = tokio::spawn(async move { while let Ok(m) = onedesk_net::recv(&mut rx).await { if mtx.send(m).is_err() { break; } } });
    loop {
        tokio::select! {
            m = mrx.recv() => match m { Some(m) => inj.apply(&m), None => break },
            d = conn.read_datagram() => match d { Ok(b) => if let Ok(m) = onedesk_proto::decode(&b) { inj.apply(&m) }, Err(_) => break },
        }
    }
    reader.abort();
}

/// `onedesk receive <bind>`: this PC is controlled by a paired phone (touchpad/keyboard).
async fn receive(bind: &str) -> Result<(), String> {
    let id = store::identity()?;
    let peers = store::peers();
    if peers.is_empty() { return Err("no paired devices: pair the phone first (`onedesk pair-host`)".into()); }
    let ep = quic::endpoint(&id, Trust::pinned(peers), bind.parse().map_err(|e| format!("bad address: {e}"))?)?;
    let _ad = onedesk_service::discovery::advertise("recv", ep.local_addr().map(|a| a.port()).unwrap_or(0), None).map_err(|e| eprintln!("discovery unavailable: {e}")).ok();
    let mut inj = onedesk_input::Injector::new()?;
    println!("receiving on {bind}: paired phones can now control this PC (close this window to stop)");
    while let Some(inc) = ep.accept().await {
        let Ok(conn) = inc.await else { continue };
        let Ok((_tx, mut rx)) = conn.accept_bi().await else { continue };
        let Ok(Msg::Hello { name, .. }) = onedesk_net::recv(&mut rx).await else { continue };
        println!("{name} connected: {}", conn.remote_address());
        pump(&conn, rx, &mut inj).await;
        let (k, b) = inj.held(); inj.release_all();
        println!("{name} left; released {k} keys, {b} buttons");
    }
    Ok(())
}
