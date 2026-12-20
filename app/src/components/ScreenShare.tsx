import { useEffect, useRef, useState } from "react";
import { screen, share, Monitor, ShareState } from "../api";
import { CODE_TO_HID } from "../keys";
import { Check } from "./ui";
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
  const [monitors, setMonitors] = useState<Monitor[]>([]);
  const [monitor, setMonitor] = useState<number | null>(null);
  const [allow, setAllow] = useState(false);
  const [control, setControl] = useState(false);
  const seq = useRef(0);
  const [h264, setH264] = useState(false);
  const [codec, setCodec] = useState<"jpeg" | "h264">("jpeg");
  const canvas = useRef<HTMLCanvasElement>(null);
  const decoder = useRef<VideoDecoder | null>(null);
  const closeDecoder = () => { if (decoder.current?.state !== "closed") decoder.current?.close(); decoder.current = null; };
  // H.264 frames are Annex-B. A new decoder waits for a keyframe (NAL type 5).
  const decode = (b64: string) => {
    if (!("VideoDecoder" in window)) { setErr("This device cannot decode H.264. Untick H.264 on the PC that is showing."); return; }
    const data = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const key = data.some((v, i) => v === 1 && i >= 2 && data[i - 1] === 0 && data[i - 2] === 0 && (data[i + 1] & 0x1f) === 5);
    if (!decoder.current || decoder.current.state === "closed") {
      if (!key) return;
      decoder.current = new VideoDecoder({
        output: (frame) => {
          const c = canvas.current;
          if (c) {
            if (c.width !== frame.displayWidth || c.height !== frame.displayHeight) { c.width = frame.displayWidth; c.height = frame.displayHeight; }
            c.getContext("2d")?.drawImage(frame, 0, 0);
          }
          frame.close();
        },
        error: (e) => setErr("Video decoding failed: " + e.message),
      });
      decoder.current.configure({ codec: "avc1.42E028", optimizeForLatency: true });
    }
    decoder.current.decode(new EncodedVideoChunk({ type: key ? "key" : "delta", timestamp: performance.now() * 1000, data }));
  };

  useEffect(() => {
    share.canShare().then(setCanHost);
    screen.monitors().then(setMonitors);
    const offs: Array<() => void> = []; let dead = false;
    const keep = (p: Promise<() => void>) => p.then((f) => (dead ? f() : offs.push(f)));
    keep(screen.onHostState((s) => { setHost(s); setErr(s.state === "error" ? s.detail : ""); }));
    keep(screen.onViewState((s) => { if (s.state !== "connected") closeDecoder(); setView(s); setErr(s.state === "error" ? s.detail : ""); }));
    keep(screen.onFrame((b64) => {
      frames.current++;
      const isJpeg = b64.startsWith("/9j/");
      setCodec(isJpeg ? "jpeg" : "h264");
      if (!isJpeg) decode(b64);
      else if (img.current) img.current.src = "data:image/jpeg;base64," + b64;
    }));
    const t = setInterval(() => { setFps(frames.current); frames.current = 0; }, 1000);
    return () => { dead = true; offs.forEach((f) => f()); clearInterval(t); closeDecoder(); };
  }, []);

  // Controlling the viewed PC (it ignores all of this unless it allows control).
  const at = (e: React.PointerEvent) => {
    const r = e.currentTarget.getBoundingClientRect();
    return { x: Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)), y: Math.min(1, Math.max(0, (e.clientY - r.top) / r.height)) };
  };
  const BUTTONS = ["Left", "Middle", "Right", "Back", "Forward"] as const;
  const press = (e: React.PointerEvent, down: boolean) => {
    if (!control) return;
    e.preventDefault();
    if (down) { const el = e.currentTarget as HTMLElement; el.focus(); el.setPointerCapture(e.pointerId); screen.input({ MouseAbs: { ...at(e), seq: ++seq.current } }); }
    const button = BUTTONS[e.button]; if (button) screen.input({ MouseButton: { button, down } });
  };
  const key = (e: React.KeyboardEvent, down: boolean) => {
    const code = CODE_TO_HID[e.code];
    if (!control || code === undefined) return;
    e.preventDefault();
    screen.input({ Key: { code, down, mods: 0 } });
  };

  /** Input handlers and looks shared by the two kinds of picture. */
  const surface = (shown: boolean) => ({
    tabIndex: 0, draggable: false,
    onPointerMove: (e: React.PointerEvent) => { if (control) screen.input({ MouseAbs: { ...at(e), seq: ++seq.current } }); },
    onPointerDown: (e: React.PointerEvent) => press(e, true), onPointerUp: (e: React.PointerEvent) => press(e, false),
    onWheel: (e: React.WheelEvent) => { if (control) screen.input({ Scroll: { dx: Math.sign(e.deltaX), dy: -Math.sign(e.deltaY) } }); },
    onContextMenu: (e: React.MouseEvent) => { if (control) e.preventDefault(); },
    onKeyDown: (e: React.KeyboardEvent) => key(e, true), onKeyUp: (e: React.KeyboardEvent) => key(e, false),
    onBlur: () => { if (control) { screen.input("Leave"); screen.input({ Enter: { x: 0.5, y: 0.5 } }); } },
    style: { display: shown ? "block" : "none", maxWidth: "100%", maxHeight: "70vh", borderRadius: 12, background: "#0F172A", touchAction: control ? "none" : undefined, cursor: control ? "crosshair" : undefined } as React.CSSProperties,
  });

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
              {monitors.length > 1 && (
                <label className="sub" style={{ fontSize: 13 }}>Screen{" "}
                  <select className="sel" disabled={hosting} value={monitor ?? ""} onChange={(e) => setMonitor(e.target.value === "" ? null : +e.target.value)}>
                    <option value="">Main</option>
                    {monitors.map((m, i) => <option key={i} value={i}>{m.name} ({m.width}×{m.height})</option>)}
                  </select>
                </label>)}
              <label style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, fontSize: 13 }}>Let the viewer control this PC<Check checked={allow} onChange={(v) => !hosting && setAllow(v)} /></label>
              <label style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, fontSize: 13 }}>H.264 video (less network use)<Check checked={h264} onChange={(v) => !hosting && setH264(v)} /></label>
              {hosting ? <button className="btn danger" onClick={() => run(screen.stopHost)}>Stop</button> : <button className="btn ind" onClick={() => run(() => screen.startHost(monitor, allow, h264))}>Start showing</button>}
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
      <div className="mirror col" style={{ display: view.state === "connected" ? "flex" : "none", gap: 10, alignItems: "center" }}>
        <label style={{ display: "flex", alignItems: "center", gap: 10, fontSize: 13 }}>Control this screen (the other PC must allow it)<Check checked={control} onChange={(v) => { setControl(v); screen.input(v ? { Enter: { x: 0.5, y: 0.5 } } : "Leave"); }} /></label>
        <img ref={img} alt="Remote screen" {...surface(codec === "jpeg")} />
        <canvas ref={canvas} aria-label="Remote screen" {...surface(codec === "h264")} />
      </div>
    </section>
  );
}
