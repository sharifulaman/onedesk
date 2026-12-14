import { useRef, useState } from "react";
import { useStore, Side } from "../store/useStore";
import { Seg, Check } from "../components/ui";

type Pos = { x: number; y: number; w: number; h: number };
const START: Record<string, Pos> = {
  pc1: { x: 70, y: 200, w: 210, h: 132 }, pc2: { x: 284, y: 200, w: 210, h: 132 },
  mac: { x: 498, y: 214, w: 170, h: 110 }, tab: { x: 150, y: 338, w: 100, h: 130 },
};
const LABEL: Record<string, [string, string, string]> = {
  pc1: ["ATIQ-PC · 1", "2560×1440 · Main", "#E0E7FF"], pc2: ["ATIQ-PC · 2", "1920×1080", "#E0E7FF"],
  mac: ["MacBook Air", "Shares input", "#4F46E5"], tab: ["Galaxy Tab", "Extra screen", "#FFEDD5"],
};
const SNAP = 12;

export function Layout() {
  const { devices, setSide, removeDevice, switchDelay, set, settings, setSetting } = useStore();
  const [pos, setPos] = useState(START);
  const [sel, setSel] = useState("mac");
  const [snapped, setSnapped] = useState<string | null>(null);
  const drag = useRef<{ id: string; dx: number; dy: number } | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const dev = devices.find((d) => d.id === sel);

  function onDown(e: React.PointerEvent, id: string) {
    const r = box.current!.getBoundingClientRect();
    drag.current = { id, dx: e.clientX - r.left - pos[id].x, dy: e.clientY - r.top - pos[id].y };
    (e.target as HTMLElement).setPointerCapture(e.pointerId); setSel(id === "pc1" || id === "pc2" ? "pc" : id);
  }
  function onMove(e: React.PointerEvent) {
    const d = drag.current; if (!d) return;
    const r = box.current!.getBoundingClientRect(); const me = pos[d.id];
    let x = e.clientX - r.left - d.dx, y = e.clientY - r.top - d.dy; let hit: string | null = null; let side: Side | null = null;
    for (const [id, o] of Object.entries(pos)) {
      if (id === d.id) continue;
      if (Math.abs(x - (o.x + o.w)) < SNAP) { x = o.x + o.w; hit = id; side = "Right"; }
      else if (Math.abs(x + me.w - o.x) < SNAP) { x = o.x - me.w; hit = id; side = "Left"; }
      else if (Math.abs(y - (o.y + o.h)) < SNAP) { y = o.y + o.h; hit = id; side = "Bottom"; }
      else if (Math.abs(y + me.h - o.y) < SNAP) { y = o.y - me.h; hit = id; side = "Top"; }
    }
    setPos({ ...pos, [d.id]: { ...me, x: Math.max(0, x), y: Math.max(60, y) } });
    setSnapped(hit); if (side && (d.id === "mac" || d.id === "tab")) setSide(d.id, side);
  }
  const up = () => { drag.current = null; setTimeout(() => setSnapped(null), 800); };

  return (
    <main>
      <section className="card canvas" style={{ flex: 1 }} ref={box} onPointerMove={onMove} onPointerUp={up}>
        <div style={{ position: "absolute", left: 28, top: 26, right: 28, display: "flex", justifyContent: "space-between", pointerEvents: "none" }}>
          <div className="col" style={{ gap: 6 }}><h1 className="h1">Arrange your desk</h1><span className="sub">Drag screens into place. The cursor crosses where edges touch.</span></div>
          <div style={{ display: "flex", gap: 8, pointerEvents: "auto", height: 44 }}>
            <button className="btn ghost" onClick={() => setPos(START)}>Auto-arrange</button>
            <button className="btn ind" onClick={() => localStorage.setItem("onedesk.layout", JSON.stringify(pos))}>Save layout</button>
          </div>
        </div>
        {Object.entries(pos).map(([id, p]) => {
          const [t, s, bg] = LABEL[id]; const on = (sel === "pc" && id.startsWith("pc")) || sel === id;
          return (
            <div key={id} className={"tile" + (on ? " sel" : "")} style={{ left: p.x, top: p.y, width: p.w, height: p.h, touchAction: "none" }} onPointerDown={(e) => onDown(e, id)}>
              <div style={{ background: bg }}><b style={{ color: id === "mac" ? "#fff" : "#1E1B4B", fontSize: p.w < 120 ? 13 : 14 }}>{t}</b><span style={{ fontSize: 12, color: id === "mac" ? "#E0E7FF" : "#3730A3" }}>{s}</span></div>
            </div>
          );
        })}
        {snapped && <span style={{ position: "absolute", left: pos.mac.x - 28, top: pos.mac.y - 42, fontSize: 12, fontWeight: 700, color: "#fff", background: "#16A34A", padding: "4px 10px", borderRadius: 999 }}>Snapped</span>}
      </section>
      <aside className="card col" style={{ width: 320, flexShrink: 0, padding: 26, gap: 22 }} aria-label="Selected device">
        {dev ? <>
          <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
            <span className="ico" style={{ width: 52, height: 52, background: "var(--ind)" }} />
            <div className="col"><h2 style={{ fontSize: 19, fontWeight: 800 }}>{dev.name}</h2><span className="sub" style={{ fontSize: 13 }}>{dev.os}</span></div>
          </div>
          <div className="col" style={{ gap: 10 }}><b style={{ fontSize: 13 }}>Sits on the</b>
            <Seg opts={["Left", "Right", "Top", "Bottom"] as Side[]} value={dev.side} onChange={(s) => setSide(dev.id, s)} label="Side" /></div>
          <label className="col" style={{ gap: 10, fontSize: 13, fontWeight: 700 }}>
            <span style={{ display: "flex", justifyContent: "space-between" }}>Switch delay<span style={{ color: "var(--ind-d)" }}>{switchDelay} ms</span></span>
            <input type="range" min={0} max={500} value={switchDelay} onChange={(e) => set("switchDelay", +e.target.value)} />
            <span style={{ fontWeight: 400, fontSize: 12 }} className="sub">Stops the cursor jumping by accident.</span>
          </label>
          <div className="rows">
            <label>Share clipboard<Check checked={settings.shareClip} onChange={(v) => setSetting("shareClip", v)} /></label>
            <label>Drag files across<Check checked={settings.dragFiles} onChange={(v) => setSetting("dragFiles", v)} /></label>
            <label>Only cross while Ctrl held<Check checked={settings.ctrlHeld} onChange={(v) => setSetting("ctrlHeld", v)} /></label>
          </div>
          <div style={{ flexGrow: 1 }} />
          {dev.role !== "Host" && <button className="btn danger" style={{ justifyContent: "center" }} onClick={() => { removeDevice(dev.id); setSel("pc"); }}>Remove from layout</button>}
        </> : <span className="sub">Select a screen.</span>}
      </aside>
    </main>
  );
}
