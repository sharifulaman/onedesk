import { useEffect, useRef, useState } from "react";
import { files, inTauri } from "../api";
import { useStore } from "../store/useStore";
import { useDevices } from "../hooks";
import { Check, Icon, ICONS } from "../components/ui";
import type { Tab } from "../App";

export function Files({ go }: { go: (t: Tab) => void }) {
  const peers = useDevices().filter((d) => d.role !== "Host");
  const { transfers, settings, setSetting, shareError } = useStore();
  const [pick, setPick] = useState("");
  const [err, setErr] = useState("");
  const target = peers.find((d) => d.id === pick) ?? peers.find((d) => d.online) ?? peers[0];
  const to = useRef(target?.id); to.current = target?.id;

  const send = (paths: string[]) => {
    if (!paths.length) return;
    if (!to.current) { setErr("Pair a device first."); return; }
    setErr("");
    files.send(to.current, paths).catch((e) => setErr(String(e)));
  };
  useEffect(() => {
    let off = () => {}, dead = false;
    files.onDrop(send).then((f) => (dead ? f() : (off = f)));
    return () => { dead = true; off(); };
  }, []); // eslint-disable-line

  return (
    <main className="col" style={{ gap: 18, flex: 1 }}>
      <section className="card col" style={{ padding: 26, gap: 16 }}>
        <div className="col" style={{ gap: 6 }}>
          <h1 className="h1">Send files and folders</h1>
          <span className="sub">Drop files onto this window, or choose them. They go straight to the other device, encrypted.</span>
        </div>
        {!peers.length ? (
          <div className="share-row"><span className="sub">Pair a device first.</span><button className="btn ind" onClick={() => go("Devices")}>Add device</button></div>
        ) : (
          <>
            <label className="sub" style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>Send to
              <select className="sel" value={target?.id} onChange={(e) => setPick(e.target.value)}>
                {peers.map((d) => <option key={d.id} value={d.id}>{d.name}{d.online ? "" : " (offline)"}</option>)}
              </select>
            </label>
            <button className="add" style={{ minHeight: 140, width: "100%" }} onClick={() => files.pick().then(send)}>
              <Icon d={ICONS.file} size={24} />Drop files or folders here, or click to choose files
            </button>
            <button className="btn soft" style={{ alignSelf: "flex-start" }} onClick={() => files.pickFolders().then(send)}>Choose a folder</button>
          </>
        )}
        {(err || shareError) && <span role="alert" style={{ color: "var(--danger)", fontWeight: 600, fontSize: 13 }}>{err || shareError}</span>}
        {!inTauri && <span className="sub" style={{ fontSize: 12 }}>Browser preview: sending works inside the app.</span>}
        <div className="rows"><label>Receive files into Downloads/OneDesk<Check checked={settings.receiveFiles} onChange={(v) => setSetting("receiveFiles", v)} /></label></div>
      </section>

      <section className="card col" style={{ padding: 26, gap: 12 }} aria-label="Transfers">
        <h2 style={{ fontSize: 16, fontWeight: 800 }}>Transfers</h2>
        {!transfers.length && <span className="sub" style={{ fontSize: 13 }}>Nothing sent or received yet.</span>}
        {transfers.map((t, i) => (
          <div key={i} className="col" style={{ gap: 6 }}>
            <div style={{ display: "flex", justifyContent: "space-between", gap: 10, fontSize: 13 }}>
              <b style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", minWidth: 0 }}>{t.dir === "send" ? "↑" : "↓"} {t.name}</b>
              <span className="sub" style={{ color: t.state === "failed" ? "var(--danger)" : undefined }}>{t.state === "moving" ? `${t.pct}%` : t.state === "failed" ? "Failed" : "Done"}</span>
            </div>
            {t.state === "moving" && <div className="bar" role="progressbar" aria-valuenow={t.pct} aria-valuemin={0} aria-valuemax={100}><div style={{ width: `${t.pct}%` }} /></div>}
            {t.note && <span className="sub" style={{ fontSize: 12, overflowWrap: "anywhere" }}>{t.note}</span>}
          </div>
        ))}
      </section>
    </main>
  );
}
