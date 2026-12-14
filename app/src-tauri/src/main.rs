#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use onedesk_service::store;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{Emitter, State};

/// At most one pairing listener at a time; starting a new one cancels (and unbinds) the old one.
#[derive(Default)]
struct Active(Mutex<Option<tokio::task::AbortHandle>>);

#[derive(Serialize)]
struct Peer { fp: String, label: String }

#[derive(Serialize, Clone)]
struct PairResult { ok: bool, fp: Option<String>, error: Option<String> }

#[tauri::command]
fn my_fingerprint() -> Result<String, String> { Ok(store::hex(&store::identity()?.fp)) }

#[tauri::command]
fn list_peers() -> Vec<Peer> { store::peers_labelled().into_iter().map(|(f, l)| Peer { fp: store::hex(&f), label: l }).collect() }

#[tauri::command]
fn remove_peer(fp: String) -> Result<bool, String> {
    store::remove_peer(&store::parse_fp(&fp).ok_or("bad fingerprint")?)
}

/// Show-a-code side. Returns the code immediately; the outcome arrives as a "pair-result" event.
#[tauri::command]
async fn start_pairing(app: tauri::AppHandle, active: State<'_, Active>, bind: Option<String>) -> Result<String, String> {
    if let Some(old) = active.0.lock().unwrap().take() { old.abort(); }
    tokio::time::sleep(std::time::Duration::from_millis(50)).await; // let the old socket close
    let (code, h) = onedesk_service::pair_host(&bind.unwrap_or_else(|| "0.0.0.0:24800".into()), "paired device".into(), 120)?;
    *active.0.lock().unwrap() = Some(h.abort_handle());
    tauri::async_runtime::spawn(async move {
        let r = match h.await { Ok(r) => r, Err(e) if e.is_cancelled() => return, Err(e) => Err(e.to_string()) };
        let _ = app.emit("pair-result", match r { Ok(f) => PairResult { ok: true, fp: Some(store::hex(&f)), error: None }, Err(e) => PairResult { ok: false, fp: None, error: Some(e) } });
    });
    Ok(code)
}

/// Type-a-code side.
#[tauri::command]
async fn pair_with(addr: String, code: String) -> Result<String, String> {
    onedesk_service::pair_with(&addr, &code, "paired device").await.map(|f| store::hex(&f))
}

fn main() {
    tauri::Builder::default()
        .manage(Active::default())
        .invoke_handler(tauri::generate_handler![my_fingerprint, list_peers, remove_peer, start_pairing, pair_with])
        .run(tauri::generate_context!())
        .expect("error while running OneDesk");
}
