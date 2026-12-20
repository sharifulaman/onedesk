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
struct Peer { fp: String, label: String, can_wake: bool }

#[derive(Serialize, Clone)]
struct PairResult { ok: bool, fp: Option<String>, name: Option<String>, error: Option<String> }

#[tauri::command]
fn my_fingerprint() -> Result<String, String> { Ok(store::hex(&store::identity()?.fp)) }

#[tauri::command]
fn list_peers() -> Vec<Peer> { store::peers_labelled().into_iter().map(|(f, l)| Peer { fp: store::hex(&f), label: l, can_wake: !store::macs(&f).is_empty() }).collect() }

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

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ShareOpts { side: Option<String>, addr: Option<String>, clipboard: Option<bool>, delay_ms: Option<u64>, ctrl_to_cross: bool, pause_fullscreen: Option<bool>, layout: Vec<(String, String)> }

/// Start sharing: role "host" (this PC's keyboard/mouse go to the others) or "client" (this PC receives).
#[tauri::command]
fn start_sharing(app: tauri::AppHandle, st: State<'_, Sharing>, role: String, opts: Option<ShareOpts>) -> Result<(), String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    { let _ = (&app, &st, &role, &opts); return Err("Sharing a keyboard and mouse runs on a PC. Use Remote on a phone.".into()); }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use onedesk_service::sharing;
        let o = opts.unwrap_or_default();
        *st.handle.lock().unwrap() = None; // stops any previous session
        let a = app.clone();
        let r = role.clone();
        let on: onedesk_service::task::On = std::sync::Arc::new(move |state, detail| {
            let s = ShareState { role: r.clone(), state: state.into(), detail: detail.into() };
            // Only connection states are remembered; clipboard and hotkey notices are one-off.
            if matches!(state, "listening" | "searching" | "connected" | "disconnected" | "error" | "stopped") { *a.state::<Sharing>().last.lock().unwrap() = s.clone(); }
            let _ = a.emit("share-state", s);
        });
        let h = match role.as_str() {
            "host" => sharing::start_host("0.0.0.0:24802", sharing::HostOpts {
                side: sharing::parse_side(o.side.as_deref().unwrap_or("right")),
                layout: o.layout.iter().filter_map(|(f, s)| Some((store::parse_fp(f)?, sharing::parse_side(s)))).collect(),
                delay_ms: o.delay_ms.unwrap_or(150).min(2000),
                ctrl_to_cross: o.ctrl_to_cross,
                clipboard: o.clipboard.unwrap_or(true),
                pause_fullscreen: o.pause_fullscreen.unwrap_or(true),
            }, on)?,
            "client" => sharing::start_client(o.addr.as_deref().unwrap_or(""), o.clipboard.unwrap_or(true), on)?,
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
struct Screen { host: Mutex<Option<Box<dyn std::any::Any + Send>>>, view: Mutex<Option<Box<dyn std::any::Any + Send>>>, input: Mutex<Option<tokio::sync::mpsc::UnboundedSender<onedesk_proto::Msg>>> }

fn emit_state(app: &tauri::AppHandle, event: &'static str, role: &str) -> onedesk_service::task::On {
    let a = app.clone(); let role = role.to_string();
    std::sync::Arc::new(move |state, detail| { let _ = a.emit(event, ShareState { role: role.clone(), state: state.into(), detail: detail.into() }); })
}

/// Send this PC's screen to a paired device (mirror). State arrives as "screen-host-state".
#[tauri::command]
fn start_screen_host(app: tauri::AppHandle, st: State<'_, Screen>, monitor: Option<usize>, control: bool, h264: bool) -> Result<(), String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    { let _ = (&app, &st, &monitor, &control, &h264); return Err("Screen sharing runs on a PC.".into()); }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        *st.host.lock().unwrap() = None;
        let h = onedesk_service::screen::start_host("0.0.0.0:24803", 15, monitor, control, h264, emit_state(&app, "screen-host-state", "host"))?;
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
    let (h, input) = onedesk_service::screen::start_view(addr.as_deref().unwrap_or(""), emit_state(&app, "screen-view-state", "view"), on_frame)?;
    *st.view.lock().unwrap() = Some(Box::new(h));
    *st.input.lock().unwrap() = Some(input);
    Ok(())
}

/// Mouse/keyboard from the viewer to the PC being viewed (it ignores this unless it allows control).
#[tauri::command]
fn screen_input(st: State<'_, Screen>, msg: onedesk_proto::Msg) -> Result<(), String> {
    if !onedesk_service::screen::is_input(&msg) { return Err("not an input message".into()); }
    if let Some(tx) = st.input.lock().unwrap().as_ref() { let _ = tx.send(msg); }
    Ok(())
}

#[derive(Serialize)]
struct MonitorDto { name: String, width: u32, height: u32, primary: bool }

#[tauri::command]
fn list_monitors() -> Vec<MonitorDto> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    { Vec::new() }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    { onedesk_service::screen::monitors().into_iter().map(|m| MonitorDto { name: m.name, width: m.width, height: m.height, primary: m.primary }).collect() }
}

#[derive(Default)]
struct Services { files: Mutex<Option<onedesk_service::task::Handle>>, receive: Mutex<Option<onedesk_service::task::Handle>>, close_to_tray: std::sync::atomic::AtomicBool }

fn files_dir(app: &tauri::AppHandle) -> std::path::PathBuf {
    app.path().download_dir().map(|d| d.join("OneDesk")).unwrap_or_else(|_| onedesk_service::transfer::downloads())
}

/// Accept files from paired devices. State arrives as "file-state".
#[tauri::command]
fn set_file_receiving(app: tauri::AppHandle, st: State<'_, Services>, on: bool) -> Result<(), String> {
    let mut h = st.files.lock().unwrap();
    if !on { *h = None; return Ok(()); }
    if h.is_none() {
        *h = Some(onedesk_service::transfer::start_receiver(&format!("0.0.0.0:{}", onedesk_service::transfer::PORT), files_dir(&app), emit_state(&app, "file-state", "receive"))?);
    }
    Ok(())
}

/// Wake a sleeping paired PC (it must have Wake-on-LAN switched on).
#[tauri::command]
fn wake_device(fp: String) -> Result<(), String> { onedesk_service::wake::wake(&store::parse_fp(&fp).ok_or("bad fingerprint")?) }

/// Folder chooser; returns the picked folders.
#[tauri::command]
async fn pick_folders(app: tauri::AppHandle) -> Vec<String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    { let _ = app; Vec::new() }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri_plugin_dialog::DialogExt;
        app.dialog().file().blocking_pick_folders().unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).map(|p| p.to_string_lossy().into_owned()).collect()
    }
}

#[tauri::command]
async fn send_files(app: tauri::AppHandle, fp: String, paths: Vec<String>) -> Result<(), String> {
    let to = store::parse_fp(&fp).ok_or("bad fingerprint")?;
    for p in paths {
        let path = std::path::PathBuf::from(&p);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
        let state = |state: &str, detail: String| { let _ = app.emit("file-state", ShareState { role: "send".into(), state: state.into(), detail }); };
        let shown = std::sync::atomic::AtomicU64::new(101);
        onedesk_service::transfer::send_path(to, &path, None, |sent, total| {
            let pct = sent * 100 / total.max(1);
            if shown.swap(pct, std::sync::atomic::Ordering::Relaxed) != pct { state("sending", format!("{pct}\t{name}")); }
        }).await.map_err(|e| { state("failed", format!("{name}: {e}")); e })?;
        state("sent", name.clone());
    }
    Ok(())
}

/// File chooser; returns the picked paths.
#[tauri::command]
async fn pick_files(app: tauri::AppHandle) -> Vec<String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    { let _ = app; Vec::new() }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri_plugin_dialog::DialogExt;
        app.dialog().file().blocking_pick_files().unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).map(|p| p.to_string_lossy().into_owned()).collect()
    }
}

/// Let paired phones control this PC (the Remote tab on the phone). State arrives as "receive-state".
#[tauri::command]
fn set_remote_receiving(app: tauri::AppHandle, st: State<'_, Services>, on: bool) -> Result<(), String> {
    let mut h = st.receive.lock().unwrap();
    *h = None;
    #[cfg(any(target_os = "android", target_os = "ios"))]
    { let _ = &app; if on { return Err("Only a PC can be controlled.".into()); } }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if on { *h = Some(onedesk_service::remote::start_receive("0.0.0.0:24801", emit_state(&app, "receive-state", "receive"))?); }
    let _ = app.emit("receive-state", ShareState { role: "receive".into(), state: if on { "listening" } else { "stopped" }.into(), detail: String::new() });
    Ok(())
}

#[tauri::command]
fn set_close_to_tray(st: State<'_, Services>, on: bool) { st.close_to_tray.store(on, std::sync::atomic::Ordering::Relaxed); }

#[tauri::command]
fn set_autostart(app: tauri::AppHandle, on: bool) -> Result<(), String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    { let _ = (app, on); Ok(()) }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri_plugin_autostart::ManagerExt;
        let m = app.autolaunch();
        if m.is_enabled().map_err(|e| e.to_string())? == on { return Ok(()); }
        if on { m.enable() } else { m.disable() }.map_err(|e| e.to_string())
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn tray(app: &mut tauri::App) -> tauri::Result<()> {
    use tauri::{menu::{Menu, MenuItem}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}};
    let show = |app: &tauri::AppHandle| if let Some(w) = app.get_webview_window("main") { let _ = w.show(); let _ = w.unminimize(); let _ = w.set_focus(); };
    let menu = Menu::with_items(app, &[
        &MenuItem::with_id(app, "open", "Open OneDesk", true, None::<&str>)?,
        &MenuItem::with_id(app, "stop", "Stop sharing", true, None::<&str>)?,
        &MenuItem::with_id(app, "quit", "Quit OneDesk", true, None::<&str>)?,
    ])?;
    let mut b = TrayIconBuilder::new().tooltip("OneDesk").menu(&menu).show_menu_on_left_click(false)
        .on_menu_event(move |app, e| match e.id().as_ref() {
            "open" => show(app),
            "stop" => stop_sharing(app.clone(), app.state::<Sharing>()),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(move |t, e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { show(t.app_handle()) });
    if let Some(icon) = app.default_window_icon() { b = b.icon(icon.clone()); }
    b.build(app)?;
    // Without a tray there would be no way back, so hide-on-close is only turned on once the tray exists.
    app.state::<Services>().close_to_tray.store(true, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}



#[tauri::command]
fn stop_screen_view(app: tauri::AppHandle, st: State<'_, Screen>) {
    *st.view.lock().unwrap() = None;
    let _ = app.emit("screen-view-state", ShareState { role: "view".into(), state: "stopped".into(), detail: String::new() });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None));
    builder
        .manage(Active::default())
        .manage(RemoteState::default())
        .manage(Sharing::default())
        .manage(Screen::default())
        .manage(Services::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.state::<Services>().close_to_tray.load(std::sync::atomic::Ordering::Relaxed) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .manage(Presence(Mutex::new(None)))
        .setup(|app| {
            // Android/iOS have no APPDATA/HOME: keep identity + paired devices in the app's private data dir.
            if let Ok(d) = app.path().app_data_dir() { std::fs::create_dir_all(&d).ok(); std::env::set_var("ONEDESK_DIR", d); }
            // Appear in other devices' "Nearby" list (non-fatal if the network blocks multicast).
            let ad = onedesk_service::discovery::advertise("app", 24800, None).ok();
            *app.state::<Presence>().0.lock().unwrap() = ad;
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let Err(e) = tray(app) { eprintln!("tray unavailable: {e}"); }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![my_fingerprint, get_device_name, set_device_name, nearby, list_peers, remove_peer, start_pairing, pair_with, start_sharing, stop_sharing, sharing_status, capabilities,
            start_screen_host, stop_screen_host, start_screen_view, stop_screen_view, screen_input, list_monitors,
            set_file_receiving, send_files, pick_files, pick_folders, wake_device, set_remote_receiving, set_close_to_tray, set_autostart,
            remote_connect, remote_disconnect, remote_status, remote_move, remote_button, remote_scroll, remote_key])
        .run(tauri::generate_context!())
        .expect("error while running OneDesk");
}
