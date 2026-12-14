//! Background-task plumbing shared by sharing and screen streaming.
use std::sync::Arc;
use tokio::sync::watch;

/// Status callback: (state, detail). States: "listening", "searching", "connected", "disconnected", "error", "stopped".
pub type On = Arc<dyn Fn(&str, &str) + Send + Sync>;

pub struct Handle { stop: watch::Sender<bool> }
impl Handle { pub fn stop(&self) { let _ = self.stop.send(true); } }
impl Drop for Handle { fn drop(&mut self) { self.stop(); } }

pub fn run_thread<F, Fut>(on: On, f: F) -> Handle where F: FnOnce(watch::Receiver<bool>) -> Fut + Send + 'static, Fut: std::future::Future<Output = Result<(), String>> {
    let (stx, srx) = watch::channel(false);
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() { Ok(r) => r, Err(e) => { on("error", &e.to_string()); return } };
        match rt.block_on(f(srx)) { Ok(()) => on("stopped", ""), Err(e) => on("error", &e) }
    });
    Handle { stop: stx }
}

