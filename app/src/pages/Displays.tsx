import { useState } from "react";
import { useDevices } from "../hooks";
import { inTauri } from "../api";
import { Seg } from "../components/ui";
import { Qr } from "../components/Qr";
import { ScreenShare } from "../components/ScreenShare";
import type { Tab } from "../App";

export function Displays({ go }: { go: (t: Tab) => void }) {
  const [mode, setMode] = useState<"Extend" | "Mirror">("Extend");
  const [picture, setPicture] = useState<"Sharp text" | "Auto" | "Smooth">("Auto");
  const devices = useDevices();
  const target = devices.find((d) => d.role !== "Host");
  const [res, setRes] = useState("1920×1200"); const [fps, setFps] = useState("60 fps"); const [on, setOn] = useState(true);
  const [copied, setCopied] = useState(false);
  if (inTauri) return <main className="split"><ScreenShare onAdd={() => go("Devices")} /></main>;
  const link = "http://192.168.1.20:7777/r/abc123"; // placeholder until the browser receiver exists (spec F16)
  return (
    <main className="split">
      <section className="card col disp-main">
        <div className="disp-head">
          <div className="col" style={{ gap: 6 }}>
            <span style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13, fontWeight: 600, color: "#C2410C" }}><i style={{ width: 8, height: 8, borderRadius: 999, background: "#F97316", boxShadow: "0 0 0 4px #FFEDD5" }} />{on ? `Streaming · 34 ms · ${fps}${inTauri ? " (preview)" : ""}` : "Stopped"}</span>
            <h1 className="h1">{target ? `${target.name} is your extra screen` : "Pick a device as your extra screen"}</h1>
            {inTauri && <span className="sub" style={{ fontSize: 13 }}>Preview only: extended screen is not built yet. These controls show the planned design.</span>}
          </div>
          <button className="btn danger" style={{ alignSelf: "flex-start" }} onClick={() => setOn(!on)}>{on ? "Stop" : "Start"}</button>
        </div>
        <div className="disp-body">
          <div className="disp-stage" style={{ opacity: on ? 1 : .5 }}>
            <div className="screen" style={{ width: 220, height: 138 }}><div style={{ background: "#E0E7FF" }} /></div>
            <svg width="40" height="20" viewBox="0 0 40 20" fill="none" stroke="#94A3B8" strokeWidth="2" aria-hidden><path d="M2 10h34" strokeDasharray="3 4" /><path d="M30 4l6 6-6 6" /></svg>
            <div style={{ width: 170, height: 236, borderRadius: 18, background: "#0F172A", padding: 8, boxShadow: "0 0 0 4px #FED7AA", transform: mode === "Mirror" ? "rotate(90deg) scale(.7)" : undefined, transition: "transform .2s" }}>
              <div style={{ width: "100%", height: "100%", borderRadius: 11, background: "#FFF7ED", padding: 10, display: "flex", flexDirection: "column", gap: 8 }}>
                <span style={{ height: 56, borderRadius: 6, background: "#fff", boxShadow: "0 2px 6px rgba(15,23,42,.08)" }} /><span style={{ height: 80, borderRadius: 6, background: "#fff", boxShadow: "0 2px 6px rgba(15,23,42,.08)" }} /><span style={{ height: 24, width: "60%", borderRadius: 6, background: "#FED7AA" }} />
              </div>
            </div>
          </div>
          <div className="col disp-ctl">
            <div className="col" style={{ gap: 8 }}><b style={{ fontSize: 13 }}>Mode</b><Seg opts={["Extend", "Mirror"] as const} value={mode} onChange={(v) => setMode(v)} label="Mode" /></div>
            <div className="col" style={{ gap: 8 }}><b style={{ fontSize: 13 }}>Picture</b>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(3,1fr)", gap: 8 }}>
                {(["Sharp text", "Auto", "Smooth"] as const).map((p) => <button key={p} aria-pressed={p === picture} onClick={() => setPicture(p)} style={{ height: 64, borderRadius: 16, border: p === picture ? "2px solid var(--ind)" : "1px solid var(--line2)", background: p === picture ? "var(--ind-l)" : "var(--card)", color: p === picture ? "var(--ind-d)" : "var(--ink)", fontWeight: p === picture ? 700 : 600, fontSize: 13 }}>{p}</button>)}
              </div></div>
            <div className="rows">
              <label>Resolution<select value={res} onChange={(e) => setRes(e.target.value)} className="sel"><option>1920×1200</option><option>1280×800</option></select></label>
              <label>Frame rate<select value={fps} onChange={(e) => setFps(e.target.value)} className="sel"><option>60 fps</option><option>30 fps</option></select></label>
            </div>
            <span className="sub" style={{ fontSize: 12 }}>GPU encoding · 18 Mbps · 0.2% frames dropped</span>
          </div>
        </div>
      </section>
      <aside className="col aside" style={{ width: 300, gap: 18 }}>
        <section className="card col" style={{ background: "#0F172A", color: "#fff", padding: 24, gap: 14 }}>
          <h2 style={{ fontSize: 18, fontWeight: 800 }}>Any screen, no app</h2>
          <span style={{ fontSize: 13, color: "#CBD5E1" }}>Scan with a tablet or phone on the same Wi‑Fi.</span>
          <Qr text={link} />
          <button className="btn" style={{ background: "#fff", color: "#0F172A", justifyContent: "center", fontWeight: 700 }} onClick={() => { navigator.clipboard?.writeText(link); setCopied(true); setTimeout(() => setCopied(false), 1500); }}>{copied ? "Copied" : "Copy link"}</button>
        </section>
        <section className="card col" style={{ flexGrow: 1, padding: 22, gap: 12 }}>
          <h2 style={{ fontSize: 15, fontWeight: 800 }}>Ready to use</h2>
          {devices.filter((d) => d.role !== "Host" && d.online).map((d) => (
            <div key={d.id} style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}><div className="col"><b>{d.name}</b><span className="sub" style={{ fontSize: 12 }}>OneDesk app</span></div><button className="btn ind">Use</button></div>
          ))}
          {!devices.some((d) => d.role !== "Host" && d.online) && <span className="sub" style={{ fontSize: 13 }}>No paired device is online.</span>}
        </section>
      </aside>
    </main>
  );
}
