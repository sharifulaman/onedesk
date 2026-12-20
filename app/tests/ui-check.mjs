// Automated UI check: drives headless Chrome over CDP (no extra dependencies; Node >= 22).
// Usage: node tests/ui-check.mjs [baseUrl]   (start `npm run preview -- --port 4173` first)
import { spawn } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const BASE = process.argv[2] ?? "http://localhost:4173";
const CHROME = process.env.CHROME ?? "C:/Program Files/Google/Chrome/Application/chrome.exe";
const OUT = process.env.SHOTS ?? join(tmpdir(), "onedesk-shots"); mkdirSync(OUT, { recursive: true });
const TABS = ["Home", "Layout", "Displays", "Files", "Clipboard", "Devices", "Remote", "Settings"];
const ALL = [[1920, 1080], [1280, 800], [1100, 700], [1024, 768], [768, 1024], [390, 844], [360, 640]];
const SIZES = process.env.WIDTHS ? ALL.filter(([w]) => process.env.WIDTHS.split(",").includes(String(w))) : ALL; // e.g. WIDTHS=1024,390 to run a part
const port = 9300 + Math.floor(Math.random() * 500);
const chrome = spawn(CHROME, ["--headless=new", `--remote-debugging-port=${port}`, `--user-data-dir=${mkdtempSync(join(tmpdir(), "od-"))}`, "--disable-gpu", "--hide-scrollbars", "about:blank"], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function ws() {
  for (let i = 0; i < 50; i++) {
    try { const t = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); const p = t.find((x) => x.type === "page"); if (p) return p.webSocketDebuggerUrl; } catch {}
    await sleep(200);
  }
  throw new Error("Chrome did not start");
}
const sock = new WebSocket(await ws()); await new Promise((r) => (sock.onopen = r));
let id = 0; const wait = new Map();
sock.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id && wait.has(d.id)) { wait.get(d.id)(d); wait.delete(d.id); } };
const send = (method, params = {}) => new Promise((res) => { const i = ++id; wait.set(i, res); sock.send(JSON.stringify({ id: i, method, params })); });
const ev = async (expression) => (await send("Runtime.evaluate", { expression, returnByValue: true })).result.result.value;

const PROBE = `(() => {
  const W = document.documentElement.clientWidth, bad = [];
  const sw = Math.max(document.documentElement.scrollWidth, document.body.scrollWidth);
  for (const e of document.querySelectorAll("body *")) {
    if (e.closest(".board") ) continue;                      // the layout canvas scrolls on purpose
    const r = e.getBoundingClientRect(); if (!r.width || !r.height) continue;
    const cs = getComputedStyle(e); if (cs.visibility === "hidden" || cs.display === "none" || cs.position === "fixed") continue;
    let p = e.parentElement, clipped = false; while (p) { const o = getComputedStyle(p).overflowX; if (o !== "visible" && p.scrollWidth <= p.clientWidth + 1 && p.getBoundingClientRect().right <= W + 1) { clipped = false; } if (o === "auto" || o === "scroll" || o === "hidden") { clipped = true; break; } p = p.parentElement; }
    if (!clipped && (r.right > W + 1 || r.left < -1)) bad.push((e.className && e.className.baseVal === undefined ? "." + String(e.className).split(" ")[0] : e.tagName) + " " + Math.round(r.left) + ".." + Math.round(r.right));
  }
  const small = [...document.querySelectorAll("button,a[href],input:not([type=checkbox]):not([type=range]):not([hidden]),select")].filter((e) => { const r = e.getBoundingClientRect(); const cs = getComputedStyle(e); return r.width && r.height && cs.opacity !== "0" && (r.height < 36 || r.width < 36) && !e.closest(".tile") && !e.closest(".board") && getComputedStyle(e).position !== "absolute"; }).map((e) => (e.getAttribute("aria-label") || e.textContent || e.tagName).trim().slice(0, 20) + " " + Math.round(e.getBoundingClientRect().width) + "x" + Math.round(e.getBoundingClientRect().height));
  // Content spilling out of the bottom of a card or button (a crushed box).
  const spill = [...document.querySelectorAll("button, .card")].filter((e) => e.clientHeight && getComputedStyle(e).overflowY === "visible" && e.scrollHeight > e.clientHeight + 2).map((e) => "." + String(e.className).split(" ")[0] + " " + e.scrollHeight + ">" + e.clientHeight);
  // Pictures on Home must not be cut off by their box (it hides overflow).
  for (const s of document.querySelectorAll(".stage")) { const b = s.getBoundingClientRect(); for (const e of s.querySelectorAll(".cap")) { const r = e.parentElement.getBoundingClientRect(); if (r.left < b.left - 1 || r.right > b.right + 1) spill.push("cut off " + e.textContent); } }
  return { spill: spill.slice(0, 6), overflowPx: sw - W, off: [...new Set(bad)].slice(0, 6), small: small.slice(0, 6), errs: window.__errs || [] };
})()`;

let fails = 0; const rows = [];
await send("Page.enable"); await send("Runtime.enable");
for (const [w, h] of SIZES) {
  await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: w < 700 });
  for (const tab of TABS) {
    await send("Page.navigate", { url: `${BASE}/#${tab}` }); await sleep(500);
    await ev("location.reload()"); await sleep(700);
    const r = await ev(PROBE);
    const shot = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
    writeFileSync(join(OUT, `${tab}-${w}x${h}.png`), Buffer.from(shot.result.data, "base64"));
    const ok = r.overflowPx <= 1 && r.off.length === 0 && r.spill.length === 0;
    if (!ok) fails++;
    rows.push(`${ok ? "PASS" : "FAIL"} ${String(w).padStart(4)}x${String(h).padEnd(4)} ${tab.padEnd(9)}${r.overflowPx > 1 ? ` overflow ${r.overflowPx}px` : ""}${r.off.length ? ` offscreen: ${r.off.join("; ")}` : ""}${r.spill.length ? ` spills: ${r.spill.join("; ")}` : ""}${r.small.length ? `  [small targets: ${r.small.join("; ")}]` : ""}`);
  }
}
console.log(rows.join("\n")); console.log(`\n${rows.length - fails}/${rows.length} passed. Screenshots: ${OUT}`);
sock.close(); chrome.kill(); process.exit(fails ? 1 : 0);
