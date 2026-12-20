import { useEffect, useRef, useState } from "react";
import { api, system, inTauri, NearbyDev, Peer } from "../api";
import { useStore } from "../store/useStore";
import { Icon, ICONS } from "../components/ui";

const kindLabel: Record<string, string> = { pair: "Showing a code", app: "On this network", host: "Sharing", recv: "Ready to receive" };
const osLabel = (o: string) => ({ windows: "Windows", macos: "macOS", linux: "Linux", android: "Android", ios: "iOS" } as Record<string, string>)[o] ?? o;

export function Devices() {
  const { me, rename, nearby, peers, refresh } = useStore();
  const [pick, setPick] = useState<string>("");
  const [addr, setAddr] = useState("");
  const [manual, setManual] = useState(false);
  const [digits, setDigits] = useState<string[]>(Array(6).fill(""));
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [myCode, setMyCode] = useState("");
  const [left, setLeft] = useState(120);
  const [editing, setEditing] = useState(false);
  const [nameDraft, setNameDraft] = useState("");
  const refs = useRef<(HTMLInputElement | null)[]>([]);

  const newCode = () => api.startPairing().then((c) => { setMyCode(c); setLeft(120); }).catch((e) => setMsg({ ok: false, text: String(e) }));
  useEffect(() => {
    refresh(); newCode();
    const poll = setInterval(refresh, 3000);
    let off = () => {};
    api.onPairResult((r) => { setMsg(r.ok ? { ok: true, text: `Paired with ${r.name ?? "device"}.` } : { ok: false, text: r.error ?? "Pairing failed" }); refresh(); newCode(); }).then((f) => (off = f));
    const t = setInterval(() => setLeft((l) => (l > 0 ? l - 1 : 0)), 1000);
    return () => { off(); clearInterval(t); clearInterval(poll); };
  }, []); // eslint-disable-line
  useEffect(() => { if (left === 0) newCode(); }, [left]); // eslint-disable-line

  const list: NearbyDev[] = nearby;
  useEffect(() => { if (!pick && !manual) { const f = nearby.find((n) => n.kind === "pair" && !n.paired); if (f) setPick(f.id); } }, [nearby]); // eslint-disable-line
  const sel = list.find((n) => n.id === pick);
  const target = manual ? addr.trim() : sel && !sel.paired && sel.kind === "pair" ? sel.addr : "";

  function setD(i: number, v: string) {
    if (!/^\d?$/.test(v)) return;
    const n = [...digits]; n[i] = v; setDigits(n);
    if (v && i < 5) refs.current[i + 1]?.focus();
  }
  function onPaste(e: React.ClipboardEvent) {
    const t = e.clipboardData.getData("text").replace(/\D/g, "").slice(0, 6); if (!t) return;
    e.preventDefault(); setDigits(Array.from({ length: 6 }, (_, i) => t[i] ?? "")); refs.current[Math.min(t.length, 5)]?.focus();
  }
  async function doPair() {
    setBusy(true); setMsg(null);
    try { const name = await api.pairWith(target || undefined, digits.join("")); setMsg({ ok: true, text: `Paired with ${name}.` }); setDigits(Array(6).fill("")); refresh(); }
    catch (e) { setMsg({ ok: false, text: String(e) }); } finally { setBusy(false); }
  }
  async function saveName() { if (nameDraft.trim()) await rename(nameDraft); setEditing(false); }
  const online = (p: Peer) => !inTauri || nearby.some((n) => n.paired && p.fp.startsWith(n.id));

  return (
    <main className="split">
      <section className="card col dev-main">
        <div className="col" style={{ gap: 6 }}>
          <h1 className="h1">Add a device</h1>
          <span className="sub">Pair once. After that, your devices connect on their own.</span>
          <div className="me-row">
            <span className="sub" style={{ fontSize: 13 }}>This device is called</span>
            {editing ? (
              <form onSubmit={(e) => { e.preventDefault(); saveName(); }} style={{ display: "flex", gap: 6 }}>
                <input autoFocus value={nameDraft} maxLength={40} onChange={(e) => setNameDraft(e.target.value)} aria-label="Device name" className="name-in" />
                <button className="btn dark" style={{ height: 36, padding: "0 14px" }} type="submit">Save</button>
                <button className="btn soft" style={{ height: 36, padding: "0 14px" }} type="button" onClick={() => setEditing(false)}>Cancel</button>
              </form>
            ) : (
              <button className="chip name-chip" onClick={() => { setNameDraft(me); setEditing(true); }} aria-label={`Rename this device (${me})`}>{me} <span aria-hidden>✎</span></button>
            )}
          </div>
        </div>

        <div className="col" style={{ gap: 12 }}>
          <span style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13, fontWeight: 700 }}>Nearby<i className="dot" /><span className="sub" style={{ fontWeight: 500 }}>{list.length ? `${list.length} on this network` : "searching"}</span></span>
          <div className="nearby">
            {list.map((n) => {
              const on = pick === n.id && !manual;
              return (
                <button key={n.id || n.addr} className={"nb" + (on ? " on" : "")} aria-pressed={on} onClick={() => { setPick(n.id); setManual(false); setMsg(null); }}>
                  <span className="ico" style={{ background: on ? "var(--ind)" : "var(--soft)", color: on ? "#fff" : "var(--sub)", flexShrink: 0 }}><Icon d={n.os === "android" || n.os === "ios" ? ICONS.tablet : n.os === "macos" ? ICONS.laptop : ICONS.pc} /></span>
                  <span className="col" style={{ minWidth: 0 }}><b style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{n.name}</b>
                    <span className="sub" style={{ fontSize: 12 }}>{osLabel(n.os)}{n.paired ? " · Paired" : ""} · {kindLabel[n.kind] ?? n.kind}</span></span>
                </button>
              );
            })}
            {!list.length && <span className="sub nb-empty">{inTauri ? "No other OneDesk devices found yet. Open OneDesk on the other device (same Wi‑Fi)." : "No devices found."}</span>}
          </div>
          <button className="link" onClick={() => setManual(!manual)} aria-expanded={manual}>{manual ? "Hide manual address" : "Device not listed? Enter its address"}</button>
          {manual && <input value={addr} onChange={(e) => setAddr(e.target.value)} placeholder="192.168.1.20:24800" aria-label="Device address" className="name-in" style={{ height: 48, width: "100%" }} />}
        </div>

        <div className="col code-box">
          <b style={{ fontSize: 15, textAlign: "center" }}>{sel && !manual ? `Type the code shown on ${sel.name}` : "Type the code shown on the other device"}</b>
          <div className="digits" onPaste={onPaste}>
            {digits.map((d, i) => (
              <span key={i} style={{ display: "contents" }}>
                {i === 3 && <span className="dash" />}
                <input className="code" ref={(el) => { refs.current[i] = el; }} value={d} maxLength={1} inputMode="numeric" autoComplete="one-time-code" aria-label={`Digit ${i + 1}`}
                  onChange={(e) => setD(i, e.target.value)} onKeyDown={(e) => e.key === "Backspace" && !d && i > 0 && refs.current[i - 1]?.focus()} />
              </span>
            ))}
          </div>
          <button className="btn dark" style={{ height: 48, padding: "0 32px" }} disabled={busy || digits.some((x) => !x)} onClick={doPair}>{busy ? "Pairing..." : "Pair device"}</button>
          {msg && <span role="status" style={{ fontSize: 13, fontWeight: 600, textAlign: "center", color: msg.ok ? "#15803D" : "var(--danger)" }}>{msg.text}</span>}
          {!inTauri && <span className="sub" style={{ fontSize: 12 }}>Browser preview: pairing is not available here.</span>}
          {!msg && inTauri && !target && <span className="sub" style={{ fontSize: 12, textAlign: "center" }}>No device selected: OneDesk will look for the device showing this code.</span>}
        </div>
      </section>

      <aside className="col aside" style={{ width: 340, gap: 18 }}>
        <section className="card col" style={{ background: "var(--ind)", color: "#fff", padding: 26, gap: 10 }}>
          <span style={{ fontSize: 13, color: "#E0E7FF", fontWeight: 600 }}>Pairing from the other device?</span>
          <span style={{ fontSize: 44, fontWeight: 800, letterSpacing: 4, lineHeight: 1.1 }} aria-label={`Your pairing code ${myCode.split("").join(" ")}`}>{myCode.slice(0, 3)} {myCode.slice(3)}</span>
          <span style={{ fontSize: 13, color: "#E0E7FF" }}>Code for {me} · refreshes in {Math.floor(left / 60)}:{String(left % 60).padStart(2, "0")}</span>
        </section>
        <section className="card col" style={{ flexGrow: 1, padding: 24, gap: 6 }}>
          <h2 style={{ fontSize: 15, fontWeight: 800, marginBottom: 6 }}>Paired devices</h2>
          {peers.length === 0 && <span className="sub" style={{ fontSize: 13 }}>No paired devices yet.</span>}
          {peers.map((p) => (
            <div key={p.fp} className="peer">
              <div className="col" style={{ minWidth: 0 }}><b style={{ overflow: "hidden", textOverflow: "ellipsis" }}>{p.label}</b><span style={{ fontSize: 12, color: online(p) ? "#15803D" : "var(--mute)" }}>{online(p) ? "Connected" : "Offline"}</span></div>
              {!online(p) && p.can_wake && <button className="btn soft" style={{ height: 36, padding: "0 14px", fontSize: 12, marginLeft: "auto", marginRight: 6 }} title="Needs Wake-on-LAN switched on in that PC" onClick={() => system.wake(p.fp).then(() => setMsg({ ok: true, text: `Wake signal sent to ${p.label}.` }), (e) => setMsg({ ok: false, text: String(e) }))}>Wake</button>}
              <button className="btn danger" style={{ height: 36, padding: "0 14px", fontSize: 12 }} onClick={() => confirm(`Remove ${p.label}? Restart the host to apply.`) && api.removePeer(p.fp).then(refresh)}>Remove</button>
            </div>
          ))}
          <div style={{ flexGrow: 1 }} />
          <div className="secure"><Icon d={ICONS.lock} size={18} stroke="#15803D" /><span>Encrypted. Never leaves your network.</span></div>
        </section>
      </aside>
    </main>
  );
}
