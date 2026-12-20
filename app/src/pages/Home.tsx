import { isRunning, useStore, Device } from "../store/useStore";
import { useDevices } from "../hooks";
import { ShareCard } from "../components/ShareCard";
import { Icon, ICONS, kindIcon } from "../components/ui";
import type { Tab } from "../App";

const Cursor = ({ c = "#4F46E5", size = 22 }: { c?: string; size?: number }) => <svg width={size} height={size} viewBox="0 0 24 24" fill={c} stroke="#fff" strokeWidth="1.5" aria-hidden><path d="M5 3l14 8-6 1.5L10 19z" /></svg>;

function Screen({ d, active }: { d: Device; active: boolean }) {
  if (d.kind === "tablet") return (
    <div className="col" style={{ alignItems: "center" }}>
      <div className="screen" style={{ width: 92, height: 128 }}><div style={{ background: "#FFEDD5" }} /></div>
      <b className="cap">{d.name}</b>
    </div>);
  if (d.kind === "laptop") return (
    <div className="col" style={{ alignItems: "center" }}>
      <div style={{ width: 170, height: 108, borderRadius: "10px 10px 0 0", background: "#0F172A", padding: "6px 6px 0", boxShadow: active ? "0 0 0 4px #C7D2FE" : undefined }}>
        <div style={{ width: "100%", height: "100%", borderRadius: "6px 6px 0 0", background: active ? "#4F46E5" : "#E0E7FF", display: "flex", alignItems: "center", justifyContent: "center" }}>{active && <Cursor c="#fff" size={20} />}</div>
      </div>
      <div style={{ width: 200, height: 10, borderRadius: "0 0 10px 10px", background: "#CBD5E1" }} />
      <b className="cap" style={{ color: active ? "var(--ind-d)" : undefined }}>{d.name}</b>
    </div>);
  return (
    <div className="col" style={{ alignItems: "center" }}>
      <div className="screen" style={{ width: 200, height: 124, boxShadow: active ? "0 0 0 4px #C7D2FE" : undefined }}>
        <div style={{ background: "#E0E7FF", display: "flex", alignItems: "flex-end", padding: 8, gap: 6 }}>
          <span style={{ width: 46, height: 30, borderRadius: 4, background: "#fff" }} /><span style={{ width: 60, height: 44, borderRadius: 4, background: "#fff" }} />
        </div>
      </div>
      <div style={{ width: 14, height: 22, background: "#CBD5E1" }} /><div style={{ width: 80, height: 6, borderRadius: 3, background: "#CBD5E1" }} />
      <b className="cap">{d.name}</b>
    </div>);
}

export function Home({ go }: { go: (t: Tab) => void }) {
  const devices = useDevices();
  const { share, clips, me, shareNote } = useStore();
  const sharing = isRunning(share);
  const host = devices.find((d) => d.role === "Host") ?? devices[0];
  const clip = clips[0];
  const online = devices.filter((d) => d.online).length;
  const shown = devices.slice(0, 3);
  return (
    <main className="col" style={{ gap: 18 }}>
      <div className="home-top">
        <section className="card col home-hero" aria-label="Where your cursor is">
          <div className="hero-head">
            <div className="col" style={{ gap: 10 }}>
              <span className="live">{sharing ? <><i />{share.state === "connected" ? `Connected to ${share.detail}` : "Sharing is on"}</> : "Sharing is off"}</span>
              <h1 className="hero">One keyboard for<br /><span style={{ color: "var(--ind)" }}>{online} device{online === 1 ? "" : "s"}</span></h1>
              <p className="sub" style={{ maxWidth: 440, fontSize: 15 }}>{shareNote || `Push past a screen edge of ${host?.name || me} to move across. Press Ctrl+Alt+L to lock it to one screen.`}</p>
            </div>
            <button className="btn dark" style={{ flexShrink: 0 }} onClick={() => go("Layout")}>Edit layout <Icon d={ICONS.arrow} size={16} /></button>
          </div>
          <div className="stage" aria-hidden>
            {shown.map((d, i) => (
              <div key={d.id} style={{ display: "contents" }}>
                {i === 1 && <div className="trail"><i style={{ background: "#A5B4FC" }} /><i style={{ background: "#818CF8" }} /><i style={{ background: "#6366F1" }} /><Cursor /></div>}
                {i === 2 && <div style={{ width: 24 }} />}
                <Screen d={d} active={false} />
              </div>
            ))}
            {shown.length < 2 && <span className="sub" style={{ alignSelf: "center", padding: "0 24px" }}>Add a device to share your keyboard and mouse.</span>}
          </div>
        </section>

        <div className="side-col">
          <section className="card col stat dark">
            <span style={{ fontSize: 13, color: "#CBD5E1" }}>Send files</span>
            <span style={{ fontWeight: 600 }}>Drop a file on the Files page to send it to another device.</span>
            <button className="btn" style={{ background: "#fff", color: "#0F172A", justifyContent: "center", fontWeight: 700 }} onClick={() => go("Files")}>Open Files</button>
          </section>
          <section className="card col stat">
            <span className="sub" style={{ fontWeight: 500, fontSize: 13 }}>Shared clipboard</span>
            {!clip ? <span style={{ fontWeight: 600 }}>Nothing copied yet.</span> : (
              <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                <span className="ico" style={{ background: "#FEF3C7", color: "#B45309" }}><Icon d={ICONS.img} size={20} /></span>
                <div className="col" style={{ minWidth: 0 }}><b style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{clip.text}</b><span className="sub" style={{ fontSize: 12 }}>Copied on {clip.from}</span></div>
              </div>)}
            <button className="btn soft" style={{ justifyContent: "center" }} onClick={() => go("Clipboard")}>History</button>
          </section>
        </div>
      </div>

      <ShareCard onAdd={() => go("Devices")} onArrange={() => go("Layout")} />

      <section aria-label="Devices" className="cols4">
        {devices.map((d) => (
          <article key={d.id} className="dev">
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <span className="ico" style={{ background: d.kind === "tablet" ? "#FFEDD5" : "#E0E7FF", color: d.kind === "tablet" ? "#C2410C" : "#4338CA" }}><Icon d={kindIcon[d.kind]} /></span>
              <span className="chip">{d.role === "Host" ? "This device" : d.online ? "Online" : "Offline"}</span>
            </div>
            <div className="col" style={{ gap: 2 }}><b style={{ fontSize: 16 }}>{d.name}</b><span className="sub" style={{ fontSize: 13 }}>{d.detail}</span></div>
          </article>
        ))}
        <a href="#Devices" onClick={(e) => { e.preventDefault(); go("Devices"); }} className="add">
          <span className="ico" style={{ borderRadius: 999, background: "var(--card)", boxShadow: "0 4px 12px rgba(15,23,42,.08)" }}><Icon d={ICONS.plus} size={20} /></span>Add device
        </a>
      </section>
    </main>
  );
}
