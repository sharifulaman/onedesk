import { ReactNode } from "react";
export const Icon = ({ d, size = 22, stroke = "currentColor", fill = "none" }: { d: string; size?: number; stroke?: string; fill?: string }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill={fill} stroke={stroke} strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>{d.split("|").map((p, i) => <path key={i} d={p} />)}</svg>
);
export const ICONS = {
  pc: "M3 6a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z|M8 20h8M12 16v4",
  laptop: "M5 6.5A1.5 1.5 0 0 1 6.5 5h11A1.5 1.5 0 0 1 19 6.5V15H5z|M2 19h20",
  tablet: "M8 2h8a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z|M11 18h2",
  plus: "M12 5v14M5 12h14", arrow: "M5 12h14M13 6l6 6-6 6", lock: "M5 13h14v8H5z|M8 13V9a4 4 0 0 1 8 0v4",
  pause: "M9 5v14M15 5v14", find: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z|M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
  game: "M4 8h16a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2z|M7 10v4M5 12h4",
  img: "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z|M21 16l-5-5-8 8",
  file: "M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z|M14 3v6h6",
  link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1|M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
  search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z|M20 20l-3.5-3.5", pin: "M15 3l6 6-3 1-4 4 1 5-2 2-4-4-5 5-1-1 5-5-4-4 2-2 5 1 4-4z",
  shield: "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z",
};
export const Seg = <T extends string>({ opts, value, onChange, label }: { opts: T[]; value: T; onChange: (v: T) => void; label?: string }) => (
  <div className="seg" role="radiogroup" aria-label={label} style={{ gridTemplateColumns: `repeat(${opts.length},1fr)` }}>
    {opts.map((o) => <button key={o} type="button" role="radio" aria-checked={o === value} className={o === value ? "on" : ""} onClick={() => onChange(o)}>{o}</button>)}
  </div>
);
export const Check = ({ checked, onChange }: { checked: boolean; onChange: (v: boolean) => void }) => <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />;
export const Card = ({ children, style, className = "" }: { children: ReactNode; style?: React.CSSProperties; className?: string }) => <section className={`card ${className}`} style={style}>{children}</section>;
export const kindIcon = { pc: ICONS.pc, laptop: ICONS.laptop, tablet: ICONS.tablet };
