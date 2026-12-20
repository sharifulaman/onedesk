import { useEffect, useState } from "react";
import { connectBackend, isRunning, useStore } from "./store/useStore";
import { Remote } from "./pages/Remote";
import { Home } from "./pages/Home"; import { Layout } from "./pages/Layout"; import { Displays } from "./pages/Displays";
import { Devices } from "./pages/Devices"; import { Settings } from "./pages/Settings"; import { Files } from "./pages/Files"; import { Clipboard } from "./pages/Clipboard";

const TABS = ["Home", "Layout", "Displays", "Files", "Clipboard", "Devices", "Remote", "Settings"] as const;
export type Tab = (typeof TABS)[number];
const fromHash = (): Tab | null => { const h = location.hash.slice(1); return (TABS as readonly string[]).includes(h) ? (h as Tab) : null; };

const initials = (n: string) => n.split(/[\s\-_]+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join("").toUpperCase() || "OD";

export function App() {
  const [tab, setTab] = useState<Tab>(() => fromHash() ?? "Home");
  const { share, theme, me, toggleSharing, refresh } = useStore();
  const on = isRunning(share);
  useEffect(() => {
    refresh();
    let off = () => {}, dead = false;
    connectBackend().then((f) => (dead ? f() : (off = f)));
    return () => { dead = true; off(); };
  }, [refresh]);
  useEffect(() => { if (location.hash.slice(1) !== tab) location.hash = tab; }, [tab]);
  useEffect(() => { const f = () => { const h = fromHash(); if (h) setTab(h); }; addEventListener("hashchange", f); return () => removeEventListener("hashchange", f); }, []);
  useEffect(() => {
    const dark = theme === "Dark" || (theme === "System" && matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.dataset.theme = dark ? "dark" : "light";
  }, [theme]);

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
          <button className="share" aria-pressed={on} onClick={toggleSharing}>Sharing<span className={"sw" + (on ? " on" : "")}><i /></span></button>
          <a className="avatar" href="#Settings" title={`${me} · settings`} aria-label={`This device: ${me}. Open settings`} onClick={(e) => { e.preventDefault(); setTab("Settings"); }}>{initials(me)}</a>
        </div>
      </header>
      {tab === "Home" && <Home go={setTab} />}
      {tab === "Layout" && <Layout />}
      {tab === "Displays" && <Displays go={setTab} />}
      {tab === "Files" && <Files go={setTab} />}
      {tab === "Clipboard" && <Clipboard />}
      {tab === "Devices" && <Devices />}
      {tab === "Remote" && <Remote />}
      {tab === "Settings" && <Settings />}
    </div>
  );
}
