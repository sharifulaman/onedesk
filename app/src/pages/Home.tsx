import { useStore } from "../store/useStore";
import { Icon, ICONS, kindIcon } from "../components/ui";
import type { Tab } from "../App";

export function Home({ go }: { go: (t: Tab) => void }) {
  const { devices, activeId, sharing, clips, setActive } = useStore();
  const active = devices.find((d) => d.id === activeId) ?? devices[0];
  const host = devices.find((d) => d.role === "Host");
  const clip = clips[0];
  return (
    <main className="col" style={{ gap: 18 }}>
      <div style={{ display: "flex", gap: 18 }}>
        <section className="card col" style={{ flex: 1, padding: "30px 34px", gap: 26 }} aria-label="Where your cursor is">
          <div style={{ display: "flex", justifyContent: "space-between", gap: 20 }}>
            <div className="col" style={{ gap: 10 }}>
              <span className="live">{sharing ? `Live · ${devices.length} devices on Office Wi‑Fi` : "Paused"}</span>
              <h1 style={{ fontSize: 40, lineHeight: 1.1, fontWeight: 800, letterSpacing: -1.2 }}>Your cursor is on<br /><span style={{ color: "var(--ind)" }}>{active.name}</span></h1>
              <p className="sub" style={{ maxWidth: 440, fontSize: 15 }}>Push past the right edge of {host?.name} to move across. Press Ctrl+Alt+L to lock it to one screen.</p>
            </div>
            <button className="btn dark" style={{ flexShrink: 0 }} onClick={() => go("Layout")}>Edit layout <Icon d={ICONS.arrow} size={16} /></button>
          </div>
          <div className="stage" aria-hidden>
            <div className="col" style={{ alignItems: "center" }}>
              <div className="screen" style={{ width: 200, height: 124 }}><div style={{ background: "#E0E7FF" }} /></div>
              <div style={{ width: 14, height: 22, background: "#CBD5E1" }} /><div style={{ width: 80, height: 6, borderRadius: 3, background: "#CBD5E1" }} />
              <b style={{ marginTop: 10, fontSize: 13 }}>{host?.name}</b>
            </div>
            <div className="col" style={{ alignItems: "center" }}>
              <div className="screen" style={{ width: 170, height: 108, boxShadow: "0 0 0 4px #C7D2FE" }}><div style={{ background: "#4F46E5" }} /></div>
              <div style={{ width: 200, height: 10, borderRadius: "0 0 10px 10px", background: "#CBD5E1" }} />
              <b style={{ marginTop: 10, fontSize: 13, color: "var(--ind-d)" }}>{active.name}</b>
            </div>
            <div className="col" style={{ alignItems: "center", marginLeft: 24 }}>
              <div className="screen" style={{ width: 92, height: 128 }}><div style={{ background: "#FFEDD5" }} /></div>
              <b style={{ marginTop: 10, fontSize: 13 }}>Galaxy Tab</b>
            </div>
          </div>
        </section>
        <div className="col" style={{ width: 300, flexShrink: 0, gap: 18 }}>
          <section className="card col" style={{ flex: 1, background: "#0F172A", color: "#fff", padding: 24, justifyContent: "space-between" }}>
            <span style={{ fontSize: 13, color: "#CBD5E1" }}>Input delay</span>
            <span style={{ fontSize: 52, fontWeight: 800, letterSpacing: -2, lineHeight: 1 }}>9<span style={{ fontSize: 20, color: "#CBD5E1" }}> ms</span></span>
            <span style={{ fontSize: 13, color: "#86EFAC" }}>Excellent · feels wired <i style={{ color: "#94A3B8" }}>(demo value)</i></span>
          </section>
          <section className="card col" style={{ flex: 1, padding: 24, justifyContent: "space-between" }}>
            <span className="sub" style={{ fontWeight: 500, fontSize: 13 }}>Shared clipboard</span>
            <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
              <span className="ico" style={{ background: "#FEF3C7", color: "#B45309" }}><Icon d={ICONS.img} size={20} /></span>
              <div className="col"><b>{clip?.text ?? "Empty"}</b><span className="sub" style={{ fontSize: 12 }}>{clip && `Copied on ${clip.from} · ${clip.ago} ago`}</span></div>
            </div>
            <span style={{ fontSize: 13, color: "#15803D", fontWeight: 600 }}>Ready to paste anywhere</span>
          </section>
        </div>
      </div>
      <section aria-label="Devices" style={{ display: "grid", gridTemplateColumns: "repeat(4,minmax(0,1fr))", gap: 18, flexGrow: 1 }}>
        {devices.map((d) => {
          const act = d.id === activeId;
          return (
            <article key={d.id} className={"dev" + (act ? " act" : "")} onClick={() => setActive(d.id)} style={{ cursor: "pointer" }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="ico" style={{ background: act ? "#4F46E5" : d.kind === "tablet" ? "#FFEDD5" : "#E0E7FF", color: act ? "#fff" : d.kind === "tablet" ? "#C2410C" : "#4338CA" }}><Icon d={kindIcon[d.kind]} /></span>
                <span className="chip">{act ? "Cursor here" : d.role}</span>
              </div>
              <div className="col" style={{ gap: 2 }}><b style={{ fontSize: 16 }}>{d.name}</b><span className="sub" style={{ fontSize: 13 }}>{d.detail}</span></div>
            </article>
          );
        })}
        <a href="#Devices" onClick={(e) => { e.preventDefault(); go("Devices"); }} className="col" style={{ borderRadius: 24, padding: 20, border: "2px dashed #CBD5E1", alignItems: "center", justifyContent: "center", gap: 8, fontWeight: 700 }}>
          <span className="ico" style={{ borderRadius: 999, background: "var(--card)" }}><Icon d={ICONS.plus} size={20} /></span>Add device
        </a>
      </section>
    </main>
  );
}
