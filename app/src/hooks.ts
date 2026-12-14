import { useEffect, useMemo } from "react";
import { useStore, buildDevices } from "./store/useStore";

/** Devices to display, kept fresh: refreshes now and every `ms` while mounted. */
export function useDevices(ms = 4000) {
  const refresh = useStore((s) => s.refresh);
  const me = useStore((s) => s.me), peers = useStore((s) => s.peers), nearby = useStore((s) => s.nearby);
  const demo = useStore((s) => s.demo), sides = useStore((s) => s.sides), removed = useStore((s) => s.removed);
  useEffect(() => { refresh(); const t = setInterval(refresh, ms); return () => clearInterval(t); }, [refresh, ms]);
  return useMemo(() => buildDevices({ me, peers, nearby, demo, sides, removed }), [me, peers, nearby, demo, sides, removed]);
}
