import { useEffect, useRef, useState } from "react";
import { api, inTauri, Peer } from "../api";
import { Icon, ICONS } from "../components/ui";


export function Devices() {
    const [addr, setAddr] = useState("");
  const [digits, setDigits] = useState<string[]>(Array(6).fill(""));
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [peers, setPeers] = useState<Peer[]>([]);
  const [myCode, setMyCode] = useState("");
  const [left, setLeft] = useState(120);
  const refs = useRef<(HTMLInputElement | null)[]>([]);

  const refreshPeers = () => api.listPeers().then(setPeers).catch(() => {});
  const newCode = () => api.startPairing().then((c) => { setMyCode(c); setLeft(120); }).catch((e) => setMsg({ ok: false, text: String(e) }));
  useEffect(() => {
    refreshPeers(); newCode();
    let off = () => {};
    api.onPairResult((r) => { setMsg(r.ok ? { ok: true, text: "Paired." } : { ok: false, text: r.error ?? "Pairing failed" }); refreshPeers(); newCode(); }).then((f) => (off = f));
    const t = setInterval(() => setLeft((l) => (l > 0 ? l - 1 : 0)), 1000);
    return () => { off(); clearInterval(t); };
  }, []);
  useEffect(() => { if (left === 0) newCode(); }, [left]);

  async function doPair() {
    setBusy(true); setMsg(null);
    try { await api.pairWith(addr.trim(), digits.join("")); setMsg({ ok: true, text: "Paired." }); setDigits(Array(6).fill("")); refreshPeers(); }
    catch (e) { setMsg({ ok: false, text: String(e) }); } finally { setBusy(false); }
  }
  function setD(i: number, v: string) {
    if (!/^\d?$/.test(v)) return;
    const n = [...digits]; n[i] = v; setDigits(n);
    if (v && i < 5) refs.current[i + 1]?.focus();
  }
  return (
    <main>
      <section className="card col" style={{ flex: 1, padding: 34, gap: 26 }}>
        <div className="col" style={{ gap: 6 }}><h1 className="h1">Add a device</h1><span className="sub">Pair once. After that, your devices connect on their own.</span></div>
        <label className="col" style={{ gap: 8, fontSize: 13, fontWeight: 700 }}>Address of the other device
          <input value={addr} onChange={(e) => setAddr(e.target.value)} placeholder="192.168.1.20:24800" style={{ height: 48, borderRadius: 14, border: "1px solid var(--line2)", padding: "0 16px", font: "inherit", background: "var(--card)", color: "var(--ink)" }} />
          <span className="sub" style={{ fontWeight: 400, fontSize: 12 }}>Automatic discovery is not built yet. Run Add a device on the other one to see its address and code.</span>
        </label>
        <div className="col" style={{ gap: 14, background: "var(--well)", borderRadius: 22, padding: 26, alignItems: "center" }}>
          <b style={{ fontSize: 15 }}>Type the code shown on the other device</b>
          <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
            {digits.map((d, i) => (
              <span key={i} style={{ display: "contents" }}>
                {i === 3 && <span style={{ width: 14, height: 3, borderRadius: 2, background: "#CBD5E1" }} />}
                <input className="code" ref={(el) => { refs.current[i] = el; }} value={d} maxLength={1} inputMode="numeric" aria-label={`Digit ${i + 1}`}
                  onChange={(e) => setD(i, e.target.value)} onKeyDown={(e) => e.key === "Backspace" && !d && i > 0 && refs.current[i - 1]?.focus()} />
              </span>
            ))}
          </div>
          <button className="btn dark" style={{ height: 48, padding: "0 32px" }} disabled={busy || !addr.trim() || digits.some((d) => !d)} onClick={doPair}>{busy ? "Pairing..." : "Pair device"}</button>
          {msg && <span role="status" style={{ fontSize: 13, fontWeight: 600, color: msg.ok ? "#15803D" : "var(--danger)" }}>{msg.text}</span>}
          {!inTauri && <span className="sub" style={{ fontSize: 12 }}>Browser preview: pairing is mocked.</span>}
        </div>
      </section>
      <aside className="col" style={{ width: 340, flexShrink: 0, gap: 18 }}>
        <section className="card col" style={{ background: "var(--ind)", color: "#fff", padding: 26, gap: 10 }}>
          <span style={{ fontSize: 13, color: "#E0E7FF", fontWeight: 600 }}>Pairing from the other device?</span>
          <span style={{ fontSize: 44, fontWeight: 800, letterSpacing: 4, lineHeight: 1.1 }}>{myCode.slice(0, 3)} {myCode.slice(3)}</span>
          <span style={{ fontSize: 13, color: "#E0E7FF" }}>One attempt per code · refreshes in {Math.floor(left / 60)}:{String(left % 60).padStart(2, "0")}</span>
        </section>
        <section className="card col" style={{ flexGrow: 1, padding: 24, gap: 6 }}>
          <h2 style={{ fontSize: 15, fontWeight: 800, marginBottom: 6 }}>Paired devices</h2>
          {peers.length === 0 && <span className="sub" style={{ fontSize: 13 }}>No paired devices yet.</span>}
          {peers.map((p) => (
            <div key={p.fp} style={{ display: "flex", alignItems: "center", justifyContent: "space-between", minHeight: 60, borderBottom: "1px solid var(--line)" }}>
              <div className="col"><b>{p.label}</b><span className="sub" style={{ fontSize: 12 }} title={p.fp}>{p.fp.slice(0, 12)}...</span></div>
              <button className="btn danger" style={{ height: 36, padding: "0 14px", fontSize: 12 }} onClick={() => confirm(`Remove ${p.label}? Restart the host to apply.`) && api.removePeer(p.fp).then(refreshPeers)}>Remove</button>
            </div>
          ))}
          <div style={{ flexGrow: 1 }} />
          <div style={{ display: "flex", gap: 10, alignItems: "center", background: "#F0FDF4", borderRadius: 16, padding: "12px 14px", fontSize: 13, color: "#14532D" }}><Icon d={ICONS.lock} size={18} stroke="#15803D" /><span>Encrypted. Never leaves your network.</span></div>
        </section>
      </aside>
    </main>
  );
}
