// Bridge to the Rust core. Outside Tauri (plain `npm run dev` in a browser) every call is mocked.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
export type Peer = { fp: string; label: string; can_wake?: boolean };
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
export type ShareOpts = { layout?: [string, string][]; addr?: string; clipboard?: boolean; delayMs?: number; ctrlToCross?: boolean; pauseFullscreen?: boolean };
const events = (name: string) => (cb: (s: ShareState) => void): Promise<() => void> => (inTauri ? listen<ShareState>(name, (e) => cb(e.payload)) : Promise.resolve(() => {}));

export const share = {
  canShare: (): Promise<boolean> => (inTauri ? invoke<{ share: boolean }>("capabilities").then((c) => c.share) : Promise.resolve(true)),
  start: (role: "host" | "client", opts: ShareOpts): Promise<void> =>
    inTauri ? invoke("start_sharing", { role, opts }) : Promise.reject("Demo mode: run inside the OneDesk desktop app."),
  stop: (): Promise<void> => ifTauri("stop_sharing", {}, undefined),
  status: (): Promise<ShareState> => ifTauri("sharing_status", {}, { role: "", state: "", detail: "" }),
  onState: events("share-state"),
};

export const files = {
  receiving: (on: boolean): Promise<void> => ifTauri("set_file_receiving", { on }, undefined),
  pick: (): Promise<string[]> => ifTauri("pick_files", {}, []),
  pickFolders: (): Promise<string[]> => ifTauri("pick_folders", {}, []),
  send: (fp: string, paths: string[]): Promise<void> => (inTauri ? invoke("send_files", { fp, paths }) : Promise.reject("Demo mode: run inside the OneDesk app.")),
  onState: events("file-state"),
  /** Files dragged onto the window. */
  onDrop: (cb: (paths: string[]) => void): Promise<() => void> =>
    inTauri ? getCurrentWebview().onDragDropEvent((e) => { if (e.payload.type === "drop") cb(e.payload.paths); }) : Promise.resolve(() => {}),
};

export const receive = {
  set: (on: boolean): Promise<void> => ifTauri("set_remote_receiving", { on }, undefined),
  onState: events("receive-state"),
};

export const system = {
  wake: (fp: string): Promise<void> => ifTauri("wake_device", { fp }, undefined),
  autostart: (on: boolean): Promise<void> => ifTauri("set_autostart", { on }, undefined),
  closeToTray: (on: boolean): Promise<void> => ifTauri("set_close_to_tray", { on }, undefined),
};

export type Monitor = { name: string; width: number; height: number; primary: boolean };
export type Input =
  | "Leave"
  | { Enter: { x: number; y: number } }
  | { MouseAbs: { x: number; y: number; seq: number } }
  | { MouseButton: { button: "Left" | "Right" | "Middle" | "Back" | "Forward"; down: boolean } }
  | { Scroll: { dx: number; dy: number } }
  | { Key: { code: number; down: boolean; mods: number } };

export const screen = {
  startHost: (monitor: number | null, control: boolean, h264: boolean): Promise<void> => (inTauri ? invoke("start_screen_host", { monitor, control, h264 }) : Promise.reject("Demo mode: run inside the OneDesk desktop app.")),
  monitors: (): Promise<Monitor[]> => ifTauri("list_monitors", {}, []),
  input: (msg: Input): Promise<void> => ifTauri("screen_input", { msg }, undefined),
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
