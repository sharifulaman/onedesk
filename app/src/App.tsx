import { useEffect, useState } from "react";
import { useStore } from "./store/useStore";
import { Icon, ICONS } from "./components/ui";
import { Home } from "./pages/Home"; import { Layout } from "./pages/Layout"; import { Displays } from "./pages/Displays";
import { Devices } from "./pages/Devices"; import { Settings } from "./pages/Settings"; import { Tray } from "./pages/Tray";

const TABS = ["Home", "Layout", "Displays", "Devices", "Settings", "Tray"] as const;
export type Tab = (typeof TABS)[number];

export function App() {
  const [tab, setTab] = useState<Tab>((location.hash.slice(1) as Tab) || "Home");
  const { sharing, toggleSharing, theme } = useStore();
  useEffect(() => { location.hash = tab; }, [tab]);
  useEffect(() => {
    const dark = theme === "Dark" || (theme === "System" && matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.dataset.theme = dark ? "dark" : "light";
  }, [theme]);
  const go = (t: Tab) => setTab(t);
  return (
    <div className="app">
      <header className="top">
        <div className="brand"><span className="logo"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="2.2" strokeLinecap="round"><rect x="2" y="5" width="8" height="7" rx="1.5" /><rect x="14" y="5" width="8" height="7" rx="1.5" /><path d="M7 18h10" /></svg></span>OneDesk</div>
        <nav className="pill" aria-label="Main">{TABS.map((t) => <a key={t} href={"#" + t} className={t === tab ? "on" : ""} onClick={(e) => { e.preventDefault(); go(t); }}>{t}</a>)}</nav>
        <div className="right">
          <button className="share" aria-pressed={sharing} onClick={toggleSharing}>Sharing<span className={"sw" + (sharing ? " on" : "")}><i /></span></button>
          <span className="avatar" aria-label="This device: ATIQ-PC">AP</span>
        </div>
      </header>
      {tab === "Home" && <Home go={go} />}
      {tab === "Layout" && <Layout />}
      {tab === "Displays" && <Displays />}
      {tab === "Devices" && <Devices />}
      {tab === "Settings" && <Settings />}
      {tab === "Tray" && <Tray go={go} />}
      <span hidden><Icon d={ICONS.plus} /></span>
    </div>
  );
}
