import { useEffect, useRef, useState } from "react";
import { inTauri, remote } from "../api";
import { charToHid, HID } from "../keys";

const SENS = 1.6;       // pointer speed multiplier
const TAP_MS = 250, TAP_PX = 8;

export function Remote() {
  const [addr, setAddr] = useState(() => localStorage.getItem("onedesk.remote") ?? "");
  const [on, setOn] = useState(false);
  const [rtt, setRtt] = useState(0);
  const [err, setErr] = useState("");
  const pad = useRef<HTMLDivElement>(null);
  const kb = useRef<HTMLInputElement>(null);
  const pts = useRef(new Map<number, { x: number; y: number }>());
  const acc = useRef({ dx: 0, dy: 0, sy: 0 });
  const tap = useRef({ t: 0, moved: 0, fingers: 0 });

  useEffect(() => {
    if (!on) return;
    const flush = setInterval(() => {                       // coalesce motion: ~125 packets/s max
      const a = acc.current;
      if (a.dx || a.dy) { remote.move(Math.round(a.dx), Math.round(a.dy)); a.dx -= Math.round(a.dx); a.dy -= Math.round(a.dy); }
      if (Math.abs(a.sy) >= 1) { remote.scroll(-a.sy / 20); a.sy = 0; }  // finger up = content down (natural)
    }, 8);
    const poll = setInterval(() => remote.status().then((s) => { setRtt(s.rtt_ms); if (!s.connected) { setOn(false); setErr("Connection lost"); } }), 2000);
    return () => { clearInterval(flush); clearInterval(poll); };
  }, [on]);

  async function connect() {
    setErr("");
    try { await remote.connect(addr.trim() || undefined); localStorage.setItem("onedesk.remote", addr.trim()); setOn(true); }
    catch (e) { setErr(String(e)); }
  }
  async function disconnect() { await remote.disconnect(); setOn(false); }

  const down = (e: React.PointerEvent) => {
    pad.current?.setPointerCapture(e.pointerId);
    pts.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pts.current.size === 1) tap.current = { t: Date.now(), moved: 0, fingers: 1 };
    else tap.current.fingers = Math.max(tap.current.fingers, pts.current.size);
  };
  const move = (e: React.PointerEvent) => {
    const p = pts.current.get(e.pointerId); if (!p) return;
    const dx = e.clientX - p.x, dy = e.clientY - p.y;
    pts.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    tap.current.moved += Math.abs(dx) + Math.abs(dy);
    if (pts.current.size >= 2) acc.current.sy += dy / pts.current.size;
    else { acc.current.dx += dx * SENS; acc.current.dy += dy * SENS; }
  };
  const up = async (e: React.PointerEvent) => {
    pts.current.delete(e.pointerId);
    if (pts.current.size > 0) return;
    const t = tap.current;
    if (Date.now() - t.t < TAP_MS && t.moved < TAP_PX) {      // tap = click; two-finger tap = right click
      const b = t.fingers >= 2 ? "right" : "left";
      await remote.button(b, true); await remote.button(b, false);
    }
  };
  const click = async (b: "left" | "right") => { await remote.button(b, true); await remote.button(b, false); };

  async function typed(e: React.FormEvent<HTMLInputElement>) {
    const ne = e.nativeEvent as InputEvent; const el = e.currentTarget;
    if (ne.inputType === "deleteContentBackward") { await remote.key(HID.backspace, true); await remote.key(HID.backspace, false); }
    else if (ne.inputType === "insertLineBreak") { await remote.key(HID.enter, true); await remote.key(HID.enter, false); }
    else for (const ch of ne.data ?? "") {
      const k = charToHid(ch); if (!k) continue;
      if (k.shift) await remote.key(HID.shift, true);
      await remote.key(k.hid, true); await remote.key(k.hid, false);
      if (k.shift) await remote.key(HID.shift, false);
    }
    el.value = "";
  }

  return (
    <main className="col" style={{ gap: 14, flex: 1 }}>
      <section className="card col" style={{ padding: 20, gap: 12 }}>
        <h1 className="h1" style={{ fontSize: 24 }}>Phone as remote</h1>
        <span className="sub">Use this device as a touchpad and keyboard for a paired PC running <code>onedesk receive</code>. It is found automatically on the same Wi-Fi.</span>
        {!on ? (
          <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
            <input value={addr} onChange={(e) => setAddr(e.target.value)} placeholder="Leave empty to find your PC automatically" inputMode="url" aria-label="PC address"
              style={{ flex: "1 1 220px", height: 48, borderRadius: 14, border: "1px solid var(--line2)", padding: "0 16px", font: "inherit", background: "var(--card)", color: "var(--ink)" }} />
            <button className="btn ind" style={{ height: 48 }} onClick={connect}>Connect</button>
          </div>
        ) : (
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span className="live">Connected · {rtt} ms</span>
            <button className="btn danger" onClick={disconnect}>Disconnect</button>
          </div>
        )}
        {err && <span role="alert" style={{ color: "var(--danger)", fontWeight: 600, fontSize: 13 }}>{err}</span>}
        {!inTauri && <span className="sub" style={{ fontSize: 12 }}>Browser preview: connecting is disabled outside the app.</span>}
      </section>

      <div ref={pad} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up} role="application" aria-label="Touchpad"
        style={{ flex: 1, minHeight: 260, borderRadius: 28, touchAction: "none", userSelect: "none", opacity: on ? 1 : .45,
          background: "var(--card)", boxShadow: "var(--shadow)", display: "flex", alignItems: "center", justifyContent: "center", color: "var(--mute)", textAlign: "center", padding: 20 }}>
        {on ? "Drag to move · tap to click · two fingers to scroll or right-click" : "Connect to start"}
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr auto", gap: 10 }}>
        <button className="btn dark" style={{ height: 56, justifyContent: "center" }} disabled={!on} onClick={() => click("left")}>Left click</button>
        <button className="btn soft" style={{ height: 56, justifyContent: "center" }} disabled={!on} onClick={() => click("right")}>Right click</button>
        <button className="btn ind" style={{ height: 56 }} disabled={!on} onClick={() => kb.current?.focus()}>Keyboard</button>
      </div>
      <input ref={kb} onInput={typed} autoCapitalize="off" autoCorrect="off" autoComplete="off" spellCheck={false} aria-label="Keyboard input"
        style={{ position: "absolute", opacity: 0, height: 1, width: 1, pointerEvents: "none" }} />
    </main>
  );
}
