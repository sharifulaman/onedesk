import { useEffect, useState } from "react";
import { share } from "../api";
import { isRunning, useStore } from "../store/useStore";

/** Start/stop keyboard + mouse sharing with paired PCs on the same network. */
export function ShareCard({ onAdd, onArrange }: { onAdd: () => void; onArrange: () => void }) {
  const { peers, role, set, share: st, shareError, shareNote, toggleSharing } = useStore();
  const [can, setCan] = useState(true);
  useEffect(() => { share.canShare().then(setCan); }, []);

  if (!can) return null;
  const running = isRunning(st);
  const label = shareNote || (st.state === "connected" ? `Connected to ${st.detail || "device"}`
    : st.state === "listening" ? "Waiting for the other PCs to connect…"
    : st.state === "searching" ? "Looking for the host on your network…"
    : st.state === "disconnected" ? "Connection lost. Reconnecting…" : "");

  return (
    <section className="card share-card" aria-label="Share keyboard and mouse">
      <div className="col" style={{ gap: 4, minWidth: 0 }}>
        <b style={{ fontSize: 18 }}>Share keyboard &amp; mouse</b>
        <span className="sub" style={{ fontSize: 13 }}>
          {role === "host" ? "This PC's keyboard and mouse control the other PCs. Push the cursor past a screen edge." : "This PC receives the other PC's keyboard and mouse."}
        </span>
      </div>
      {peers.length === 0 ? (
        <div className="share-row"><span className="sub">Pair a device first.</span><button className="btn ind" onClick={onAdd}>Add device</button></div>
      ) : (
        <>
          <div className="share-row">
            <div className="seg" style={{ gridTemplateColumns: "1fr 1fr", minWidth: 220 }} role="group" aria-label="Role">
              <button className={role === "host" ? "on" : ""} disabled={running} onClick={() => set("role", "host")}>This PC is the host</button>
              <button className={role === "client" ? "on" : ""} disabled={running} onClick={() => set("role", "client")}>This PC receives</button>
            </div>
            {role === "host" && <button className="btn soft" onClick={onArrange}>Arrange screens</button>}
            <button className={"btn " + (running ? "danger" : "ind")} onClick={toggleSharing}>{running ? "Stop sharing" : "Start sharing"}</button>
          </div>
          {(label || shareError) && <div role="status" style={{ fontSize: 13, fontWeight: 600, color: shareError ? "var(--danger)" : st.state === "connected" ? "#15803D" : "var(--sub)" }}>{shareError || label}</div>}
          {role === "host" && running && <div className="sub" style={{ fontSize: 12 }}>Emergency exit: Ctrl+Alt+Esc returns control to this PC.</div>}
        </>)}
    </section>
  );
}
