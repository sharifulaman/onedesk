import { useEffect, useRef, useState } from "react";
import { screen, share, ShareState } from "../api";
import { useStore } from "../store/useStore";

const IDLE: ShareState = { role: "", state: "", detail: "" };
const live = (s: ShareState) => ["listening", "searching", "connected", "disconnected"].includes(s.state);

/** Real screen mirroring: send this PC's screen to a paired device, or view a paired PC's screen here. */
export function ScreenShare({ onAdd }: { onAdd: () => void }) {
  const peers = useStore((s) => s.peers);
  const [canHost, setCanHost] = useState(true);
  const [host, setHost] = useState<ShareState>(IDLE);
  const [view, setView] = useState<ShareState>(IDLE);
  const [err, setErr] = useState("");
  const [fps, setFps] = useState(0);
  const img = useRef<HTMLImageElement>(null);
  const frames = useRef(0);

  useEffect(() => {
    share.canShare().then(setCanHost);
    const offs: Array<() => void> = []; let dead = false;
    const keep = (p: Promise<() => void>) => p.then((f) => (dead ? f() : offs.push(f)));
    keep(screen.onHostState((s) => { setHost(s); setErr(s.state === "error" ? s.detail : ""); }));
    keep(screen.onViewState((s) => { setView(s); setErr(s.state === "error" ? s.detail : ""); }));
    keep(screen.onFrame((b64) => { frames.current++; if (img.current) img.current.src = "data:image/jpeg;base64," + b64; }));
    const t = setInterval(() => { setFps(frames.current); frames.current = 0; }, 1000);
    return () => { dead = true; offs.forEach((f) => f()); clearInterval(t); };
  }, []);

  const run = (f: () => Promise<void>) => { setErr(""); f().catch((e) => setErr(String(e))); };
  const viewing = live(view), hosting = live(host);
  const hostLabel = host.state === "connected" ? `Showing your screen on ${host.detail}` : host.state === "listening" ? "Waiting for a device to connect…" : "";
  const viewLabel = view.state === "connected" ? `Live · ${fps} fps` : view.state === "searching" ? "Looking for a PC that is sharing its screen…" : view.state === "disconnected" ? "Connection lost. Reconnecting…" : "";

  return (
    <section className="card col disp-main" style={{ flex: 1 }}>
      <div className="col" style={{ gap: 6 }}>
        <h1 className="h1">Screen mirror</h1>
        <span className="sub" style={{ fontSize: 13 }}>Show one PC's screen on another paired device, including a phone or tablet. Both must be on the same network. Mirror only: a separate extended desktop needs a virtual display driver, which is not built.</span>
      </div>
      {peers.length === 0 ? (
        <div className="share-row"><span className="sub">Pair a device first.</span><button className="btn ind" onClick={onAdd}>Add device</button></div>
      ) : (
        <div className="share-row" style={{ alignItems: "stretch" }}>
          {canHost && (
            <div className="card col" style={{ padding: 18, gap: 10, flex: "1 1 260px", background: "var(--soft)", boxShadow: "none" }}>
              <b>Show this PC's screen</b>
              <span className="sub" style={{ fontSize: 13 }}>Other devices then tap “View a screen”.</span>
              {hosting ? <button className="btn danger" onClick={() => run(screen.stopHost)}>Stop</button> : <button className="btn ind" onClick={() => run(screen.startHost)}>Start showing</button>}
              {hostLabel && <span role="status" style={{ fontSize: 13, fontWeight: 600, color: host.state === "connected" ? "#15803D" : "var(--sub)" }}>{hostLabel}</span>}
            </div>)}
          <div className="card col" style={{ padding: 18, gap: 10, flex: "1 1 260px", background: "var(--soft)", boxShadow: "none" }}>
            <b>View a screen</b>
            <span className="sub" style={{ fontSize: 13 }}>Finds a paired PC that is showing its screen.</span>
            {viewing ? <button className="btn danger" onClick={() => run(screen.stopView)}>Stop viewing</button> : <button className="btn ind" onClick={() => run(() => screen.startView())}>View a screen</button>}
            {viewLabel && <span role="status" style={{ fontSize: 13, fontWeight: 600, color: view.state === "connected" ? "#15803D" : "var(--sub)" }}>{viewLabel}</span>}
          </div>
        </div>)}
      {err && <div role="alert" style={{ fontSize: 13, fontWeight: 600, color: "var(--danger)" }}>{err}</div>}
      <div className="mirror" style={{ display: view.state === "connected" ? "flex" : "none" }}>
        <img ref={img} alt="Remote screen" style={{ maxWidth: "100%", maxHeight: "70vh", borderRadius: 12, background: "#0F172A" }} />
      </div>
    </section>
  );
}
