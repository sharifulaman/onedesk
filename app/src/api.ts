// Bridge to the Rust core. Outside Tauri (plain `npm run dev` in a browser) every call is mocked.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
export type Peer = { fp: string; label: string };
export type NearbyDev = { name: string; kind: string; id: string; os: string; addr: string; paired: boolean };
export type PairResult = { ok: boolean; fp?: string; name?: string; error?: string };

const mockNearby: NearbyDev[] = [
  { name: "RAFI-LAPTOP", kind: "pair", id: "a1b2c3d4", os: "windows", addr: "192.168.1.30:24800", paired: false },
  { name: "ubuntu-desk", kind: "app", id: "e5f6a7b8", os: "linux", addr: "192.168.1.31:24800", paired: false },
];
let mockName = "ATIQ-PC";
const mock = { code: "527309", peers: [{ fp: "0bfeca0ed6abc2aa".padEnd(64, "0"), label: "MacBook Air" }, { fp: "d1a0ba7d05e0d79d".padEnd(64, "0"), label: "Galaxy Tab S9" }] as Peer[] };

export type RemoteStatus = { connected: boolean; rtt_ms: number };
const noop = () => Promise.resolve();
const ifTauri = <T,>(cmd: string, args: Record<string, unknown>, fallback: T): Promise<T> => (inTauri ? invoke<T>(cmd, args) : Promise.resolve(fallback));

export const remote = {
  connect: (addr?: string): Promise<void> => (inTauri ? invoke("remote_connect", { addr: addr || null }) : Promise.reject("Demo mode: open the OneDesk app on your phone.")),
  disconnect: (): Promise<void> => ifTauri("remote_disconnect", {}, undefined),
  status: (): Promise<RemoteStatus> => ifTauri("remote_status", {}, { connected: false, rtt_ms: 0 }),
  move: (dx: number, dy: number) => (inTauri ? invoke("remote_move", { dx, dy }).catch(noop) : noop()),
  button: (button: "left" | "right" | "middle", down: boolean) => (inTauri ? invoke("remote_button", { button, down }).catch(noop) : noop()),
  scroll: (dy: number) => (inTauri ? invoke("remote_scroll", { dy }).catch(noop) : noop()),
  key: (hid: number, down: boolean) => (inTauri ? invoke("remote_key", { hid, down }).catch(noop) : noop()),
};

export type ShareState = { role: string; state: string; detail: string };
export const share = {
  canShare: (): Promise<boolean> => (inTauri ? invoke<{ share: boolean }>("capabilities").then((c) => c.share) : Promise.resolve(true)),
  start: (role: "host" | "client", side: string, addr?: string, clipboard = true): Promise<void> =>
    inTauri ? invoke("start_sharing", { role, side, addr: addr || null, clipboard }) : Promise.reject("Demo mode: run inside the OneDesk desktop app."),
  stop: (): Promise<void> => ifTauri("stop_sharing", {}, undefined),
  status: (): Promise<ShareState> => ifTauri("sharing_status", {}, { role: "", state: "", detail: "" }),
  onState: async (cb: (s: ShareState) => void): Promise<() => void> => (inTauri ? listen<ShareState>("share-state", (e) => cb(e.payload)) : () => {}),
};

export const screen = {
  startHost: (): Promise<void> => (inTauri ? invoke("start_screen_host") : Promise.reject("Demo mode: run inside the OneDesk desktop app.")),
  stopHost: (): Promise<void> => ifTauri("stop_screen_host", {}, undefined),
  startView: (addr?: string): Promise<void> => (inTauri ? invoke("start_screen_view", { addr: addr || null }) : Promise.reject("Demo mode: run inside the OneDesk app.")),
  stopView: (): Promise<void> => ifTauri("stop_screen_view", {}, undefined),
  onHostState: async (cb: (s: ShareState) => void): Promise<() => void> => (inTauri ? listen<ShareState>("screen-host-state", (e) => cb(e.payload)) : () => {}),
  onViewState: async (cb: (s: ShareState) => void): Promise<() => void> => (inTauri ? listen<ShareState>("screen-view-state", (e) => cb(e.payload)) : () => {}),
  onFrame: async (cb: (b64: string) => void): Promise<() => void> => (inTauri ? listen<string>("screen-frame", (e) => cb(e.payload)) : () => {}),
};

export const api = {
  getDeviceName: (): Promise<string> => (inTauri ? invoke("get_device_name") : Promise.resolve(mockName)),
  setDeviceName: (name: string): Promise<string> => (inTauri ? invoke("set_device_name", { name }) : Promise.resolve((mockName = name.trim() || mockName))),
  nearby: (): Promise<NearbyDev[]> => (inTauri ? invoke("nearby") : Promise.resolve(mockNearby)),
  listPeers: (): Promise<Peer[]> => inTauri ? invoke("list_peers") : Promise.resolve([...mock.peers]),
  removePeer: (fp: string): Promise<boolean> => inTauri ? invoke("remove_peer", { fp }) : Promise.resolve(!!(mock.peers = mock.peers.filter((p) => p.fp !== fp))),
  startPairing: (): Promise<string> => inTauri ? invoke("start_pairing", {}) : Promise.resolve(mock.code),
  pairWith: (addr: string | undefined, code: string): Promise<string> =>
    inTauri ? invoke("pair_with", { addr: addr || null, code }) : Promise.reject("Demo mode: run inside the OneDesk desktop app to pair."),
  onPairResult: async (cb: (r: PairResult) => void): Promise<() => void> => inTauri ? listen<PairResult>("pair-result", (e) => cb(e.payload)) : () => {},
};
