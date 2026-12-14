import { create } from "zustand";
import { api, inTauri, NearbyDev, Peer } from "../api";

export type Side = "Left" | "Right" | "Top" | "Bottom";
export type Device = { id: string; name: string; os: string; kind: "pc" | "laptop" | "tablet"; role: "Host" | "Client" | "Extra screen"; detail: string; online: boolean; side: Side; screens: number };
export type Clip = { id: string; kind: "image" | "text" | "file" | "link"; text: string; from: string; ago: string; pinned?: boolean };
export type Theme = "Light" | "Dark" | "System";

type State = {
  sharing: boolean; activeId: string; clips: Clip[]; clipQuery: string;
  theme: Theme; lang: "English" | "বাংলা"; switchDelay: number;
  settings: Record<string, boolean>;
  mode: "Extend" | "Mirror"; picture: "Sharp text" | "Auto" | "Smooth";
  // live data (Tauri) or the design's demo data (browser)
  me: string; peers: Peer[]; nearby: NearbyDev[]; demo: Device[]; sides: Record<string, Side>; removed: string[];
  toggleSharing(): void; setActive(id: string): void; setSide(id: string, s: Side): void;
  removeDevice(id: string): void; setSetting(k: string, v: boolean): void;
  set<K extends keyof State>(k: K, v: State[K]): void;
  clearClips(): void; addClip(text: string, from: string): void; togglePin(id: string): void;
  refresh(): Promise<void>; rename(name: string): Promise<string>;
};

const DEMO: Device[] = [
  { id: "pc", name: "ATIQ-PC", os: "Windows 11", kind: "pc", role: "Host", detail: "Windows 11 · 2 screens", online: true, side: "Left", screens: 2 },
  { id: "mac", name: "MacBook Air", os: "macOS 15", kind: "laptop", role: "Client", detail: "macOS 15 · 8 ms", online: true, side: "Right", screens: 1 },
  { id: "tab", name: "Galaxy Tab S9", os: "Android", kind: "tablet", role: "Extra screen", detail: "1920×1200 · 60 fps", online: true, side: "Bottom", screens: 1 },
];

const osName = (os: string) => ({ windows: "Windows", macos: "macOS", linux: "Linux", android: "Android", ios: "iOS" } as Record<string, string>)[os] ?? os;
const kindOf = (os: string): Device["kind"] => (os === "android" || os === "ios" ? "tablet" : os === "macos" ? "laptop" : "pc");

export const useStore = create<State>((set, get) => ({
  sharing: true, activeId: inTauri ? "me" : "mac", clipQuery: "", theme: "Light", lang: "English", switchDelay: 150,
  mode: "Extend", picture: "Auto",
  settings: { startup: true, reconnect: true, stuckKeys: true, skipPw: true, dragFiles: true, shareClip: true, ctrlHeld: false, game: true, shake: true },
  me: "ATIQ-PC", peers: [], nearby: [], demo: DEMO, sides: {}, removed: [],
  clips: inTauri ? [] : [
    { id: "1", kind: "image", text: "screenshot.png", from: "ATIQ-PC", ago: "2 min", pinned: true },
    { id: "2", kind: "text", text: "Truck no. DHAKA METRO-TA 11-2045", from: "MacBook Air", ago: "6 min" },
    { id: "3", kind: "file", text: "shifting-report-nov.xlsx", from: "ATIQ-PC", ago: "1 hr" },
    { id: "4", kind: "link", text: "https://truck-lagbe.com/shifting", from: "Galaxy Tab", ago: "2 hr" },
  ],
  toggleSharing: () => set((s) => ({ sharing: !s.sharing })),
  setActive: (activeId) => set({ activeId }),
  setSide: (id, side) => set((s) => ({ sides: { ...s.sides, [id]: side } })),
  removeDevice: (id) => { if (inTauri) api.removePeer(id).then(() => get().refresh()); else set((s) => ({ removed: [...s.removed, id] })); },
  setSetting: (k, v) => set((s) => ({ settings: { ...s.settings, [k]: v } })),
  set: (k, v) => set({ [k]: v } as never),
  addClip: (text, from) => set((s) => ({ clips: [{ id: String(Date.now()), kind: (/^https?:\/\//.test(text) ? "link" : "text") as Clip["kind"], text: text.length > 300 ? text.slice(0, 300) + "…" : text, from, ago: "just now" }, ...s.clips].slice(0, 50) })),
  clearClips: () => set((s) => ({ clips: s.clips.filter((c) => c.pinned) })),
  togglePin: (id) => set((s) => ({ clips: s.clips.map((c) => (c.id === id ? { ...c, pinned: !c.pinned } : c)) })),
  refresh: async () => {
    const [me, peers, nearby] = await Promise.all([api.getDeviceName(), api.listPeers().catch(() => []), api.nearby().catch(() => [])]);
    set({ me, peers, nearby });
  },
  rename: async (name) => { const me = await api.setDeviceName(name); set({ me }); return me; },
}));

/** The devices the UI shows: real ones inside the app, the design's demo set in a browser. */
type Parts = Pick<State, "me" | "peers" | "nearby" | "demo" | "sides" | "removed">;
export function buildDevices(s: Parts): Device[] {
  if (!inTauri) return s.demo.filter((d) => !s.removed.includes(d.id)).map((d) => ({ ...d, side: s.sides[d.id] ?? d.side }));
  const idsOnline = new Set(s.nearby.map((n) => n.id));
  const me: Device = { id: "me", name: s.me, os: "This device", kind: "pc", role: "Host", detail: "This device", online: true, side: "Left", screens: 1 };
  const peers: Device[] = s.peers.map((p, i) => {
    const near = s.nearby.find((n) => n.paired && p.fp.startsWith(n.id));
    return { id: p.fp, name: p.label, os: near ? osName(near.os) : "", kind: near ? kindOf(near.os) : "pc", role: "Client",
      detail: near ? `${osName(near.os)} · on your network` : "Offline", online: !!near && idsOnline.has(near.id), side: s.sides[p.fp] ?? (i % 2 ? "Bottom" : "Right"), screens: 1 };
  });
  return [me, ...peers];
}
