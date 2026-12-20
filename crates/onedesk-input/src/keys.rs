//! Physical key table: USB HID usage <-> capture key (rdev) <-> per-OS injection code.
//! Injecting physical codes means the receiving PC applies its own keyboard layout.
use onedesk_proto::KeyCode;
use rdev::Key as R;

/// (capture key, HID usage, Windows scan code (0x80 = extended), X11 keycode, macOS virtual keycode)
type Row = (R, u16, u16, u16, u16);

#[rustfmt::skip]
const KEYS: &[Row] = &[
    (R::KeyA,0x04,0x1E,38,0),  (R::KeyB,0x05,0x30,56,11), (R::KeyC,0x06,0x2E,54,8),  (R::KeyD,0x07,0x20,40,2),
    (R::KeyE,0x08,0x12,26,14), (R::KeyF,0x09,0x21,41,3),  (R::KeyG,0x0A,0x22,42,5),  (R::KeyH,0x0B,0x23,43,4),
    (R::KeyI,0x0C,0x17,31,34), (R::KeyJ,0x0D,0x24,44,38), (R::KeyK,0x0E,0x25,45,40), (R::KeyL,0x0F,0x26,46,37),
    (R::KeyM,0x10,0x32,58,46), (R::KeyN,0x11,0x31,57,45), (R::KeyO,0x12,0x18,32,31), (R::KeyP,0x13,0x19,33,35),
    (R::KeyQ,0x14,0x10,24,12), (R::KeyR,0x15,0x13,27,15), (R::KeyS,0x16,0x1F,39,1),  (R::KeyT,0x17,0x14,28,17),
    (R::KeyU,0x18,0x16,30,32), (R::KeyV,0x19,0x2F,55,9),  (R::KeyW,0x1A,0x11,25,13), (R::KeyX,0x1B,0x2D,53,7),
    (R::KeyY,0x1C,0x15,29,16), (R::KeyZ,0x1D,0x2C,52,6),
    (R::Num1,0x1E,0x02,10,18), (R::Num2,0x1F,0x03,11,19), (R::Num3,0x20,0x04,12,20), (R::Num4,0x21,0x05,13,21),
    (R::Num5,0x22,0x06,14,23), (R::Num6,0x23,0x07,15,22), (R::Num7,0x24,0x08,16,26), (R::Num8,0x25,0x09,17,28),
    (R::Num9,0x26,0x0A,18,25), (R::Num0,0x27,0x0B,19,29),
    (R::Return,0x28,0x1C,36,36), (R::Escape,0x29,0x01,9,53), (R::Backspace,0x2A,0x0E,22,51),
    (R::Tab,0x2B,0x0F,23,48), (R::Space,0x2C,0x39,65,49), (R::Minus,0x2D,0x0C,20,27), (R::Equal,0x2E,0x0D,21,24),
    (R::LeftBracket,0x2F,0x1A,34,33), (R::RightBracket,0x30,0x1B,35,30), (R::BackSlash,0x31,0x2B,51,42),
    (R::SemiColon,0x33,0x27,47,41), (R::Quote,0x34,0x28,48,39), (R::BackQuote,0x35,0x29,49,50),
    (R::Comma,0x36,0x33,59,43), (R::Dot,0x37,0x34,60,47), (R::Slash,0x38,0x35,61,44), (R::CapsLock,0x39,0x3A,66,57),
    (R::F1,0x3A,0x3B,67,122), (R::F2,0x3B,0x3C,68,120), (R::F3,0x3C,0x3D,69,99),  (R::F4,0x3D,0x3E,70,118),
    (R::F5,0x3E,0x3F,71,96),  (R::F6,0x3F,0x40,72,97),  (R::F7,0x40,0x41,73,98),  (R::F8,0x41,0x42,74,100),
    (R::F9,0x42,0x43,75,101), (R::F10,0x43,0x44,76,109),(R::F11,0x44,0x57,95,103),(R::F12,0x45,0x58,96,111),
    (R::PrintScreen,0x46,0xB7,107,105), (R::ScrollLock,0x47,0x46,78,107), (R::Pause,0x48,0x45,127,113),
    (R::Insert,0x49,0xD2,118,114), (R::Home,0x4A,0xC7,110,115), (R::PageUp,0x4B,0xC9,112,116),
    (R::Delete,0x4C,0xD3,119,117), (R::End,0x4D,0xCF,115,119), (R::PageDown,0x4E,0xD1,117,121),
    (R::RightArrow,0x4F,0xCD,114,124), (R::LeftArrow,0x50,0xCB,113,123),
    (R::DownArrow,0x51,0xD0,116,125), (R::UpArrow,0x52,0xC8,111,126),
    (R::NumLock,0x53,0xC5,77,71), (R::KpDivide,0x54,0xB5,106,75), (R::KpMultiply,0x55,0x37,63,67),
    (R::KpMinus,0x56,0x4A,82,78), (R::KpPlus,0x57,0x4E,86,69), (R::KpReturn,0x58,0x9C,104,76),
    (R::Kp1,0x59,0x4F,87,83), (R::Kp2,0x5A,0x50,88,84), (R::Kp3,0x5B,0x51,89,85), (R::Kp4,0x5C,0x4B,83,86),
    (R::Kp5,0x5D,0x4C,84,87), (R::Kp6,0x5E,0x4D,85,88), (R::Kp7,0x5F,0x47,79,89), (R::Kp8,0x60,0x48,80,91),
    (R::Kp9,0x61,0x49,81,92), (R::Kp0,0x62,0x52,90,82), (R::KpDelete,0x63,0x53,91,65),
    (R::IntlBackslash,0x64,0x56,94,10),
    (R::ControlLeft,0xE0,0x1D,37,59), (R::ShiftLeft,0xE1,0x2A,50,56), (R::Alt,0xE2,0x38,64,58),
    (R::MetaLeft,0xE3,0xDB,133,55), (R::ControlRight,0xE4,0x9D,105,62), (R::ShiftRight,0xE5,0x36,62,60),
    (R::AltGr,0xE6,0xB8,108,61), (R::MetaRight,0xE7,0xDC,134,54),
];

pub fn from_rdev(k: R) -> Option<KeyCode> { KEYS.iter().find(|r| r.0 == k).map(|r| KeyCode(r.1)) }

/// The code to pass to `enigo`'s `raw()` on this OS.
pub fn native(c: KeyCode) -> Option<u16> {
    KEYS.iter().find(|r| r.1 == c.0).map(|r| if cfg!(target_os = "windows") { r.2 } else if cfg!(target_os = "macos") { r.4 } else { r.3 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn codes_are_unique_per_column() {
        let n = KEYS.len();
        assert_eq!(KEYS.iter().map(|r| r.1).collect::<HashSet<_>>().len(), n, "hid");
        assert_eq!(KEYS.iter().map(|r| r.2).collect::<HashSet<_>>().len(), n, "windows");
        assert_eq!(KEYS.iter().map(|r| r.3).collect::<HashSet<_>>().len(), n, "x11");
        assert_eq!(KEYS.iter().map(|r| r.4).collect::<HashSet<_>>().len(), n, "mac");
    }
    #[test]
    fn previously_missing_keys_now_map() {
        for k in [R::Comma, R::Dot, R::Minus, R::F5, R::Delete, R::Home, R::ControlRight, R::ShiftRight, R::Kp7] {
            assert!(from_rdev(k).and_then(native).is_some(), "{k:?}");
        }
    }
}
