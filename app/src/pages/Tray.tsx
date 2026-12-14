import { useStore } from "../store/useStore";
import { useDevices } from "../hooks";
import { inTauri } from "../api";
import { Icon, ICONS } from "../components/ui";
import type { Tab } from "../App";

const clipIcon = { image: [ICONS.img, "#FEF3C7", "#B45309"], file: [ICONS.file, "#DCFCE7", "#15803D"], link: [ICONS.link, "var(--soft)", "var(--sub)"], text: ["", "var(--soft)", "var(--sub)"] } as const;

export function Tray({ go }: { go: (t: Tab) => void }) {
  const { clips, clipQuery, set, clearClips, togglePin, activeId, setActive, sharing, toggleSharing } = useStore();
  const devices = useDevices();
  const q = clipQuery.toLowerCase();
  const list = (inTauri ? [] : clips).filter((c) => c.text.toLowerCase().includes(q)).sort((a, b) => +!!b.pinned - +!!a.pinned);
  return (
    <div className="tray">
        <div className="col tray-title">
          <span style={{ fontSize: 13, fontWeight: 700, color: "var(--ind-d)" }}>Always one click away</span>
          <h1 style={{ fontSize: 34, fontWeight: 800, letterSpacing: -1, lineHeight: 1.1 }}>Tray menu &amp; clipboard history</h1>
          <p style={{ color: "#334155" }}>Click the OneDesk icon in the taskbar, or press Ctrl+Shift+V for history.</p>
        </div>
        <section className="pop pop-clip">
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}><h2 style={{ fontSize: 16, fontWeight: 800 }}>Clipboard history</h2><button className="btn soft" style={{ height: 36, fontSize: 12 }} onClick={clearClips}>Clear</button></div>
          <label style={{ display: "flex", alignItems: "center", gap: 8, height: 44, padding: "0 14px", borderRadius: 14, background: "var(--soft)", color: "var(--mute)" }}><Icon d={ICONS.search} size={16} />
            <input type="search" placeholder="Search copied items" value={clipQuery} onChange={(e) => set("clipQuery", e.target.value)} style={{ border: 0, background: "transparent", font: "inherit", color: "var(--ink)", outline: 0, flexGrow: 1 }} /></label>
          <div className="col" style={{ gap: 6 }}>
            {list.map((c) => { const [d, bg, fg] = clipIcon[c.kind]; return (
              <button key={c.id} className={"clip" + (c.pinned ? " pin" : "")} onClick={() => togglePin(c.id)} title="Click to pin / unpin">
                <span className="ico" style={{ width: 40, height: 40, borderRadius: 12, background: bg, color: fg, fontWeight: 800 }}>{d ? <Icon d={d} size={18} /> : "Aa"}</span>
                <span className="col" style={{ flexGrow: 1, minWidth: 0 }}><b style={{ whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>{c.text}</b><span className="sub" style={{ fontSize: 12 }}>{c.from} · {c.ago}</span></span>
                {c.pinned && <Icon d={ICONS.pin} size={16} stroke="#4F46E5" fill="#4F46E5" />}
              </button>); })}
            {!list.length && <span className="sub" style={{ textAlign: "center", padding: 16 }}>{inTauri ? "Clipboard history is not available yet." : "Nothing here"}</span>}
          </div>
          <span className="sub" style={{ fontSize: 12, textAlign: "center" }}>Copied passwords are never saved</span>
        </section>
        <section className="pop pop-menu">
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ display: "flex", alignItems: "center", gap: 10 }}><img src="/logo.svg" alt="" width={32} height={32} style={{ borderRadius: 10 }} /><b style={{ fontSize: 16, fontWeight: 800 }}>OneDesk</b></span>
            <button aria-pressed={sharing} onClick={toggleSharing} className={"sw" + (sharing ? " on" : "")} style={{ width: 52, height: 32, border: 0 }}><i style={{ width: 24, height: 24 }} /></button>
          </div>
          <div className="col" style={{ gap: 6 }}>
            <b className="sub" style={{ fontSize: 12 }}>Cursor is on</b>
            {devices.map((d, i) => { const a = d.id === activeId; return (
              <a key={d.id} href="#" onClick={(e) => { e.preventDefault(); setActive(d.id); }} style={{ display: "flex", alignItems: "center", justifyContent: "space-between", minHeight: 44, padding: "0 12px", borderRadius: 14, background: a ? "var(--ind)" : undefined, color: a ? "#fff" : undefined, fontWeight: a ? 700 : 600 }}>{d.name}{a && " · active"}<span style={{ fontSize: 11, opacity: .8 }}>Ctrl Alt {i + 1}</span></a>); })}
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(4,1fr)", gap: 8 }}>
            {[["Lock", ICONS.lock], ["Pause", ICONS.pause], ["Game", ICONS.game], ["Find", ICONS.find]].map(([l, d]) => <button key={l} className="col" style={{ height: 68, borderRadius: 16, border: 0, background: l === "Game" ? "#0F172A" : "var(--soft)", color: l === "Game" ? "#fff" : undefined, fontSize: 11, fontWeight: 600, alignItems: "center", justifyContent: "center", gap: 6 }}><Icon d={d} size={18} />{l}</button>)}
          </div>
          {!inTauri && <div className="col" style={{ gap: 8, background: "var(--soft2)", borderRadius: 16, padding: "12px 14px" }}>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 13 }}><b>report.pdf → MacBook Air</b><span className="sub">64%</span></div>
            <div className="bar" role="progressbar" aria-valuenow={64} aria-valuemin={0} aria-valuemax={100}><div style={{ width: "64%" }} /></div>
            <span className="sub" style={{ fontSize: 12 }}>24 MB of 38 MB · 6 s left</span>
          </div>}
          <div style={{ display: "flex", gap: 8 }}><button className="btn dark" style={{ flexGrow: 1, justifyContent: "center" }} onClick={() => go("Home")}>Open OneDesk</button><button className="btn soft">Quit</button></div>
        </section>
        <div className="taskbar"><span className="tb-icon"><img src="/logo.svg" alt="" width={30} height={30} style={{ borderRadius: 8 }} /></span><span className="col" style={{ alignItems: "flex-end", fontWeight: 600 }}><span>{new Date().toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}</span><span>{new Date().toLocaleDateString("en-GB")}</span></span></div>
    </div>
  );
}
