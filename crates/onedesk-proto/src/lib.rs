//! OneDesk wire protocol (spec §6). Keys use physical USB-HID codes, not layout-dependent chars.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const PROTOCOL_VERSION: u16 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Os { Windows, MacOs, Linux, Android, Ios, Browser }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Button { Left, Right, Middle, Back, Forward }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipKind { Text, Image, Files }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Codec { H264, H265, Av1 }
/// USB HID usage code (page 0x07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyCode(pub u16);
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers(pub u8);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenInfo { pub width: u32, pub height: u32, pub x: i32, pub y: i32, pub primary: bool }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Msg {
    Hello { version: u16, device_id: Uuid, name: String, os: Os, screens: Vec<ScreenInfo> },
    PairRequest { spake_msg: Vec<u8> },
    PairConfirm { spake_msg: Vec<u8> },
    MouseMove { dx: i32, dy: i32 },
    MouseAbs { x: f32, y: f32, seq: u32 },
    MouseButton { button: Button, down: bool },
    Scroll { dx: f32, dy: f32 },
    Key { code: KeyCode, down: bool, mods: Modifiers },
    Enter { x: f32, y: f32 },
    Leave,
    ClipboardOffer { kinds: Vec<ClipKind>, hash: u64 },
    ClipboardData { kind: ClipKind, bytes: Vec<u8> },
    DisplayStart { width: u32, height: u32, fps: u8, codec: Codec },
    DisplayStop,
    VideoFrame { pts: u64, keyframe: bool, data: Vec<u8> },
    RequestKeyframe,
    Ping(u64),
    Pong(u64),
}

pub fn encode(m: &Msg) -> Result<Vec<u8>, bincode::Error> { bincode::serialize(m) }
pub fn decode(b: &[u8]) -> Result<Msg, bincode::Error> { bincode::deserialize(b) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let msgs = vec![
            Msg::Hello { version: PROTOCOL_VERSION, device_id: Uuid::nil(), name: "ATIQ-PC".into(), os: Os::Windows,
                screens: vec![ScreenInfo { width: 2560, height: 1440, x: 0, y: 0, primary: true }] },
            Msg::Key { code: KeyCode(0x04), down: true, mods: Modifiers(1) },
            Msg::Enter { x: 0.0, y: 0.5 }, Msg::Leave, Msg::Ping(7),
        ];
        for m in msgs { assert_eq!(decode(&encode(&m).unwrap()).unwrap(), m); }
    }
    #[test]
    fn garbage_is_error() { assert!(decode(&[0xff, 0xff, 0xff]).is_err()); }
}
