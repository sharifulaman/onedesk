// Bridge to the Rust core. Outside Tauri (plain `npm run dev` in a browser) every call is mocked.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
export type Peer = { fp: string; label: string };
export type PairResult = { ok: boolean; fp?: string; error?: string };

const mock = { code: "527309", peers: [{ fp: "0bfeca0ed6abc2aa".padEnd(64, "0"), label: "MacBook Air (demo)" }] as Peer[] };

export const api = {
  listPeers: (): Promise<Peer[]> => inTauri ? invoke("list_peers") : Promise.resolve([...mock.peers]),
  removePeer: (fp: string): Promise<boolean> => inTauri ? invoke("remove_peer", { fp }) : Promise.resolve(!!(mock.peers = mock.peers.filter((p) => p.fp !== fp))),
  startPairing: (): Promise<string> => inTauri ? invoke("start_pairing", {}) : Promise.resolve(mock.code),
  pairWith: (addr: string, code: string): Promise<string> =>
    inTauri ? invoke("pair_with", { addr, code }) : Promise.reject("Demo mode: run inside the OneDesk desktop app to pair."),
  onPairResult: async (cb: (r: PairResult) => void): Promise<() => void> => inTauri ? listen<PairResult>("pair-result", (e) => cb(e.payload)) : () => {},
};
