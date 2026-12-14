import { useEffect, useState } from "react";
import { share, ShareState } from "../api";
import { useStore } from "../store/useStore";

const SIDES = ["left", "right", "top", "bottom"] as const;

/** Start/stop keyboard + mouse sharing with a paired PC on the same network. */
export function ShareCard({ onAdd }: { onAdd: () => void }) {
  const peers = useStore((s) => s.peers);
  const shareClip = useStore((s) => s.settings.shareClip);
  const [can, setCan] = useState(true);
  const [role, setRole] = useState<"host" | "client">("host");
  const [side, setSide] = useState<(typeof SIDES)[number]>("right");
  const [st, setSt] = useState<ShareState>({ role: "", state: "", detail: "" });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    share.canShare().then(setCan);
    share.status().then((s) => { setSt(s); if (s.role === "host" || s.role === "client") setRole(s.role); });
    let off = () => {};
    share.onState((s) => { if (s.state.startsWith("clip-")) return; setSt(s); if (s.state === "error") setErr(s.detail); }).then((f) => (off = f));
    return () => off();
  }, []);

  if (!can) return null;
  const running = ["listening", "searching", "connected", "disconnected"].includes(st.state);
  const start = async () => { setErr(""); setBusy(true); try { await share.start(role, side, undefined, shareClip); } catch (e) { setErr(String(e)); } setBusy(false); };
  const stop = () => { share.stop(); setErr(""); };
  const label = st.state === "connected" ? `Connected to ${st.detail || "device"}`
    : st.state === "listening" ? "Waiting for the other PC to connect…"
    : st.state === "searching" ? "Looking for the host on your network…"
    : st.state === "disconnected" ? "Connection lost. Reconnecting…" : "";

  return (
    <section className="card share" aria-label="Share keyboard and mouse">
      <div className="col" style={{ gap: 4, minWidth: 0 }}>
        <b style={{ fontSize: 18 }}>Share keyboard &amp; mouse</b>
        <span className="sub" style={{ fontSize: 13 }}>
          {role === "host" ? "This PC's keyboard and mouse control the other PC. Push the cursor past the screen edge." : "This PC receives the other PC's keyboard and mouse."}
        </span>
      </div>
      {peers.length === 0 ? (
        <div className="share-row"><span className="sub">Pair a device first.</span><button className="btn ind" onClick={onAdd}>Add device</button></div>
      ) : (
        <>
          <div className="share-row">
            <div className="seg" style={{ gridTemplateColumns: "1fr 1fr", minWidth: 220 }} role="group" aria-label="Role">
              <button className={role === "host" ? "on" : ""} disabled={running} onClick={() => setRole("host")}>This PC is the host</button>
              <button className={role === "client" ? "on" : ""} disabled={running} onClick={() => setRole("client")}>This PC receives</button>
            </div>
            {role === "host" && (
              <label className="sub" style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13 }}>Other PC is on the
                <select className="sel" value={side} disabled={running} onChange={(e) => setSide(e.target.value as typeof side)}>
                  {SIDES.map((x) => <option key={x} value={x}>{x}</option>)}
                </select>
              </label>)}
            {running ? <button className="btn danger" onClick={stop}>Stop sharing</button>
              : <button className="btn ind" disabled={busy} onClick={start}>Start sharing</button>}
          </div>
          {(label || err) && <div role="status" style={{ fontSize: 13, fontWeight: 600, color: err ? "var(--danger)" : st.state === "connected" ? "#15803D" : "var(--sub)" }}>{err || label}</div>}
          {role === "host" && running && <div className="sub" style={{ fontSize: 12 }}>Emergency exit: Ctrl+Alt+Esc returns control to this PC.</div>}
        </>)}
    </section>
  );
}
