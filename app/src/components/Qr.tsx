import qrcode from "qrcode-generator";
import { useMemo } from "react";

/** Real QR code rendered as an SVG path (no external service). */
export function Qr({ text, size = 150 }: { text: string; size?: number }) {
  const { n, d } = useMemo(() => {
    const q = qrcode(0, "M"); q.addData(text); q.make();
    const n = q.getModuleCount(); let d = "";
    for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) if (q.isDark(y, x)) d += `M${x} ${y}h1v1h-1z`;
    return { n, d };
  }, [text]);
  return (
    <svg width={size} height={size} viewBox={`-2 -2 ${n + 4} ${n + 4}`} role="img" aria-label="QR code for the receiver link" shapeRendering="crispEdges" style={{ background: "#fff", borderRadius: 16, padding: 6, alignSelf: "center" }}>
      <path d={d} fill="#0F172A" />
    </svg>
  );
}
