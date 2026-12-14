import { useState } from "react";
import { useStore, Theme } from "../store/useStore";
import { Seg, Check } from "../components/ui";

const T = ({ k, title, sub, dark }: { k: string; title: string; sub?: string; dark?: boolean }) => {
  const { settings, setSetting } = useStore();
  return <label className="row"><span>{title}{sub && <small style={dark ? { color: "#CBD5E1" } : undefined}>{sub}</small>}</span><Check checked={settings[k]} onChange={(v) => setSetting(k, v)} /></label>;
};

export function Settings() {
  const { theme, lang, set, me, rename } = useStore();
  const [draft, setDraft] = useState<string | null>(null);
  return (
    <main className="split settings-main">
      <nav className="card col settings-nav" style={{ padding: 18, gap: 4 }} aria-label="Settings sections">
        <h1 style={{ margin: "4px 10px 14px", fontSize: 24, fontWeight: 800, letterSpacing: -.6 }}>Settings</h1>
        {["General", "Hotkeys", "Clipboard & files", "Profiles", "Game mode", "Security", "Updates"].map((s, i) => (
          <a key={s} href={"#" + s} onClick={(e) => e.preventDefault()} style={{ display: "flex", alignItems: "center", justifyContent: "space-between", minHeight: 44, padding: "0 14px", borderRadius: 14, background: i === 0 ? "var(--ind-l)" : undefined, color: i === 0 ? "var(--ind-d)" : "var(--sub)", fontWeight: i === 0 ? 700 : 500 }}>{s}{s === "Updates" && <span style={{ fontSize: 11, fontWeight: 700, padding: "3px 8px", borderRadius: 999, background: "var(--ind)", color: "#fff" }}>New</span>}</a>
        ))}
        <div style={{ flexGrow: 1 }} /><span className="sub" style={{ padding: "0 14px", fontSize: 12 }}>OneDesk 0.1.0 · Rust + Tauri</span>
      </nav>
      <div className="settings-grid">
        <section className="sec"><h2>Startup &amp; connection</h2>
          <div className="row"><span>Device name<small>Shown to other devices</small></span>
            <input className="name-in" style={{ width: 150, height: 38 }} aria-label="Device name" maxLength={40} value={draft ?? me} onChange={(e) => setDraft(e.target.value)} onBlur={() => { if (draft !== null && draft.trim() && draft.trim() !== me) rename(draft); setDraft(null); }} onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()} /></div>
          <T k="startup" title="Start with computer" sub="Runs quietly in the tray" /><T k="reconnect" title="Auto-reconnect" sub="After sleep, restart or Wi‑Fi drop" /><T k="stuckKeys" title="Release stuck keys" sub="If a device disconnects mid-press" /></section>
        <section className="sec" style={{ gap: 14 }}><h2>Appearance &amp; language</h2>
          <div className="col" style={{ gap: 8 }}><b style={{ fontSize: 13 }}>Theme</b><Seg<Theme> opts={["Light", "Dark", "System"]} value={theme} onChange={(v) => set("theme", v)} /></div>
          <div className="col" style={{ gap: 8 }}><b style={{ fontSize: 13 }}>Language</b><Seg opts={["English", "বাংলা"] as const} value={lang} onChange={(v) => set("lang", v)} /></div></section>
        <section className="sec"><div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}><h2 style={{ margin: 0 }}>Hotkeys</h2><a href="#Settings" className="edit-all" onClick={(e) => e.preventDefault()}>Edit all</a></div>
          {[["Lock cursor", "Ctrl Alt L"], ["Jump to device 1–9", "Ctrl Alt 1…9"], ["Pause sharing", "Ctrl Alt P"], ["Clipboard history", "Ctrl Shift V"]].map(([a, b]) => <div className="row" key={a}><span>{a}</span><span className="kbd">{b}</span></div>)}</section>
        <section className="sec"><h2>Clipboard &amp; files</h2>
          <label className="row">Keep history<select className="sel"><option>Last 20 items</option><option>Last 50 items</option><option>Off</option></select></label>
          <label className="row">Max item size<select className="sel"><option>10 MB</option><option>50 MB</option></select></label>
          <T k="skipPw" title="Skip copied passwords" /><T k="dragFiles" title="Drag files between devices" /></section>
        <section className="sec"><div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}><h2 style={{ margin: 0 }}>Profiles</h2><button className="btn ghost" style={{ height: 36, padding: "0 14px", fontSize: 13 }}>+ New</button></div><div style={{ display: "flex", gap: 10 }}>
          <div className="col" style={{ flex: 1, borderRadius: 16, border: "2px solid var(--ind)", background: "var(--ind-l)", padding: "12px 14px" }}><b>Office</b><span style={{ fontSize: 12, color: "var(--ind-d)" }}>Auto on Office Wi‑Fi</span></div>
          <div className="col" style={{ flex: 1, borderRadius: 16, border: "1px solid var(--line2)", padding: "12px 14px" }}><b>Home</b><span className="sub" style={{ fontSize: 12 }}>Auto on Home‑5G</span></div></div></section>
        <section className="sec dk"><h2>Smart helpers</h2><T k="game" title="Game mode" sub="Pause sharing in full-screen apps" dark /><T k="shake" title="Shake to find cursor" sub="Glowing ring on the active screen" dark /></section>
      </div>
    </main>
  );
}
