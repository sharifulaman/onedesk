import { create } from "zustand";
import { persist } from "zustand/middleware";
import { api, files, inTauri, NearbyDev, Peer, receive, share, ShareState, system } from "../api";

export type Side = "Left" | "Right" | "Top" | "Bottom";
export type Role = "host" | "client";
export type Device = { id: string; name: string; os: string; kind: "pc" | "laptop" | "tablet"; role: "Host" | "Client"; detail: string; online: boolean; side: Side; screens: number };
export type Clip = { id: string; kind: "image" | "text" | "link"; text: string; from: string; at: number; pinned?: boolean };
export type Transfer = { name: string; dir: "send" | "receive"; pct: number; state: "moving" | "done" | "failed"; note: string };
export type Theme = "Light" | "Dark" | "System";
export type Settings = { startup: boolean; tray: boolean; receiveFiles: boolean; phoneControl: boolean; shareClip: boolean; keepHistory: boolean; ctrlHeld: boolean; pauseFullscreen: boolean };

/** Edge a paired PC gets until the user moves it. The host accepts one PC per edge. */
export const DEFAULT_SIDES: Side[] = ["Right", "Left", "Bottom", "Top"];
const IDLE: ShareState = { role: "", state: "", detail: "" };
export const isRunning = (s: ShareState) => ["listening", "searching", "connected", "disconnected"].includes(s.state);

type State = {
  clips: Clip[]; clipQuery: string; theme: Theme; switchDelay: number; settings: Settings;
  role: Role; sides: Record<string, Side>;
  me: string; peers: Peer[]; nearby: NearbyDev[]; demo: Device[]; removed: string[];
  share: ShareState; shareError: string; shareNote: string; transfers: Transfer[];
  toggleSharing(): Promise<void>; startSharing(): Promise<void>; applyShare(s: ShareState): void;
  setSide(id: string, s: Side): void; removeDevice(id: string): void;
  setSetting(k: keyof Settings, v: boolean): void;
  set<K extends keyof State>(k: K, v: State[K]): void;
  clearClips(): void; addClip(text: string, from: string): void; togglePin(id: string): void;
  transfer(dir: "send" | "receive", state: string, detail: string): void;
  refresh(): Promise<void>; rename(name: string): Promise<string>;
};

const DEMO: Device[] = [
  { id: "pc", name: "ATIQ-PC", os: "Windows 11", kind: "pc", role: "Host", detail: "Windows 11", online: true, side: "Left", screens: 2 },
  { id: "mac", name: "MacBook Air", os: "macOS 15", kind: "laptop", role: "Client", detail: "macOS 15", online: true, side: "Right", screens: 1 },
  { id: "tab", name: "Galaxy Tab S9", os: "Android", kind: "tablet", role: "Client", detail: "Android", online: true, side: "Bottom", screens: 1 },
];

const osName = (os: string) => ({ windows: "Windows", macos: "macOS", linux: "Linux", android: "Android", ios: "iOS" } as Record<string, string>)[os] ?? os;
const kindOf = (os: string): Device["kind"] => (os === "android" || os === "ios" ? "tablet" : os === "macos" ? "laptop" : "pc");
const sideOf = (sides: Record<string, Side>, fp: string, i: number): Side => sides[fp] ?? DEFAULT_SIDES[i % 4];

/** Apply a setting to the OS / backend. Failures are shown where sharing errors are. */
function apply(k: keyof Settings, v: boolean): Promise<void> {
  if (k === "startup") return system.autostart(v);
  if (k === "tray") return system.closeToTray(v);
  if (k === "receiveFiles") return files.receiving(v);
  if (k === "phoneControl") return receive.set(v);
  return Promise.resolve();
}

export const useStore = create<State>()(persist((set, get) => ({
  clips: [], clipQuery: "", theme: "Light", switchDelay: 150,
  settings: { startup: false, tray: true, receiveFiles: true, phoneControl: false, shareClip: true, keepHistory: false, ctrlHeld: false, pauseFullscreen: true },
  role: "host", sides: {},
  me: inTauri ? "" : "ATIQ-PC", peers: [], nearby: [], demo: DEMO, removed: [],
  share: IDLE, shareError: "", shareNote: "", transfers: [],

  startSharing: async () => {
    const { role, peers, sides, settings, switchDelay } = get();
    set({ shareError: "", shareNote: "" });
    const layout = peers.map((p, i) => [p.fp, sideOf(sides, p.fp, i).toLowerCase()] as [string, string]);
    try {
      await share.start(role, { layout, clipboard: settings.shareClip, delayMs: switchDelay, ctrlToCross: settings.ctrlHeld, pauseFullscreen: settings.pauseFullscreen });
    } catch (e) { set({ shareError: String(e) }); }
  },
  toggleSharing: async () => {
    if (isRunning(get().share)) { await share.stop(); set({ share: IDLE, shareError: "", shareNote: "" }); }
    else { if (!get().peers.length) await get().refresh(); await get().startSharing(); }
  },
  applyShare: (s) => {
    if (s.state === "clip-in") get().addClip(s.detail, "Other PC");
    else if (s.state === "clip-out") get().addClip(s.detail, get().me);
    else if (s.state === "locked" || s.state === "paused") set({ shareNote: s.state === "locked" ? "Cursor locked (Ctrl+Alt+L)" : "Paused (Ctrl+Alt+P)" });
    else if (s.state === "unlocked" || s.state === "resumed") set({ shareNote: "" });
    else set({ share: s, shareError: s.state === "error" ? s.detail : "" });
  },

  setSide: (id, side) => set((s) => {
    // One PC per edge: whoever was there swaps to the edge this one leaves.
    const sides: Record<string, Side> = {};
    s.peers.forEach((p, i) => (sides[p.fp] = sideOf(s.sides, p.fp, i)));
    const other = Object.keys(sides).find((k) => k !== id && sides[k] === side);
    if (other) sides[other] = sides[id] ?? DEFAULT_SIDES.find((d) => !Object.values(sides).includes(d)) ?? "Left";
    sides[id] = side;
    return { sides: { ...s.sides, ...sides } };
  }),
  removeDevice: (id) => { if (inTauri) api.removePeer(id).then(() => get().refresh()); else set((s) => ({ removed: [...s.removed, id] })); },
  setSetting: (k, v) => {
    set((s) => ({ settings: { ...s.settings, [k]: v }, shareError: "" }));
    apply(k, v).catch((e) => set((s) => ({ settings: { ...s.settings, [k]: !v }, shareError: String(e) })));
  },
  set: (k, v) => set({ [k]: v } as never),
  addClip: (text, from) => set((s) => {
    const short = text.length > 2000 ? text.slice(0, 2000) + "…" : text;
    const kind: Clip["kind"] = /^https?:\/\//.test(text) ? "link" : /^Picture \d+×\d+$/.test(text) ? "image" : "text";
    const rest = s.clips.filter((c) => c.text !== short);
    const clip = { id: `${Date.now()}-${s.clips.length}`, kind, text: short, from, at: Date.now(), pinned: s.clips.find((c) => c.text === short)?.pinned };
    return { clips: [clip, ...rest.filter((c, i) => c.pinned || i < 49)] };
  }),
  clearClips: () => set((s) => ({ clips: s.clips.filter((c) => c.pinned) })),
  togglePin: (id) => set((s) => ({ clips: s.clips.map((c) => (c.id === id ? { ...c, pinned: !c.pinned } : c)) })),
  transfer: (dir, state, detail) => set((s) => {
    if (state === "listening" || state === "stopped") return {};
    if (state === "error") return { shareError: detail };
    let name = detail, pct = 100, note = "";
    if (state === "sending" || state === "receiving") { const [p, ...n] = detail.split("\t"); pct = Number(p); name = n.join("\t"); }
    else if (state === "received") { note = detail; name = detail.split(/[\\/]/).pop() ?? detail; }
    else if (state === "failed") { note = detail; pct = 0; }
    const moving = state === "sending" || state === "receiving";
    const i = s.transfers.findIndex((t) => t.dir === dir && t.state === "moving" && (t.name === name || state === "failed" || state === "received"));
    const item: Transfer = { name: i >= 0 && state === "failed" ? s.transfers[i].name : name, dir, pct, state: moving ? "moving" : state === "failed" ? "failed" : "done", note };
    const list = [...s.transfers];
    if (i >= 0) list[i] = item; else list.unshift(item);
    return { transfers: list.slice(0, 30) };
  }),
  refresh: async () => {
    const [me, peers, nearby] = await Promise.all([api.getDeviceName(), api.listPeers().catch(() => []), api.nearby().catch(() => [])]);
    set({ me, peers, nearby });
  },
  rename: async (name) => { const me = await api.setDeviceName(name); set({ me }); return me; },
}), {
  name: "onedesk.state",
  // Clipboard contents are only written to disk when the user asks for it.
  partialize: (s) => ({ theme: s.theme, switchDelay: s.switchDelay, settings: s.settings, role: s.role, sides: s.sides, clips: s.settings.keepHistory ? s.clips : s.clips.filter((c) => c.pinned) }),
}));

/** Called once at startup: push saved settings to the backend and follow its events. */
export async function connectBackend(): Promise<() => void> {
  const s = () => useStore.getState();
  const offs = await Promise.all([
    share.onState((e) => s().applyShare(e)),
    files.onState((e) => s().transfer(e.role === "send" ? "send" : "receive", e.state, e.detail)),
    receive.onState((e) => { if (e.state === "error") useStore.setState((p) => ({ shareError: e.detail, settings: { ...p.settings, phoneControl: false } })); }),
  ]);
  const current = await share.status();
  if (current.state) s().applyShare(current);
  const { settings } = s();
  for (const k of ["tray", "receiveFiles", "phoneControl"] as const) apply(k, settings[k]).catch((e) => useStore.setState({ shareError: String(e) }));
  return () => offs.forEach((f) => f());
}

/** The devices the UI shows: real ones inside the app, the design's demo set in a browser. */
type Parts = Pick<State, "me" | "peers" | "nearby" | "demo" | "sides" | "removed">;
export function buildDevices(s: Parts): Device[] {
  if (!inTauri) return s.demo.filter((d) => !s.removed.includes(d.id)).map((d) => ({ ...d, side: s.sides[d.id] ?? d.side }));
  const me: Device = { id: "me", name: s.me, os: "This device", kind: "pc", role: "Host", detail: "This device", online: true, side: "Left", screens: 1 };
  const peers: Device[] = s.peers.map((p, i) => {
    const near = s.nearby.find((n) => n.paired && p.fp.startsWith(n.id));
    return { id: p.fp, name: p.label, os: near ? osName(near.os) : "", kind: near ? kindOf(near.os) : "pc", role: "Client",
      detail: near ? `${osName(near.os)} · on your network` : "Offline", online: !!near, side: sideOf(s.sides, p.fp, i), screens: 1 };
  });
  return [me, ...peers];
}
