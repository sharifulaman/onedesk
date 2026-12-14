import { useEffect, useState } from "react";
import { useStore } from "./store/useStore";
import { share } from "./api";
import { Remote } from "./pages/Remote";
import { Home } from "./pages/Home"; import { Layout } from "./pages/Layout"; import { Displays } from "./pages/Displays";
import { Devices } from "./pages/Devices"; import { Settings } from "./pages/Settings"; import { Tray } from "./pages/Tray";

const TABS = ["Home", "Layout", "Displays", "Devices", "Remote", "Settings"] as const;
export type Tab = (typeof TABS)[number] | "Tray";

const initials = (n: string) => n.split(/[\s\-_]+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join("").toUpperCase() || "OD";

export function App() {
  const [tab, setTab] = useState<Tab>(() => { const h = location.hash.slice(1) as Tab; return h === "Tray" || (TABS as readonly string[]).includes(h) ? h : "Home"; });
  const { sharing, toggleSharing, theme, me } = useStore();
  useEffect(() => { // clipboard events from an active sharing session
    let off = () => {}, dead = false;
    share.onState((e) => { if (e.state === "clip-in") useStore.getState().addClip(e.detail, "Other PC"); else if (e.state === "clip-out") useStore.getState().addClip(e.detail, useStore.getState().me); }).then((f) => (dead ? f() : (off = f)));
    return () => { dead = true; off(); };
  }, []);
  useEffect(() => { if (location.hash.slice(1) !== tab) location.hash = tab; }, [tab]);
  useEffect(() => { const f = () => { const h = location.hash.slice(1) as Tab; if (h) setTab(h); }; addEventListener("hashchange", f); return () => removeEventListener("hashchange", f); }, []);
  useEffect(() => {
    const dark = theme === "Dark" || (theme === "System" && matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.dataset.theme = dark ? "dark" : "light";
  }, [theme]);

  if (tab === "Tray") return <Tray go={setTab} />;
  return (
    <div className="app">
      <header className="top">
        <a className="brand" href="#Home" onClick={(e) => { e.preventDefault(); setTab("Home"); }}>
          <img src="/logo.svg" alt="" width={36} height={36} style={{ borderRadius: 11 }} />OneDesk
        </a>
        <nav className="pill" aria-label="Main">
          {TABS.map((t) => <a key={t} href={"#" + t} aria-current={t === tab ? "page" : undefined} className={t === tab ? "on" : ""} onClick={(e) => { e.preventDefault(); setTab(t); }}>{t}</a>)}
        </nav>
        <div className="right">
          <button className="share" aria-pressed={sharing} onClick={toggleSharing}>Sharing<span className={"sw" + (sharing ? " on" : "")}><i /></span></button>
          <a className="avatar" href="#Tray" title={`${me} · open tray menu`} aria-label={`This device: ${me}. Open tray menu`} onClick={(e) => { e.preventDefault(); setTab("Tray"); }}>{initials(me)}</a>
        </div>
      </header>
      {tab === "Home" && <Home go={setTab} />}
      {tab === "Layout" && <Layout />}
      {tab === "Displays" && <Displays go={setTab} />}
      {tab === "Devices" && <Devices />}
      {tab === "Remote" && <Remote />}
      {tab === "Settings" && <Settings />}
    </div>
  );
}
