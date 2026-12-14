use onedesk_service::store;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{Emitter, Manager, State};
use onedesk_proto::{Button, Os};
use onedesk_service::remote::Remote;
use tokio::sync::Mutex as AsyncMutex;

/// At most one pairing listener at a time; starting a new one cancels (and unbinds) the old one.
#[derive(Default)]
struct Active(Mutex<Option<tokio::task::AbortHandle>>);

#[derive(Serialize)]
struct Peer { fp: String, label: String }

#[derive(Serialize, Clone)]
struct PairResult { ok: bool, fp: Option<String>, name: Option<String>, error: Option<String> }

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
    let (code, h) = onedesk_service::pair_host(&bind.unwrap_or_else(|| "0.0.0.0:24800".into()), 120)?;
    *active.0.lock().unwrap() = Some(h.abort_handle());
    tauri::async_runtime::spawn(async move {
        let r = match h.await { Ok(r) => r, Err(e) if e.is_cancelled() => return, Err(e) => Err(e.to_string()) };
        let _ = app.emit("pair-result", match r { Ok((f, name)) => PairResult { ok: true, fp: Some(store::hex(&f)), name: Some(name), error: None }, Err(e) => PairResult { ok: false, fp: None, name: None, error: Some(e) } });
    });
    Ok(code)
}

/// Type-a-code side.
#[tauri::command]
async fn pair_with(addr: Option<String>, code: String) -> Result<String, String> {
    // No address: find the device showing this code on the local network.
    let r = match addr.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        Some(a) => onedesk_service::pair_with(a, &code).await,
        None => onedesk_service::pair_auto(&code).await,
    };
    r.map(|(_, name)| name) // the peer's device name
}

#[tauri::command]
fn get_device_name() -> String { store::device_name() }

#[tauri::command]
fn set_device_name(name: String) -> Result<String, String> { store::set_device_name(&name) }

#[derive(Serialize)]
struct NearbyDto { name: String, kind: String, id: String, os: String, addr: String, paired: bool }

/// OneDesk devices on the same network right now (excluding this one).
#[tauri::command]
async fn nearby() -> Vec<NearbyDto> {
    let paired: Vec<String> = store::peers().iter().map(|f| store::hex(f)[..8].to_string()).collect();
    onedesk_service::discovery::scan_async(std::time::Duration::from_millis(1800)).await.into_iter()
        .map(|n| NearbyDto { paired: paired.contains(&n.id), name: n.name, kind: n.kind, id: n.id, os: n.os, addr: n.addr.to_string() }).collect()
}

/// Keeps this app visible to other devices on the network while it runs.
struct Presence(Mutex<Option<onedesk_service::discovery::Advert>>);

#[derive(Default)]
struct RemoteState(AsyncMutex<Option<Remote>>);

fn this_os() -> Os {
    if cfg!(target_os = "android") { Os::Android } else if cfg!(target_os = "ios") { Os::Ios }
    else if cfg!(target_os = "macos") { Os::MacOs } else if cfg!(target_os = "linux") { Os::Linux } else { Os::Windows }
}

/// Phone-as-remote: connect to a paired PC that is running `onedesk receive`.
#[tauri::command]
async fn remote_connect(st: State<'_, RemoteState>, addr: Option<String>) -> Result<(), String> {
    let r = Remote::connect(addr.as_deref().unwrap_or(""), this_os()).await?;
    if let Some(old) = st.0.lock().await.replace(r) { old.close(); }
    Ok(())
}

#[tauri::command]
async fn remote_disconnect(st: State<'_, RemoteState>) -> Result<(), String> {
    if let Some(r) = st.0.lock().await.take() { r.close(); }
    Ok(())
}

#[derive(Serialize)]
struct RemoteStatus { connected: bool, rtt_ms: u64 }

#[tauri::command]
async fn remote_status(st: State<'_, RemoteState>) -> Result<RemoteStatus, String> {
    Ok(match st.0.lock().await.as_ref() { Some(r) if r.is_open() => RemoteStatus { connected: true, rtt_ms: r.rtt_ms() }, _ => RemoteStatus { connected: false, rtt_ms: 0 } })
}

#[tauri::command]
async fn remote_move(st: State<'_, RemoteState>, dx: i32, dy: i32) -> Result<(), String> {
    st.0.lock().await.as_ref().ok_or("not connected")?.move_rel(dx, dy); Ok(())
}

#[tauri::command]
async fn remote_button(st: State<'_, RemoteState>, button: String, down: bool) -> Result<(), String> {
    let b = match button.as_str() { "left" => Button::Left, "right" => Button::Right, "middle" => Button::Middle, _ => return Err("bad button".into()) };
    st.0.lock().await.as_mut().ok_or("not connected")?.button(b, down).await
}

#[tauri::command]
async fn remote_scroll(st: State<'_, RemoteState>, dy: f32) -> Result<(), String> {
    st.0.lock().await.as_mut().ok_or("not connected")?.scroll(dy).await
}

#[tauri::command]
async fn remote_key(st: State<'_, RemoteState>, hid: u16, down: bool) -> Result<(), String> {
    st.0.lock().await.as_mut().ok_or("not connected")?.key(hid, down).await
}


#[derive(Serialize, Clone, Default)]
struct ShareState { role: String, state: String, detail: String }

#[derive(Default)]
struct Sharing { handle: Mutex<Option<Box<dyn std::any::Any + Send>>>, last: Mutex<ShareState> }

/// Start sharing: role "host" (this PC's keyboard/mouse go to the other PC) or "client" (this PC receives).
#[tauri::command]
fn start_sharing(app: tauri::AppHandle, st: State<'_, Sharing>, role: String, side: Option<String>, addr: Option<String>, clipboard: Option<bool>) -> Result<(), String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    { let _ = (&app, &st, &role, &side, &addr, &clipboard); return Err("Sharing a keyboard and mouse runs on a PC. Use Remote on a phone.".into()); }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use onedesk_service::sharing;
        *st.handle.lock().unwrap() = None; // stops any previous session
        let a = app.clone();
        let r = role.clone();
        let on: onedesk_service::task::On = std::sync::Arc::new(move |state, detail| {
            let s = ShareState { role: r.clone(), state: state.into(), detail: detail.into() };
            if !state.starts_with("clip-") { *a.state::<Sharing>().last.lock().unwrap() = s.clone(); }
            let _ = a.emit("share-state", s);
        });
        let h = match role.as_str() {
            "host" => sharing::start_host("0.0.0.0:24802", sharing::parse_side(side.as_deref().unwrap_or("right")), clipboard.unwrap_or(true), on)?,
            "client" => sharing::start_client(addr.as_deref().unwrap_or(""), clipboard.unwrap_or(true), on)?,
            _ => return Err("role must be host or client".into()),
        };
        *st.handle.lock().unwrap() = Some(Box::new(h));
        Ok(())
    }
}

#[tauri::command]
fn stop_sharing(app: tauri::AppHandle, st: State<'_, Sharing>) {
    *st.handle.lock().unwrap() = None;
    let s = ShareState { role: String::new(), state: "stopped".into(), detail: String::new() };
    *st.last.lock().unwrap() = s.clone();
    let _ = app.emit("share-state", s);
}

#[tauri::command]
fn sharing_status(st: State<'_, Sharing>) -> ShareState { st.last.lock().unwrap().clone() }

#[derive(Serialize)]
struct Caps { share: bool }

#[tauri::command]
fn capabilities() -> Caps { Caps { share: cfg!(not(any(target_os = "android", target_os = "ios"))) } }


#[derive(Default)]
struct Screen { host: Mutex<Option<Box<dyn std::any::Any + Send>>>, view: Mutex<Option<Box<dyn std::any::Any + Send>>> }

fn emit_state(app: &tauri::AppHandle, event: &'static str, role: &str) -> onedesk_service::task::On {
    let a = app.clone(); let role = role.to_string();
    std::sync::Arc::new(move |state, detail| { let _ = a.emit(event, ShareState { role: role.clone(), state: state.into(), detail: detail.into() }); })
}

/// Send this PC's screen to a paired device (mirror). State arrives as "screen-host-state".
#[tauri::command]
fn start_screen_host(app: tauri::AppHandle, st: State<'_, Screen>) -> Result<(), String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    { let _ = (&app, &st); return Err("Screen sharing runs on a PC.".into()); }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        *st.host.lock().unwrap() = None;
        let h = onedesk_service::screen::start_host("0.0.0.0:24803", 15, emit_state(&app, "screen-host-state", "host"))?;
        *st.host.lock().unwrap() = Some(Box::new(h));
        Ok(())
    }
}

#[tauri::command]
fn stop_screen_host(app: tauri::AppHandle, st: State<'_, Screen>) {
    *st.host.lock().unwrap() = None;
    let _ = app.emit("screen-host-state", ShareState { role: "host".into(), state: "stopped".into(), detail: String::new() });
}

/// Show a paired PC's screen here. Frames arrive as "screen-frame" (base64 JPEG), state as "screen-view-state".
#[tauri::command]
fn start_screen_view(app: tauri::AppHandle, st: State<'_, Screen>, addr: Option<String>) -> Result<(), String> {
    use base64::Engine;
    *st.view.lock().unwrap() = None;
    let a = app.clone();
    let on_frame: onedesk_service::screen::OnFrame = std::sync::Arc::new(move |jpg| {
        let _ = a.emit("screen-frame", base64::engine::general_purpose::STANDARD.encode(jpg));
    });
    let h = onedesk_service::screen::start_view(addr.as_deref().unwrap_or(""), emit_state(&app, "screen-view-state", "view"), on_frame)?;
    *st.view.lock().unwrap() = Some(Box::new(h));
    Ok(())
}

#[tauri::command]
fn stop_screen_view(app: tauri::AppHandle, st: State<'_, Screen>) {
    *st.view.lock().unwrap() = None;
    let _ = app.emit("screen-view-state", ShareState { role: "view".into(), state: "stopped".into(), detail: String::new() });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Active::default())
        .manage(RemoteState::default())
        .manage(Sharing::default())
        .manage(Screen::default())
        .manage(Presence(Mutex::new(None)))
        .setup(|app| {
            // Android/iOS have no APPDATA/HOME: keep identity + paired devices in the app's private data dir.
            if let Ok(d) = app.path().app_data_dir() { std::fs::create_dir_all(&d).ok(); std::env::set_var("ONEDESK_DIR", d); }
            // Appear in other devices' "Nearby" list (non-fatal if the network blocks multicast).
            let ad = onedesk_service::discovery::advertise("app", 24800, None).ok();
            *app.state::<Presence>().0.lock().unwrap() = ad;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![my_fingerprint, get_device_name, set_device_name, nearby, list_peers, remove_peer, start_pairing, pair_with, start_sharing, stop_sharing, sharing_status, capabilities,
            start_screen_host, stop_screen_host, start_screen_view, stop_screen_view,
            remote_connect, remote_disconnect, remote_status, remote_move, remote_button, remote_scroll, remote_key])
        .run(tauri::generate_context!())
        .expect("error while running OneDesk");
}
