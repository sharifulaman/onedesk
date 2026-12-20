import { useState } from "react";
import { useStore, Theme, Settings as S } from "../store/useStore";
import { Seg, Check } from "../components/ui";

const T = ({ k, title, sub }: { k: keyof S; title: string; sub?: string }) => {
  const { settings, setSetting } = useStore();
  return <label className="row"><span>{title}{sub && <small>{sub}</small>}</span><Check checked={settings[k]} onChange={(v) => setSetting(k, v)} /></label>;
};

const HOTKEYS = [["Bring the cursor home", "Ctrl Alt Esc"], ["Lock cursor to this screen", "Ctrl Alt L"], ["Pause / resume sharing", "Ctrl Alt P"], ["Jump: this PC, then others", "Ctrl Alt 1…5"]];

export function Settings() {
  const { theme, set, me, rename, switchDelay, shareError } = useStore();
  const [draft, setDraft] = useState<string | null>(null);
  return (
    <main className="col" style={{ gap: 14, flex: 1 }}>
      <h1 className="h1">Settings</h1>
      {shareError && <span role="alert" style={{ color: "var(--danger)", fontWeight: 600, fontSize: 13 }}>{shareError}</span>}
      <div className="settings-grid">
        <section className="sec"><h2>This device</h2>
          <div className="row"><span>Device name<small>Shown to other devices</small></span>
            <input className="name-in" style={{ width: 150, height: 38 }} aria-label="Device name" maxLength={40} value={draft ?? me} onChange={(e) => setDraft(e.target.value)} onBlur={() => { if (draft !== null && draft.trim() && draft.trim() !== me) rename(draft); setDraft(null); }} onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()} /></div>
          <T k="startup" title="Start with computer" />
          <T k="tray" title="Keep running in the tray" sub="Closing the window does not quit" /></section>
        <section className="sec"><h2>What others may do</h2>
          <T k="receiveFiles" title="Receive files" sub="From paired devices, into Downloads/OneDesk" />
          <T k="phoneControl" title="Let a paired phone control this PC" sub="Used by the Remote tab on the phone" /></section>
        <section className="sec" style={{ gap: 14 }}><h2>Appearance</h2>
          <div className="col" style={{ gap: 8 }}><b style={{ fontSize: 13 }}>Theme</b><Seg<Theme> opts={["Light", "Dark", "System"]} value={theme} onChange={(v) => set("theme", v)} /></div></section>
        <section className="sec"><h2>Mouse &amp; keyboard sharing</h2>
          <T k="shareClip" title="Share clipboard" sub="Text and pictures" />
          <T k="ctrlHeld" title="Only cross while Ctrl is held" />
          <T k="pauseFullscreen" title="Game mode" sub="Do not cross while an app is full screen (Windows)" />
          <label className="col" style={{ gap: 8, fontSize: 13, fontWeight: 700 }}>
            <span style={{ display: "flex", justifyContent: "space-between" }}>Switch delay<span style={{ color: "var(--ind-d)" }}>{switchDelay} ms</span></span>
            <input type="range" min={0} max={500} step={10} value={switchDelay} onChange={(e) => set("switchDelay", +e.target.value)} />
          </label>
          <span className="sub" style={{ fontSize: 12 }}>Changes apply the next time sharing starts.</span></section>
        <section className="sec"><h2>Hotkeys while sharing</h2>
          {HOTKEYS.map(([a, b]) => <div className="row" key={a}><span>{a}</span><span className="kbd">{b}</span></div>)}</section>
      </div>
      <span className="sub" style={{ fontSize: 12 }}>OneDesk 0.1.0 · Rust + Tauri</span>
    </main>
  );
}
