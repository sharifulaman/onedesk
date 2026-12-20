import { useState } from "react";
import { useStore, Clip } from "../store/useStore";
import { Check, Icon, ICONS } from "../components/ui";

const look = { image: [ICONS.img, "#FEF3C7", "#B45309"], link: [ICONS.link, "var(--soft)", "var(--sub)"], text: ["", "var(--soft)", "var(--sub)"] } as const;
const ago = (at: number) => { const m = Math.floor((Date.now() - at) / 60000); return m < 1 ? "just now" : m < 60 ? `${m} min ago` : m < 1440 ? `${Math.floor(m / 60)} h ago` : `${Math.floor(m / 1440)} d ago`; };

export function Clipboard() {
  const { clips, clipQuery, set, clearClips, togglePin, settings, setSetting } = useStore();
  const [copied, setCopied] = useState("");
  const q = clipQuery.toLowerCase();
  const list = clips.filter((c) => c.text.toLowerCase().includes(q)).sort((a, b) => +!!b.pinned - +!!a.pinned);
  const copy = (c: Clip) => navigator.clipboard?.writeText(c.text).then(() => { setCopied(c.id); setTimeout(() => setCopied(""), 1200); });

  return (
    <main className="col" style={{ gap: 18, flex: 1 }}>
      <section className="card col" style={{ padding: 26, gap: 14 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10 }}>
          <h1 className="h1">Clipboard history</h1>
          <button className="btn soft" onClick={clearClips}>Clear</button>
        </div>
        <span className="sub" style={{ fontSize: 13 }}>Copies made while sharing is running. Entries that password managers mark as private are not sent (Windows).</span>
        <label style={{ display: "flex", alignItems: "center", gap: 8, height: 44, padding: "0 14px", borderRadius: 14, background: "var(--soft)", color: "var(--mute)" }}><Icon d={ICONS.search} size={16} />
          <input type="search" placeholder="Search copied items" value={clipQuery} onChange={(e) => set("clipQuery", e.target.value)} style={{ border: 0, background: "transparent", font: "inherit", color: "var(--ink)", outline: 0, flexGrow: 1, minWidth: 0, height: 40 }} /></label>
        <div className="col" style={{ gap: 6 }}>
          {list.map((c) => { const [d, bg, fg] = look[c.kind]; return (
            <div key={c.id} style={{ display: "flex", gap: 6, minWidth: 0 }}>
              <button className={"clip" + (c.pinned ? " pin" : "")} style={{ flexGrow: 1, minWidth: 0 }} disabled={c.kind === "image"} onClick={() => copy(c)} title={c.kind === "image" ? "Pictures are listed but not stored" : "Copy again"}>
                <span className="ico" style={{ width: 40, height: 40, borderRadius: 12, background: bg, color: fg, fontWeight: 800 }}>{d ? <Icon d={d} size={18} /> : "Aa"}</span>
                <span className="col" style={{ flexGrow: 1, minWidth: 0 }}><b style={{ whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>{c.text}</b><span className="sub" style={{ fontSize: 12 }}>{copied === c.id ? "Copied" : `${c.from} · ${ago(c.at)}`}</span></span>
              </button>
              <button className="btn soft" style={{ width: 44, padding: 0, justifyContent: "center", flexShrink: 0 }} aria-pressed={!!c.pinned} aria-label={c.pinned ? "Unpin" : "Pin"} onClick={() => togglePin(c.id)}><Icon d={ICONS.pin} size={16} fill={c.pinned ? "currentColor" : "none"} /></button>
            </div>); })}
          {!list.length && <span className="sub" style={{ textAlign: "center", padding: 16 }}>Nothing here yet.</span>}
        </div>
        <div className="rows"><label>Keep history after restart (stored unencrypted on this PC)<Check checked={settings.keepHistory} onChange={(v) => setSetting("keepHistory", v)} /></label></div>
      </section>
    </main>
  );
}
