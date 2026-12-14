import { useEffect, useMemo, useRef, useState } from "react";
import { useStore, Side, Device } from "../store/useStore";
import { useDevices } from "../hooks";
import { inTauri } from "../api";
import { Seg, Check, Icon, kindIcon } from "../components/ui";

type Tile = { key: string; devId: string; label: string; sub: string; w: number; h: number; bg: string; fg: string; sfg: string };
type Pos = { x: number; y: number };
const SNAP = 12, PAD = 4;

function tilesFor(devices: Device[]): Tile[] {
  const out: Tile[] = [];
  for (const d of devices) {
    if (d.role === "Host") for (let i = 0; i < d.screens; i++) out.push({ key: `${d.id}:${i}`, devId: d.id, label: d.screens > 1 ? `${d.name} · ${i + 1}` : d.name, sub: inTauri ? (i === 0 ? "Main" : "") : i === 0 ? "2560×1440 · Main" : "1920×1080", w: 210, h: 132, bg: "#E0E7FF", fg: "#1E1B4B", sfg: "#3730A3" });
    else if (d.kind === "tablet") out.push({ key: `${d.id}:0`, devId: d.id, label: d.name, sub: d.role === "Extra screen" ? "Extra screen" : "Shares input", w: 100, h: 130, bg: "#FFEDD5", fg: "#431407", sfg: "#9A3412" });
    else out.push({ key: `${d.id}:0`, devId: d.id, label: d.name, sub: "Shares input", w: 170, h: 110, bg: "#4F46E5", fg: "#fff", sfg: "#E0E7FF" });
  }
  return out;
}

function initialPositions(tiles: Tile[], devices: Device[]): Record<string, Pos> {
  const pos: Record<string, Pos> = {}; let x = 70; let hostEnd = 70; let hostFirst: Pos = { x: 70, y: 120 };
  for (const t of tiles) if (devices.find((d) => d.id === t.devId)?.role === "Host") { pos[t.key] = { x, y: 120 }; if (x === 70) hostFirst = pos[t.key]; x += t.w + PAD; hostEnd = x; }
  let right = hostEnd, below = hostFirst.x + 80;
  for (const t of tiles) {
    if (pos[t.key]) continue;
    const side = devices.find((d) => d.id === t.devId)?.side ?? "Right";
    if (side === "Bottom") { pos[t.key] = { x: below, y: 120 + 132 + PAD + 2 }; below += t.w + PAD; }
    else if (side === "Top") { pos[t.key] = { x: hostFirst.x, y: Math.max(0, 120 - t.h - PAD) }; }
    else if (side === "Left") { pos[t.key] = { x: Math.max(0, hostFirst.x - t.w - PAD), y: 134 }; }
    else { pos[t.key] = { x: right, y: 134 }; right += t.w + PAD; }
  }
  return pos;
}

export function Layout() {
  const devices = useDevices();
  const { setSide, removeDevice, switchDelay, set, settings, setSetting } = useStore();
  const tiles = useMemo(() => tilesFor(devices), [devices]);
  const sig = tiles.map((t) => t.key).join("|");
  const [pos, setPos] = useState<Record<string, Pos>>(() => initialPositions(tiles, devices));
  useEffect(() => { setPos(initialPositions(tiles, devices)); }, [sig]); // eslint-disable-line
  const [sel, setSel] = useState<string>("");
  const [snapped, setSnapped] = useState<string | null>(null);
  const [zoom, setZoom] = useState(100);
  const [saved, setSaved] = useState(false);
  const drag = useRef<{ key: string; dx: number; dy: number } | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const clients = devices.filter((d) => d.role !== "Host");
  const selId = sel || clients[0]?.id || "";
  const dev = devices.find((d) => d.id === selId) ?? devices[0];
  const scale = zoom / 100;
  const tileOf = (k: string) => tiles.find((t) => t.key === k)!;

  function onDown(e: React.PointerEvent, key: string) {
    const r = box.current!.getBoundingClientRect(); const p = pos[key];
    drag.current = { key, dx: (e.clientX - r.left) / scale - p.x, dy: (e.clientY - r.top) / scale - p.y };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); setSel(tileOf(key).devId);
  }
  function onMove(e: React.PointerEvent) {
    const d = drag.current; if (!d) return;
    const r = box.current!.getBoundingClientRect(); const me = tileOf(d.key);
    let x = (e.clientX - r.left) / scale - d.dx, y = (e.clientY - r.top) / scale - d.dy; let hit: string | null = null; let side: Side | null = null;
    for (const t of tiles) {
      if (t.key === d.key) continue; const o = pos[t.key];
      if (Math.abs(x - (o.x + t.w)) < SNAP) { x = o.x + t.w; hit = t.key; side = "Right"; }
      else if (Math.abs(x + me.w - o.x) < SNAP) { x = o.x - me.w; hit = t.key; side = "Left"; }
      else if (Math.abs(y - (o.y + t.h)) < SNAP) { y = o.y + t.h; hit = t.key; side = "Bottom"; }
      else if (Math.abs(y + me.h - o.y) < SNAP) { y = o.y - me.h; hit = t.key; side = "Top"; }
    }
    setPos({ ...pos, [d.key]: { x: Math.max(0, x), y: Math.max(0, y) } });
    setSnapped(hit); if (side && devices.find((q) => q.id === me.devId)?.role !== "Host") setSide(me.devId, side);
  }
  const up = () => { drag.current = null; setTimeout(() => setSnapped(null), 800); };
  const save = () => { localStorage.setItem("onedesk.layout", JSON.stringify(pos)); setSaved(true); setTimeout(() => setSaved(false), 1500); };
  const snapTile = snapped ? tileOf(snapped) : null;

  return (
    <main className="split">
      <section className="card col layout-main">
        <div className="layout-head">
          <div className="col" style={{ gap: 6 }}><h1 className="h1">Arrange your desk</h1><span className="sub">Drag screens into place. The cursor crosses where edges touch.</span></div>
          <div style={{ display: "flex", gap: 8 }}>
            <button className="btn ghost" onClick={() => setPos(initialPositions(tiles, devices))}>Auto-arrange</button>
            <button className="btn ind" onClick={save}>{saved ? "Saved" : "Save layout"}</button>
          </div>
        </div>
        <div className="board" ref={box} onPointerMove={onMove} onPointerUp={up}>
          <div className="board-inner" style={{ transform: `scale(${scale})` }}>
            {tiles.map((t) => {
              const p = pos[t.key]; if (!p) return null; const on = selId === t.devId;
              return (
                <div key={t.key} className={"tile" + (on ? " sel" : "")} style={{ left: p.x, top: p.y, width: t.w, height: t.h, touchAction: "none" }} onPointerDown={(e) => onDown(e, t.key)}>
                  <div style={{ background: t.bg }}><b style={{ color: t.fg, fontSize: t.w < 120 ? 13 : 14, lineHeight: 1.25 }}>{t.label}</b>{t.sub && <span style={{ fontSize: t.w < 120 ? 11 : 12, color: t.sfg }}>{t.sub}</span>}</div>
                </div>
              );
            })}
            {snapTile && pos[snapTile.key] && <span className="snapped" style={{ left: pos[snapTile.key].x - 10, top: pos[snapTile.key].y - 38 }}>Snapped</span>}
          </div>
        </div>
        <div className="board-foot">
          <div className="legend">
            <span><i style={{ background: "#A5B4FC" }} />This PC</span><span><i style={{ background: "#4F46E5" }} />Shares input</span><span><i style={{ background: "#FDBA74" }} />Extra screen</span>
          </div>
          <div className="zoom" role="group" aria-label="Zoom">
            <button type="button" aria-label="Zoom out" onClick={() => setZoom((z) => Math.max(50, z - 25))}>−</button>
            <span>{zoom}%</span>
            <button type="button" aria-label="Zoom in" onClick={() => setZoom((z) => Math.min(150, z + 25))}>+</button>
          </div>
        </div>
      </section>

      <aside className="card col aside" style={{ width: 320, padding: 26, gap: 22 }} aria-label="Selected device">
        {dev ? <>
          <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
            <span className="ico" style={{ width: 52, height: 52, borderRadius: 16, background: "var(--ind)", color: "#fff" }}><Icon d={kindIcon[dev.kind]} size={24} /></span>
            <div className="col"><h2 style={{ fontSize: 19, fontWeight: 800 }}>{dev.name}</h2><span className="sub" style={{ fontSize: 13 }}>{dev.detail}</span></div>
          </div>
          {dev.role !== "Host" && <div className="col" style={{ gap: 10 }}><b style={{ fontSize: 13 }}>Sits on the</b>
            <Seg opts={["Left", "Right", "Top", "Bottom"] as Side[]} value={dev.side} onChange={(s) => { setSide(dev.id, s); setPos(initialPositions(tiles, devices.map((d) => (d.id === dev.id ? { ...d, side: s } : d)))); }} label="Side" /></div>}
          <label className="col" style={{ gap: 10, fontSize: 13, fontWeight: 700 }}>
            <span style={{ display: "flex", justifyContent: "space-between" }}>Switch delay<span style={{ color: "var(--ind-d)" }}>{switchDelay} ms</span></span>
            <input type="range" min={0} max={500} value={switchDelay} onChange={(e) => set("switchDelay", +e.target.value)} />
            <span className="sub" style={{ fontWeight: 400, fontSize: 12 }}>Stops the cursor jumping by accident.</span>
          </label>
          <div className="rows">
            <label>Share clipboard<Check checked={settings.shareClip} onChange={(v) => setSetting("shareClip", v)} /></label>
            <label>Drag files across<Check checked={settings.dragFiles} onChange={(v) => setSetting("dragFiles", v)} /></label>
            <label>Only cross while Ctrl held<Check checked={settings.ctrlHeld} onChange={(v) => setSetting("ctrlHeld", v)} /></label>
          </div>
          <div style={{ flexGrow: 1 }} />
          {dev.role !== "Host" && <button className="btn danger" style={{ justifyContent: "center" }} onClick={() => confirm(`Remove ${dev.name}?`) && removeDevice(dev.id)}>Remove from layout</button>}
        </> : <span className="sub">No devices yet.</span>}
      </aside>
    </main>
  );
}
