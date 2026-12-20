// USB HID usages (page 0x07). Must match crates/onedesk-input/src/keys.rs.
export const HID = { enter: 0x28, esc: 0x29, backspace: 0x2a, tab: 0x2b, space: 0x2c, shift: 0xe1 } as const;

/** `KeyboardEvent.code` (physical key) -> HID, for controlling a viewed screen. */
export const CODE_TO_HID: Record<string, number> = (() => {
  const m: Record<string, number> = {};
  [..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].forEach((c, i) => (m["Key" + c] = 0x04 + i));
  [..."1234567890"].forEach((c, i) => { m["Digit" + c] = 0x1e + i; m["Numpad" + c] = 0x59 + i; });
  for (let i = 1; i <= 12; i++) m["F" + i] = 0x39 + i;
  const rest: [string, number][] = [
    ["Enter", 0x28], ["Escape", 0x29], ["Backspace", 0x2a], ["Tab", 0x2b], ["Space", 0x2c], ["Minus", 0x2d], ["Equal", 0x2e],
    ["BracketLeft", 0x2f], ["BracketRight", 0x30], ["Backslash", 0x31], ["Semicolon", 0x33], ["Quote", 0x34], ["Backquote", 0x35],
    ["Comma", 0x36], ["Period", 0x37], ["Slash", 0x38], ["CapsLock", 0x39], ["PrintScreen", 0x46], ["ScrollLock", 0x47], ["Pause", 0x48],
    ["Insert", 0x49], ["Home", 0x4a], ["PageUp", 0x4b], ["Delete", 0x4c], ["End", 0x4d], ["PageDown", 0x4e],
    ["ArrowRight", 0x4f], ["ArrowLeft", 0x50], ["ArrowDown", 0x51], ["ArrowUp", 0x52], ["NumLock", 0x53],
    ["NumpadDivide", 0x54], ["NumpadMultiply", 0x55], ["NumpadSubtract", 0x56], ["NumpadAdd", 0x57], ["NumpadEnter", 0x58], ["NumpadDecimal", 0x63],
    ["IntlBackslash", 0x64], ["ControlLeft", 0xe0], ["ShiftLeft", 0xe1], ["AltLeft", 0xe2], ["MetaLeft", 0xe3],
    ["ControlRight", 0xe4], ["ShiftRight", 0xe5], ["AltRight", 0xe6], ["MetaRight", 0xe7],
  ];
  for (const [k, v] of rest) m[k] = v;
  return m;
})();

// US-layout punctuation: [HID, plain character, shifted character].
const PUNCT: [number, string, string][] = [
  [0x2d, "-", "_"], [0x2e, "=", "+"], [0x2f, "[", "{"], [0x30, "]", "}"], [0x31, "\\", "|"], [0x33, ";", ":"],
  [0x34, "'", '"'], [0x35, "`", "~"], [0x36, ",", "<"], [0x37, ".", ">"], [0x38, "/", "?"],
];
const SHIFTED_DIGITS = "!@#$%^&*()";

/** Typed character -> key + whether Shift is needed (assumes a US layout on the receiving PC). */
export function charToHid(ch: string): { hid: number; shift: boolean } | null {
  if (ch.length !== 1) return null;
  const lower = ch.toLowerCase();
  if (lower >= "a" && lower <= "z") return { hid: 0x04 + lower.charCodeAt(0) - 97, shift: ch !== lower };
  if (ch >= "1" && ch <= "9") return { hid: 0x1e + ch.charCodeAt(0) - 49, shift: false };
  if (ch === "0") return { hid: 0x27, shift: false };
  if (SHIFTED_DIGITS.includes(ch)) return { hid: 0x1e + SHIFTED_DIGITS.indexOf(ch), shift: true };
  for (const [hid, a, b] of PUNCT) if (ch === a || ch === b) return { hid, shift: ch === b };
  if (ch === " ") return { hid: HID.space, shift: false };
  if (ch === "\n") return { hid: HID.enter, shift: false };
  return null;
}
