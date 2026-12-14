// Character -> USB HID usage (page 0x07) + whether Shift is needed. Unmapped characters return null
// (the receiving PC only maps letters, digits, Enter, Esc, Backspace, Tab, Space and arrows for now).
export const HID = { enter: 0x28, esc: 0x29, backspace: 0x2a, tab: 0x2b, space: 0x2c, shift: 0xe1 } as const;

export function charToHid(ch: string): { hid: number; shift: boolean } | null {
  if (ch.length !== 1) return null;
  const lower = ch.toLowerCase();
  if (lower >= "a" && lower <= "z") return { hid: 0x04 + lower.charCodeAt(0) - 97, shift: ch !== lower };
  if (ch >= "1" && ch <= "9") return { hid: 0x1e + ch.charCodeAt(0) - 49, shift: false };
  if (ch === "0") return { hid: 0x27, shift: false };
  if (ch === " ") return { hid: HID.space, shift: false };
  if (ch === "\n") return { hid: HID.enter, shift: false };
  return null;
}
