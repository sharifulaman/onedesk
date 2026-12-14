# OneDesk — Product & Technical Specification

> One keyboard. One mouse. Every screen.
> Share input across computers and use any device as an extra monitor — over Wi‑Fi or LAN.

**Stack:** Rust (core engine) + Tauri 2 (desktop app) + React/TypeScript (UI inside Tauri)
**Status:** Draft v0.1 — all timelines and performance targets below are **estimates**, not measured figures.

---

## 1. Problem

People with 2+ devices (desktop + laptop, PC + Mac, PC + tablet) must:
- Switch between multiple keyboards and mice
- Email or USB-copy files and text between machines
- Buy a physical monitor when a spare laptop/tablet screen is sitting right there

Existing tools solve only one half:
| Tool | Shares mouse/keyboard | Extends screen | Notes |
|---|---|---|---|
| Deskflow / Synergy | ✅ | ❌ | Mature, C++ |
| Lan Mouse | ✅ | ❌ | Rust, good reference |
| Mouse Without Borders | ✅ | ❌ | Windows only |
| spacedesk | ❌ | ✅ | Windows host only |
| Apple Universal Control / Sidecar | ✅ / ✅ | ✅ | Apple devices only |

**OneDesk goal:** both features, cross-platform, in one app, with zero config.

---

## 2. Core Features

### 2.1 MVP (v1.0) — must-have
| # | Feature | Description |
|---|---|---|
| F1 | Auto-discovery | Devices on the same network appear automatically (mDNS) |
| F2 | Secure pairing | 6-digit code shown on one device, typed on the other |
| F3 | Mouse & keyboard sharing | Move cursor off a screen edge → it moves to the next device |
| F4 | Clipboard sync | Copy on one device, paste on another (text + images) |
| F5 | Layout editor | Drag device tiles to match physical desk layout |
| F6 | Hotkeys | Lock cursor (Ctrl+Alt+L); jump to device N (Ctrl+Alt+1…9); pause sharing |
| F7 | Tray/menu-bar app | Shows which device has the cursor; pause, switch, quit |
| F8 | File drag-and-drop | Drag a file across the screen edge; progress shown in tray |
| F9 | Auto-reconnect | Reconnects after sleep, restart or Wi‑Fi drop (exponential backoff) |
| F10 | Stuck-key protection | On disconnect, client releases every held key and button |
| F11 | Start with system | Launch at login, run hidden in tray |
| F12 | Clipboard history | Last 20 items (text, images, files) shared across devices; pin, clear |
| F13 | Settings screen | Hotkeys, clipboard limits, startup, theme (light/dark), language (English/Bangla), updates |

### 2.2 v2.0 — strong extras + extended screen
| # | Feature | Description |
|---|---|---|
| F14 | Extended screen | Host creates a virtual monitor, streams it to another device |
| F15 | Mirror mode | Duplicate a screen instead of extending |
| F16 | Browser receiver | Any tablet/phone opens a URL → becomes a screen (WebRTC) |
| F17 | Profiles | Saved layouts (e.g. Office, Home); auto-switch by Wi‑Fi network name |
| F18 | Game mode | Auto-pause sharing when a full-screen app/game is focused |
| F19 | Cursor finder | Shake mouse → cursor highlight ring on the active screen |
| F20 | Portrait screens | Rotate an extra screen to portrait (docs, code) |
| F21 | Send window to screen | Right-click title bar / hotkey → move window to extra screen |
| F22 | Audio sharing | Play a client's audio through the host's speakers (Opus over QUIC) |

### 2.3 v3.0 — mobile, wired, teams
| # | Feature | Description |
|---|---|---|
| F23 | Phone as remote | Phone app/web page as touchpad + keyboard for any paired PC |
| F24 | Touch & pen input | Tap/draw on tablet extra screen → mouse/pen events on host |
| F25 | USB cable mode | USB-C networking for lowest latency when Wi‑Fi is weak |
| F26 | Admin policy | Org-managed rules: who may pair, clipboard/file limits, disable features |
| F27 | Usage log | Who connected, when, from which device (local, exportable) |
| F28 | Remote help | Team lead controls a staff PC temporarily, only after on-screen approval |

### 2.4 Feature notes
- **Clipboard history:** stored in memory only by default; optional encrypted on-disk store. Passwords copied from password managers (marked "concealed" by the OS) are skipped.
- **Profiles:** profile = layout + per-device settings; matched by SSID, fallback to last used.
- **Game mode:** detect exclusive full-screen (Windows: `SHQueryUserNotificationState`; macOS: full-screen space check).
- **Remote help:** always requires the controlled user to click Allow; red border shown on their screen while active; one click to end.

---

## 3. System Architecture

```
┌──────────────────────── Device A (Host) ─────────────────────────┐
│                                                                   │
│  ┌─────────── Tauri App (UI) ───────────┐                         │
│  │ React + TS: Dashboard, Layout,       │                         │
│  │ Display, Settings, Pairing           │                         │
│  └──────────────┬───────────────────────┘                         │
│                 │ Tauri commands / events (IPC)                   │
│  ┌──────────────▼───────────────────────────────────────────┐    │
│  │                onedesk-core (Rust)                         │    │
│  │ ┌───────────┐ ┌──────────┐ ┌───────────┐ ┌─────────────┐ │    │
│  │ │ discovery │ │ session  │ │ input     │ │ clipboard   │ │    │
│  │ │ (mDNS)    │ │ & crypto │ │ capture/  │ │ sync        │ │    │
│  │ │           │ │ (QUIC)   │ │ inject    │ │             │ │    │
│  │ └───────────┘ └──────────┘ └───────────┘ └─────────────┘ │    │
│  │ ┌──────────────┐ ┌───────────────┐ ┌──────────────────┐  │    │
│  │ │ virtual      │ │ screen capture│ │ video encode     │  │    │
│  │ │ display      │ │               │ │ (HW accelerated) │  │    │
│  │ └──────────────┘ └───────────────┘ └──────────────────┘  │    │
│  └──────────────────────────┬───────────────────────────────┘    │
└─────────────────────────────┼────────────────────────────────────┘
                              │  QUIC (encrypted)  — input, clipboard, control
                              │  QUIC datagrams / WebRTC — video
┌─────────────────────────────▼──── Device B (Client) ─────────────┐
│  onedesk-core: input inject · clipboard · video decode · render   │
└───────────────────────────────────────────────────────────────────┘
```

### 3.1 Roles
- **Host (server):** the machine with the physical keyboard/mouse. Owns the layout.
- **Client:** receives input events; optionally acts as a display receiver.
- Any device can be either role; role is chosen in the UI.

---

## 4. Tech Stack

| Layer | Choice | Reason |
|---|---|---|
| Language (core) | Rust (stable, 2021 edition) | Memory safety, speed, cross-platform |
| Async runtime | `tokio` | Standard, works with quinn |
| Transport | `quinn` (QUIC) | Low latency, built-in TLS 1.3, streams + datagrams |
| Discovery | `mdns-sd` | Zero-config LAN discovery |
| Crypto / pairing | `rustls`, `ring`, SPAKE2 (`spake2` crate) | Code-based pairing without a server |
| Serialization | `serde` + `bincode` (or `postcard`) | Small, fast messages |
| Input capture (Windows) | `windows` crate: Raw Input + low-level hooks | Global capture |
| Input capture (macOS) | `core-graphics` CGEventTap | Needs Accessibility permission |
| Input capture (Linux) | `evdev` / libei + XDG input-capture portal (Wayland) | Wayland-safe |
| Input injection | `enigo` initially, then native APIs | Fast start, optimise later |
| Clipboard | `arboard` | Cross-platform text + image |
| Screen capture | Windows: DXGI Desktop Duplication / Windows.Graphics.Capture · macOS: ScreenCaptureKit · Linux: PipeWire | Native, GPU-friendly |
| Video encode | NVENC / AMF / QSV (Windows), VideoToolbox (macOS), VA-API (Linux) via `ffmpeg-next` or direct bindings | HW encode = low latency |
| Virtual display | Windows: Indirect Display Driver (IddCx) · macOS: CGVirtualDisplay · Linux: EVDI | Required for "extend" |
| Browser receiver | `webrtc-rs` on host, plain WebRTC in browser | No install on tablet |
| Desktop shell | Tauri 2 | Small binaries (~10 MB est.), Rust-native |
| UI | React + TypeScript + Vite + Tailwind | Fast UI dev inside Tauri |
| UI state | Zustand | Simple |
| Logging | `tracing` | Structured logs |
| Tests | `cargo test`, `insta`, Playwright (UI) | |

> **Why not Next.js:** Next.js is a web/server framework. It cannot capture global input or create virtual monitors. Use it only for a marketing/download website if needed.

---

## 5. Repository Structure

```
onedesk/
├── Cargo.toml                    # workspace
├── crates/
│   ├── onedesk-core/             # session manager, layout logic, state machine
│   ├── onedesk-proto/            # message types (serde), versioning
│   ├── onedesk-net/              # quinn transport, discovery, pairing
│   ├── onedesk-input/            # capture + inject, per-OS modules
│   │   └── src/{windows,macos,linux}.rs
│   ├── onedesk-clipboard/
│   ├── onedesk-display/          # capture, encode, decode, virtual display glue
│   └── onedesk-cli/              # headless daemon for testing/servers
├── drivers/
│   └── windows-idd/              # Indirect Display Driver (C++/Rust, signed)
├── app/                          # Tauri app
│   ├── src-tauri/                # Rust side: commands, tray, autostart
│   └── src/                      # React UI
│       ├── pages/{Dashboard,Layout,Displays,Pairing,Settings}.tsx
│       ├── components/
│       └── store/
├── web-receiver/                 # static page served by host for browser displays
└── docs/
```

---

## 6. Protocol

All control traffic on one QUIC connection per peer. Messages are `bincode`-encoded enums with a protocol version.

```rust
#[derive(Serialize, Deserialize)]
pub enum Msg {
    Hello { version: u16, device_id: Uuid, name: String, os: Os, screens: Vec<ScreenInfo> },
    PairRequest { spake_msg: Vec<u8> },
    PairConfirm { spake_msg: Vec<u8> },

    // Input (unreliable QUIC datagrams for motion, reliable stream for keys/buttons)
    MouseMove { dx: i32, dy: i32 },          // relative
    MouseAbs  { x: f32, y: f32 },            // normalised 0..1 on entry
    MouseButton { button: Button, down: bool },
    Scroll { dx: f32, dy: f32 },
    Key { code: KeyCode, down: bool, mods: Modifiers },

    // Focus control
    Enter { x: f32, y: f32 },                // cursor enters client
    Leave,                                    // cursor returns to host

    // Clipboard
    ClipboardOffer { kinds: Vec<ClipKind>, hash: u64 },
    ClipboardData  { kind: ClipKind, bytes: Vec<u8> },

    // Display
    DisplayStart { width: u32, height: u32, fps: u8, codec: Codec },
    DisplayStop,
    VideoFrame { pts: u64, keyframe: bool, data: Bytes },   // datagram/stream
    RequestKeyframe,

    Ping(u64), Pong(u64),
}
```

**Key rules**
- Keyboard events use **physical key codes** (USB HID), translated per OS → avoids layout bugs (e.g. Bangla vs English layout).
- Mouse motion = datagrams (drop old ones, never queue). Buttons/keys = reliable stream (never lose a key-up).
- On disconnect, client releases all held keys/buttons ("stuck key" protection).

---

## 7. Key Flows

### 7.1 Pairing
1. Device B shows a 6-digit code.
2. User types code on Device A.
3. SPAKE2 exchange over QUIC → shared secret → long-term device certificates stored in OS keychain.
4. Future connections are automatic and mutually authenticated.

### 7.2 Edge crossing
1. Host captures all input globally.
2. Cursor hits right edge of host screen; layout says Device B is on the right.
3. Host hides/locks local cursor, sends `Enter{x:0.0, y}` to B.
4. All input forwarded to B until cursor hits B's left edge → `Leave`.
5. Target: edge switch feels instant (**estimated < 10 ms on wired LAN, < 30 ms on Wi‑Fi**).

### 7.3 Extended display
1. User clicks "Use as extra screen" on Device B.
2. Host's virtual display driver adds a monitor at B's resolution.
3. Host captures that monitor → HW encoder (H.264 low-latency, CBR, no B-frames).
4. Frames sent to B → HW decode → render full-screen.
5. Cursor movement into that virtual monitor is local to host (no input forwarding needed).
6. Target: **estimated 30–60 ms glass-to-glass on good 5 GHz Wi‑Fi**, 30–60 fps.

---

## 8. Platform Notes & Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Windows virtual display needs a **signed kernel/UMDF driver** | High — can block v2 | Start from an open-source IddCx sample; budget for EV code-signing certificate |
| macOS CGVirtualDisplay is a private API | Medium — may break on OS updates | Fallback: mirror mode only, or HDMI dummy plug |
| Wayland blocks global input capture | Medium | Use XDG input-capture portal (GNOME 46+/KDE 6.1+) |
| macOS permissions (Accessibility, Screen Recording) | UX friction | Guided permission screen in onboarding |
| Antivirus flags input hooks | Medium | Code-sign all binaries, clear publisher name |
| Wi‑Fi latency spikes | Video stutter | Adaptive bitrate, keyframe on loss, recommend 5 GHz / Ethernet |
| Secure-desktop (UAC/login screen) not capturable on Windows | Low | Document limitation; optional Windows service later |

---

## 9. Security

- All traffic encrypted (QUIC/TLS 1.3); no cloud relay in v1 → nothing leaves the LAN.
- Device trust via pairing only; unknown devices cannot connect.
- Paired devices list with "Revoke" button.
- Clipboard sync can be disabled or limited to text; size cap (default 10 MB).
- No telemetry by default.

---

## 10. UI Screens (Tauri)

| Screen | Purpose |
|---|---|
| Onboarding | Name this device, grant permissions, choose Host/Client |
| Dashboard | Connected devices, status, latency, quick toggles |
| Layout | Drag device tiles around the host screen; snap to edges |
| Displays | Turn a device into extended/mirrored screen; resolution, fps, quality |
| Pairing | Show code / enter code; nearby devices list |
| Settings | General, Hotkeys, Clipboard, Profiles, Game mode, Security, Language, Updates |
| Tray menu | Active device, switch device, lock cursor, pause, clipboard history, file transfers, quit |

Design reference: see the **OneDesk UI design** artifact.

---

## 11. Milestones (estimates — one experienced Rust developer)

| Phase | Scope | Est. duration |
|---|---|---|
| P0 | Workspace, protocol, CLI host/client on Windows, mouse+keys over LAN | 3–4 weeks |
| P1 | Pairing, discovery, clipboard, stuck-key safety | 3 weeks |
| P2 | Tauri UI: dashboard, layout editor, tray, settings | 3–4 weeks |
| P3 | macOS + Linux input support, permissions UX | 4 weeks |
| P3b | File drag-and-drop, clipboard history, auto-reconnect, settings screen | 3–4 weeks |
| **v1.0 release** | Input, clipboard, files on Win/Mac/Linux | **~4–5 months** |
| P4 | Screen capture + HW encode + browser receiver (mirror mode) | 4 weeks |
| P5 | Windows virtual display driver (extend mode) | 4–6 weeks |
| P6 | macOS/Linux extend mode, adaptive bitrate | 4 weeks |
| **v2.0 release** | Extended screen | **+3–4 months** |

---

## 12. Success Metrics (targets)
- Pair two devices in < 60 seconds from first launch
- Edge switch latency < 30 ms on Wi‑Fi (p95)
- Zero stuck keys in 8-hour soak test
- Extended screen ≥ 30 fps at 1080p on 5 GHz Wi‑Fi
- Idle CPU < 1%, idle RAM < 80 MB (est.)

---

## 13. Getting Started (developer)

```bash
# prerequisites: Rust stable, Node 20+, pnpm
cargo install create-tauri-app
cargo create-tauri-app onedesk --template react-ts
cd onedesk
cargo new --lib crates/onedesk-core
# add deps
cargo add -p onedesk-core tokio quinn mdns-sd serde bincode arboard enigo tracing uuid
pnpm install && pnpm tauri dev
```

## 14. References
- Deskflow (protocol & edge cases): https://github.com/deskflow/deskflow
- Lan Mouse (Rust implementation): https://github.com/feschber/lan-mouse
- Tauri 2 docs: https://tauri.app
- quinn (QUIC): https://github.com/quinn-rs/quinn
- Microsoft Indirect Display Driver model: https://learn.microsoft.com/windows-hardware/drivers/display/indirect-display-driver-model-overview
