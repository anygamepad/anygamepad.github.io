# 01 — Core library

The `anygamepad` crate: what Rust games import. It hides devices, modes, transports and OS differences behind one
canonical gamepad model.

Input comes from several **providers** (native, web, SDL3, gilrs) arbitrated
per device; see the [provider strategy](README.md#input-provider-strategy).

## Schedule

Upstream blockers from other files are shown as milestones on the date they are
expected to be done.

```mermaid
gantt
    dateFormat YYYY-MM-DD
    axisFormat %b %d
    title Core library (critical path in red, in progress in blue, done in grey)
    section Upstream blockers
    Re-plan baseline :milestone, t0, 2026-11-30, 0d
    F1 done :milestone, f1, 2026-10-10, 0d
    F3 done :milestone, f3, 2026-10-10, 0d
    D1 done :milestone, d1, 2026-10-14, 0d
    D4 done :milestone, d4, 2026-10-25, 0d
    H6 done :milestone, crit, h6, 2026-12-09, 0d
    H9 done :milestone, h9, 2026-12-29, 0d
    D3 done :milestone, crit, d3, 2027-01-01, 0d
    section Core library
    C1 Canonical gamepad model :done, c1, 2026-10-10, 3d
    C2 Device identity, fingerprint and provider trait :done, c2, 2026-10-10, 3d
    C4 Linux input backend (evdev + hidraw) :active, crit, c4, after c1 c2 h6, 3d
    C5 Windows input backend (HID + XInput) :active, c5, after c1 c2 t0, 5d
    C6 macOS input backend (IOKit HID + GameController) :active, c6, after c1 c2 t0, 5d
    C11 Web backend (Gamepad API + WebHID) and JS bindings :done, c11, 2026-10-13, 1d
    C13 SDL3 provider (incl. SDL HIDAPI drivers) :c13, after c1 c2 t0, 15d
    C14 gilrs provider (pure-Rust fallback) :c14, after c1 c2 t0, 10d
    C3 Mapping engine :done, c3, 2026-10-14, 1d
    C15 PlayStation input decoder (sans-IO) :active, c15, after c1 c2 h6, 2d
    C7 Native protocol drivers (PlayStation outputs and IMU, Switch Pro) :active, c7, after c4 c15, 7d
    C12 Multi-provider arbitration (dedup, priority) :c12, after c4 c13, 15d
    C9 Public API, docs and examples :c9, after c3 t0, 15d
    C8 Mode and clone detection heuristics :crit, c8, after c3 c4 d3 h9, 20d
    C10 Library 0.1.0 release :crit, c10, after c5 c6 c7 c8 c9 c11 c12 c14 d4, 5d
```

## Tasks

| ID | Task | Days | Blocked by | Blocks | Start | End | Slack |
|----|------|-----:|------------|--------|-------|-----|------:|
| C1 | Canonical gamepad model | 10 | F1, F3 | C4, C5, C6, C11, C13, C14, C3, C15, A4 | 2026-10-10 | 2026-10-13 | done |
| C2 | Device identity, fingerprint and provider trait | 10 | F3 | C4, C5, C6, C11, C13, C14, C15, D1, P1 | 2026-10-10 | 2026-10-13 | done |
| C4 | **Linux input backend (evdev + hidraw)** | 3 (of 20) | C1, C2, H6 | C7, C12, C8, D3, A5, A2 | 2026-12-09 | 2026-12-12 | 0 |
| C5 | Windows input backend (HID + XInput) | 5 (of 30) | C1, C2 | C10, A7, A6 | 2026-11-30 | 2026-12-05 | 22 |
| C6 | macOS input backend (IOKit HID + GameController) | 5 (of 25) | C1, C2 | C10, A8, A6 | 2026-11-30 | 2026-12-05 | 12 |
| C11 | Web backend (Gamepad API + WebHID) and JS bindings | 20 | C1, C2 | C10, W2, M1 | 2026-10-13 | 2026-10-14 | done |
| C13 | SDL3 provider (incl. SDL HIDAPI drivers) | 15 | C1, C2 | C12 | 2026-11-30 | 2026-12-15 | 22 |
| C14 | gilrs provider (pure-Rust fallback) | 10 | C1, C2 | C10 | 2026-11-30 | 2026-12-10 | 42 |
| C3 | Mapping engine | 20 | C1, D1 | C9, C8, D4, W5, H3, M1 | 2026-10-14 | 2026-10-14 | done |
| C15 | PlayStation input decoder (sans-IO) | 2 (of 10) | C1, C2, H6 | C7, W3 | 2026-12-09 | 2026-12-11 | 34 |
| C7 | Native protocol drivers (PlayStation outputs and IMU, Switch Pro) | 7 (of 20) | C4, C15 | C10 | 2026-12-12 | 2026-12-19 | 33 |
| C12 | Multi-provider arbitration (dedup, priority) | 15 | C4, C13 | C10 | 2026-12-15 | 2026-12-30 | 22 |
| C9 | Public API, docs and examples | 15 | C3 | C10 | 2026-11-30 | 2026-12-15 | 37 |
| C8 | **Mode and clone detection heuristics** | 20 | C3, C4, D3, H9 | C10 | 2027-01-01 | 2027-01-21 | 0 |
| C10 | **Library 0.1.0 release** | 5 | C5, C6, C7, C8, C9, C11, C12, C14, D4 | A10, M3 | 2027-01-21 | 2027-01-26 | 0 |

### C1 — Canonical gamepad model

- **Positional** face buttons (`South`, `East`, `West`, `North`) so game logic
  does not depend on the label printed on the button; plus a **label/glyph**
  layer (`A/B/X/Y`, `Cross/Circle/Square/Triangle`, Nintendo `B/A/Y/X`) for UI
  prompts.
- D-pad, shoulders, triggers (analog + digital), sticks and stick clicks,
  `Start/Select/Home/Share/Capture`, back paddles, touchpad (points + click),
  motion sensors (gyro/accelerometer in SI units), battery, connection type.
- Output capabilities: rumble (including dual-motor and HD rumble as optional
  capabilities), lightbar/player LEDs, adaptive triggers (optional).
- Every feature is described by a capability set, so games can query what a
  device supports.

Status (2026-10-13): done
(`RECORD/2026-10-10.c1-canonical-gamepad-model.completed.md`).

### C2 — Device identity, fingerprint and provider trait

Identity is more than VID/PID: bus type (USB, Bluetooth, BLE), version, product
string, HID report descriptor hash, OS, OS driver that owns the device
(`xpad`, `hid-playstation`, XUSB, HID, ...), browser and its Gamepad API
`id`/`mapping` when running on the web backend (C11), and detected mode.
Shared with the device database (D1) and the report schema (P1).

Also defines the `Provider` trait every input source implements (enumerate,
hotplug, open, read raw state, output) and how a provider describes the
identity of what it sees.

Status (2026-10-13): done
(`RECORD/2026-10-10.c2-device-identity-and-provider-trait.completed.md`).

### C3 — Mapping engine

Applies a device profile to raw elements: button remap, axis
inversion/range/center calibration, combined axes (e.g. Xbox triggers on a
single HID axis in DirectInput mode), hat-to-dpad, dead zones. Pure and
deterministic so it can be unit-tested and runs unchanged in WebAssembly (C11).

Status (2026-10-14): done
(`RECORD/2026-10-14.c3-mapping-engine.completed.md`): `anygamepad::mapping`
resolves a profile's mapping against a provider's raw layout once
(`Mapper::new`) and maps every raw state without allocating
(`Mapper::apply`), with the capabilities it drives and the inputs the device
lacks. Canonical sources (XInput, gilrs) need no profile, and trigger
buttons follow their axis unless a profile maps them. Centre and range come
from the raw layout; per-device calibration is a deadzone, as D1 decided.

### C4 — Linux native provider

`evdev` for devices bound to kernel drivers and `hidraw` for devices we drive
ourselves; hotplug via udev. Document required permissions (udev rules).

Status (2026-10-31): implemented
(`RECORD/2026-10-30.c4-linux-evdev-provider.WIP.md`): the evdev provider
(hotplug, motion, touchpad, rumble, LEDs through the LED class) and the
hidraw provider for pads on `hid-generic`, with udev rules; not yet tried
on a real pad. Left (3 days): the fixes the first test campaign (H6)
finds, running the desktop test mode (H5) on Linux with both providers.

### C5 — Windows native provider

Raw Input / HID for generic devices, XInput for XUSB devices (note: XInput does
not expose VID/PID, correlate with the HID/PnP device tree). Evaluate
GameInput as a future replacement.

Status (2026-11-30): next, the first task on the critical path that is
not the owner's. Built like C6: the parts that need no Windows tested on
Linux, the rest built and started on CI's Windows runners, then the
owner's check with real pads.

Status (2026-11-30, same day): implemented
(`RECORD/2026-11-30.c5-windows-native-provider.WIP.md`):
`native::windows::HidProvider` (the HID interfaces through `cfgmgr32`,
listed again every 500 ms; overlapped reads collected without waiting;
feature reads through `IOCTL_HID_GET_FEATURE` and output reports for the
PlayStation and Switch Pro drivers; any other game controller through
Windows' own HID parser, `HidP_GetUsages` and `HidP_GetUsageValue`, since
Windows gives no report descriptor; XInput pads' HID interfaces left to
XInput) and `native::windows::XInputProvider` (four slots, the Guide
button and the USB IDs through `XInputGetStateEx` and
`XInputGetCapabilitiesEx` when present, rumble, battery). The parts that
need no Windows (`native::winhid`, `native::xinput`) are tested on Linux;
CI's Windows runners start both providers. Left (5 days): the owner's
check on Windows with real pads (`examples/windows_pads.rs`) and the
fixes it brings. GameInput and Windows.Gaming.Input (trigger rumble) stay
for later; the desktop app is wired to them with A2.

### C6 — macOS native provider

IOKit `IOHIDManager` for generic HID devices, and the GameController
framework for the pads macOS drives itself (PlayStation, Xbox, Switch Pro,
MFi). GameController is required for the DualSense: macOS switches it to its
extended report, and IOKit then gets no input
([research note 06](../../docs/research/06-browser-gamepad-api.md#dualsense-in-chrome-on-macos-added-2026-10-14)).
A working reference on a real DualSense: `germadev/motorust`,
`src/gamepads/apple.rs` (`objc2-game-controller`).

Status (2026-11-11): implemented
(`RECORD/2026-11-11.c6-macos-native-provider.WIP.md`):
`native::macos::IoHidProvider` (IOHIDManager on a private run loop mode,
raw input reports, feature and output reports, seize for exclusive
access; generic pads through `anygamepad-hid`, the PlayStation and Switch
Pro pads through their C7 drivers when asked) and
`native::macos::GameControllerProvider` (extended gamepad, DualSense and
DualShock 4 touchpads, Xbox paddles and share button, motion, battery,
light bar, player index). By default the IOKit provider leaves the pads
GameController drives to it. The parts that need no Mac (`native::hid`,
`native::iokit`, `native::game_controller`) are tested on Linux; the
macOS code builds for both Mac targets, and CI's macOS runners start both
providers. Left (5 days): the owner's check on a Mac with real pads
(`examples/macos_pads.rs`), rumble through Core Haptics, and the fixes
the check brings. Wiring the providers into the desktop app is A2's.

### C7 — Native protocol drivers

Talk directly to devices over HID to unlock features hidden by generic
drivers. Drivers are **transport-agnostic** (sans-IO: they consume and produce
reports, the backend moves the bytes) so the same code runs over hidraw,
Windows HID, IOKit and WebHID:

- DualSense / DualShock 4, on top of C15's input decoding: switching
  Bluetooth pads to the full report (they start with a reduced report until a
  calibration feature report is read), IMU calibration, firmware information,
  output reports (lightbar, player LEDs, rumble, adaptive triggers) with the
  Bluetooth CRC32.
- Switch Pro Controller: handshake and subcommands to enable full report mode
  and IMU, player LEDs, rumble.

Status (2026-10-31): implemented
(`RECORD/2026-10-30.c7-native-protocol-drivers.WIP.md`): PlayStation
calibration, motion in SI units and output reports, and the Switch Pro
Controller's set-up exchange, calibration, motion and outputs, behind one
sans-IO `HidDriver` wired to hidraw (C4) and WebHID (W3); checked against
A4's emulated pads only. Left (7 days): adaptive triggers, the DualSense
Bluetooth light bar set-up, the Switch Pro Controller over WebHID, and the
fixes from the first test campaign (H6).

Status (2026-11-30): unchanged days. PR #21 added a sans-IO reader of
what a DualSense tells about itself (`protocol::playstation::info`:
firmware, board revision and colour, trigger motors, battery voltage,
usage counters, never the address or serial) and the tester's output
controls (vibration levels and patterns, light bar colour)
([`RECORD/2026-11-12.dualsense-controller-info-and-tester-layout.completed.md`](../../RECORD/2026-11-12.dualsense-controller-info-and-tester-layout.completed.md));
it waits for real pads like the rest.

### C15 — PlayStation input decoder

The input half of the PlayStation driver, split from C7 so the web can use it
before the native backends exist. Sans-IO and free of platform code, so it
builds for `wasm32-unknown-unknown` and every native target.

- DualSense (`054c:0ce6`), DualSense Edge (`054c:0df2`) and DualShock 4
  (`054c:05c4`, `054c:09cc`) input reports to the canonical state (C1):
  buttons, sticks, triggers, touchpad points and click, raw IMU values,
  battery and charging state.
- Every report form: USB, Bluetooth reduced (`0x01`) and Bluetooth full
  (`0x31` DualSense, `0x11` DualShock 4, with its CRC32 checked). In report
  `0x31`, only state payloads are decoded (audio payloads share the ID).
- Transport from the input report sizes, for WebHID, which does not report
  the bus.
- It only parses: sending feature or output reports is C7's.
- Never decode or request factory test data (`0x80`/`0x81`): it holds serial
  numbers and the Bluetooth MAC.

Start from [research note 09](../../docs/research/09-dualsense-hid-protocol.md)
and check it against `hid-playstation`. **Done when:** tests decode recorded
reports of a real DualSense over USB and Bluetooth (recorded with W3's raw
view, without identifying data), and DualShock 4 reports from the same
sources as note 09.

Status (2026-10-14): decoder implemented with tests on built reports
(`RECORD/2026-10-14.c15-playstation-decoder.WIP.md`); waiting on recordings
from a real pad.

Status (2026-10-31): the recordings come from the first test campaign
(H6): a test report's evidence holds the input reports of every step with
what the person was asked to do, and H7 replays them as tests. Left: 2
days.

### C8 — Mode and clone detection heuristics

Decide which profile applies when VID/PID is ambiguous: report descriptor
fingerprints, feature-report probing, product strings, per-OS quirks. Built on
the initial curated profiles (D3).

Re-planned on 2026-10-31: also blocked by the collection campaign (H9).
Its test reports give, for every unit, the identity it shows in each mode
and transport together with the mode the person set and the catalog model
it is (ground truth), on each OS and API: the data C8 needs to tell modes
and clones apart.

### C9 — Public API, docs and examples

Polling and event APIs, hotplug events, capability queries, examples (minimal
game loop, Bevy integration example).

Owner direction (2026-10-14): the Bevy integration is the library's use in
`germadev/motorust`, which today reads pads through gilrs and, on macOS,
GameController (`src/gamepads.rs`, `src/gamepads/apple.rs`), feeding Bevy's
gamepad events, rumble and DualSense adaptive triggers.

### C11 — Web backend and JS bindings

The library runs in the browser as WebAssembly; the web app (04) is built on
it.

- Web input backend for `wasm32-unknown-unknown` using `web-sys`: Gamepad API
  (polled from `requestAnimationFrame`, connect/disconnect events) and WebHID
  (Chromium, opt-in, user gesture required).
- `anygamepad-wasm` crate: `wasm-bindgen` API and generated TypeScript types for
  the web frontend (device list, raw and canonical state, wizard, reports).
- Rust games compiled to WASM get the same backend for free.

Status (2026-10-13): done
(`RECORD/2026-10-13.c11-web-backend-and-js-bindings.completed.md`): Gamepad
API provider, WebHID access (raw reports, not decoded) and the `Gamepads` /
`HidDevices` bindings. Wizard and report bindings come with W4 and W6.

### C12 — Multi-provider arbitration

- Correlate devices seen by several providers into one physical device
  (VID/PID, bus, OS device path/instance ID).
- Pick the owning provider per device from profile hints and a default
  priority (native protocol driver > SDL3 HIDAPI driver > native generic >
  gilrs); the others ignore that device.
- Configure SDL hints so SDL does not grab devices a native driver owns.
- Collection mode can open every provider in observe-only mode to record how
  each one sees the device.

### C13 — SDL3 provider

Optional `sdl3` Cargo feature using SDL3 (zlib license) through Rust bindings:
gamepad and joystick APIs, SDL HIDAPI drivers, GameControllerDB mappings,
sensors, rumble, LEDs. Decide static vs dynamic linking and document the build
requirements.

### C14 — gilrs provider

Optional `gilrs` Cargo feature: pure-Rust fallback for games that cannot link
C libraries.

### C10 — Library 0.1.0 release

Publish to crates.io; semver policy; changelog.

**Done when:** a sample game reads the same canonical input from at least one
Xbox, one PlayStation and one Switch-style controller on Linux, Windows,
macOS and in the browser (Chromium and Firefox) through WebAssembly.

Re-planned on 2026-10-31: the evidence for "reads the same canonical
input" is test reports (H1) with passing control checks, as the coverage
matrix (H8) shows them.
