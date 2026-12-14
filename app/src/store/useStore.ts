import { create } from "zustand";

export type Side = "Left" | "Right" | "Top" | "Bottom";
export type Device = { id: string; name: string; os: string; kind: "pc" | "laptop" | "tablet"; role: "Host" | "Client" | "Extra screen"; detail: string; paired: boolean; connected: boolean; side: Side };
export type Clip = { id: string; kind: "image" | "text" | "file" | "link"; text: string; from: string; ago: string; pinned?: boolean };
export type Theme = "Light" | "Dark" | "System";

type State = {
  sharing: boolean; activeId: string; devices: Device[]; clips: Clip[]; clipQuery: string;
  theme: Theme; lang: "English" | "বাংলা"; switchDelay: number;
  settings: Record<string, boolean>;
  mode: "Extend" | "Mirror"; picture: "Sharp text" | "Auto" | "Smooth";
  toggleSharing(): void; setActive(id: string): void; setSide(id: string, s: Side): void;
  removeDevice(id: string): void; setSetting(k: string, v: boolean): void;
  set<K extends keyof State>(k: K, v: State[K]): void;
  clearClips(): void; togglePin(id: string): void;
};

// MOCK DATA — mirrors the design mockups; replaced by Tauri commands later.
export const useStore = create<State>((set) => ({
  sharing: true, activeId: "mac", clipQuery: "", theme: "Light", lang: "English", switchDelay: 150,
  mode: "Extend", picture: "Auto",
  settings: { startup: true, reconnect: true, stuckKeys: true, skipPw: true, dragFiles: true, shareClip: true, ctrlHeld: false, game: true, shake: true },
  devices: [
    { id: "pc", name: "ATIQ-PC", os: "Windows 11", kind: "pc", role: "Host", detail: "Windows 11 · 2 screens", paired: true, connected: true, side: "Left" },
    { id: "mac", name: "MacBook Air", os: "macOS 15", kind: "laptop", role: "Client", detail: "macOS 15 · 8 ms", paired: true, connected: true, side: "Right" },
    { id: "tab", name: "Galaxy Tab S9", os: "Android", kind: "tablet", role: "Extra screen", detail: "1920×1200 · 60 fps", paired: true, connected: true, side: "Bottom" },
  ],
  clips: [
    { id: "1", kind: "image", text: "screenshot.png", from: "ATIQ-PC", ago: "2 min", pinned: true },
    { id: "2", kind: "text", text: "Truck no. DHAKA METRO-TA 11-2045", from: "MacBook Air", ago: "6 min" },
    { id: "3", kind: "file", text: "shifting-report-nov.xlsx", from: "ATIQ-PC", ago: "1 hr" },
    { id: "4", kind: "link", text: "https://truck-lagbe.com/shifting", from: "Galaxy Tab", ago: "2 hr" },
  ],
  toggleSharing: () => set((s) => ({ sharing: !s.sharing })),
  setActive: (activeId) => set({ activeId }),
  setSide: (id, side) => set((s) => ({ devices: s.devices.map((d) => (d.id === id ? { ...d, side } : d)) })),
  removeDevice: (id) => set((s) => ({ devices: s.devices.filter((d) => d.id !== id) })),
  setSetting: (k, v) => set((s) => ({ settings: { ...s.settings, [k]: v } })),
  set: (k, v) => set({ [k]: v } as never),
  clearClips: () => set((s) => ({ clips: s.clips.filter((c) => c.pinned) })),
  togglePin: (id) => set((s) => ({ clips: s.clips.map((c) => (c.id === id ? { ...c, pinned: !c.pinned } : c)) })),
}));
