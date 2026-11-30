//! What the Windows XInput provider reads, sans-IO (C5): an XInput pad's
//! layout, its state as raw values, its rumble, battery and identity. The
//! provider itself is `windows::XInputProvider`, on Windows.
//!
//! XInput already normalizes its pads (Xbox 360, Xbox One and Series, and
//! the many pads in XInput mode), so its elements are canonical buttons and
//! axes ([`RawSource::Button`], [`RawSource::Axis`]) with the values XInput
//! gives: sticks from -32768 to 32767 with Y up, triggers from 0 to 255.
//! The Guide button comes from `XInputGetStateEx` (`xinput1_4.dll` ordinal
//! 100), and the USB IDs from `XInputGetCapabilitiesEx` (ordinal 108), as
//! SDL reads them; neither is documented, so both are optional.

use anygamepad_model::identity::{Backend, DeviceIdentity, Os, ProviderKind};
use anygamepad_model::raw::{RawAxisInfo, RawLayout, RawSource, RawState};
use anygamepad_model::{Axis, Button, Output, OutputSet, Power, PowerState, Rumble};

/// XInput's user slots (`XUSER_MAX_COUNT`).
pub const SLOTS: u32 = 4;

/// `XINPUT_GAMEPAD::wButtons` bits, and the canonical button of each. The
/// Guide bit (`0x0400`) comes from `XInputGetStateEx` only.
pub const BUTTONS: [(u16, Button); 15] = [
    (0x1000, Button::South),
    (0x2000, Button::East),
    (0x4000, Button::West),
    (0x8000, Button::North),
    (0x0100, Button::LeftShoulder),
    (0x0200, Button::RightShoulder),
    (0x0020, Button::Select),
    (0x0010, Button::Start),
    (0x0040, Button::LeftStick),
    (0x0080, Button::RightStick),
    (0x0001, Button::DPadUp),
    (0x0002, Button::DPadDown),
    (0x0004, Button::DPadLeft),
    (0x0008, Button::DPadRight),
    (GUIDE, Button::Home),
];

/// The Guide button's bit in `XInputGetStateEx`'s state.
pub const GUIDE: u16 = 0x0400;

/// `XINPUT_CAPS_WIRELESS`.
pub const CAPS_WIRELESS: u16 = 0x0002;

/// `BATTERY_TYPE_*` values.
pub mod battery_type {
    /// `BATTERY_TYPE_DISCONNECTED`.
    pub const DISCONNECTED: u8 = 0;
    /// `BATTERY_TYPE_WIRED`: no battery.
    pub const WIRED: u8 = 1;
    /// `BATTERY_TYPE_ALKALINE`.
    pub const ALKALINE: u8 = 2;
    /// `BATTERY_TYPE_NIMH`.
    pub const NIMH: u8 = 3;
}

/// `XINPUT_GAMEPAD`: one reading of a pad.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XInputGamepad {
    /// `wButtons`.
    pub buttons: u16,
    /// `bLeftTrigger`.
    pub left_trigger: u8,
    /// `bRightTrigger`.
    pub right_trigger: u8,
    /// `sThumbLX`.
    pub thumb_lx: i16,
    /// `sThumbLY`, positive up.
    pub thumb_ly: i16,
    /// `sThumbRX`.
    pub thumb_rx: i16,
    /// `sThumbRY`, positive up.
    pub thumb_ry: i16,
}

/// What `XInputGetCapabilities` (or its `Ex` form) tells about a pad.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XInputCaps {
    /// `SubType` (`XINPUT_DEVSUBTYPE_*`: gamepad, wheel, arcade stick, ...).
    pub subtype: u8,
    /// `Flags` (`XINPUT_CAPS_*`).
    pub flags: u16,
    /// `VendorId`, from `XInputGetCapabilitiesEx` only.
    pub vendor_id: Option<u16>,
    /// `ProductId`, from `XInputGetCapabilitiesEx` only.
    pub product_id: Option<u16>,
    /// `ProductVersion`, from `XInputGetCapabilitiesEx` only.
    pub version: Option<u16>,
}

impl XInputCaps {
    /// Whether the pad is wireless (a receiver or Bluetooth).
    pub fn wireless(&self) -> bool {
        self.flags & CAPS_WIRELESS != 0
    }
}

/// The sticks, then the triggers, in layout order.
pub const AXES: [Axis; 6] = [
    Axis::LeftStickX,
    Axis::LeftStickY,
    Axis::RightStickX,
    Axis::RightStickY,
    Axis::LeftTrigger,
    Axis::RightTrigger,
];

/// One XInput pad as the provider reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XInputPad {
    /// `XInputGetStateEx` is available: the Guide button reads.
    guide: bool,
    /// The pad is wireless: it reports its battery.
    battery: bool,
}

impl XInputPad {
    /// A pad with these capabilities; `guide` when `XInputGetStateEx` is
    /// available.
    pub fn new(caps: &XInputCaps, guide: bool) -> Self {
        Self {
            guide,
            battery: caps.wireless(),
        }
    }

    fn buttons(&self) -> impl Iterator<Item = &(u16, Button)> {
        BUTTONS
            .iter()
            .filter(move |&&(bit, _)| self.guide || bit != GUIDE)
    }

    /// The elements [`XInputPad::fill`] writes.
    pub fn layout(&self) -> RawLayout {
        RawLayout {
            buttons: self
                .buttons()
                .map(|&(_, button)| RawSource::Button(button))
                .collect(),
            axes: AXES
                .iter()
                .map(|&axis| RawAxisInfo {
                    source: RawSource::Axis(axis),
                    min: if axis.is_trigger() { 0.0 } else { -32768.0 },
                    max: if axis.is_trigger() { 255.0 } else { 32767.0 },
                })
                .collect(),
            battery: self.battery,
            ..RawLayout::default()
        }
    }

    /// The outputs: the two rumble motors.
    pub fn outputs(&self) -> OutputSet {
        OutputSet::from([Output::Rumble])
    }

    /// Writes a reading into `state`, which must fit the layout.
    pub fn fill(&self, gamepad: &XInputGamepad, state: &mut RawState) {
        for (value, &(bit, _)) in state.buttons.iter_mut().zip(self.buttons()) {
            *value = if gamepad.buttons & bit != 0 { 1.0 } else { 0.0 };
        }
        let axes = [
            f32::from(gamepad.thumb_lx),
            f32::from(gamepad.thumb_ly),
            f32::from(gamepad.thumb_rx),
            f32::from(gamepad.thumb_ry),
            f32::from(gamepad.left_trigger),
            f32::from(gamepad.right_trigger),
        ];
        state.axes.copy_from_slice(&axes);
        state.motion.clear();
    }
}

/// `XINPUT_VIBRATION`'s motor speeds for a rumble command: the left motor
/// is the low-frequency one.
pub fn vibration(rumble: Rumble) -> (u16, u16) {
    let speed = |strength: f32| (strength.clamp(0.0, 1.0) * f32::from(u16::MAX)).round() as u16;
    (speed(rumble.low_frequency), speed(rumble.high_frequency))
}

/// The power status of `XInputGetBatteryInformation`'s answer. XInput
/// tells the level in quarters and never whether the pad charges.
pub fn power(battery_type: u8, level: u8) -> Power {
    match battery_type {
        battery_type::WIRED => Power {
            state: PowerState::NoBattery,
            percent: None,
        },
        battery_type::ALKALINE | battery_type::NIMH => Power {
            state: PowerState::OnBattery,
            percent: Some(match level {
                0 => 0,
                1 => 25,
                2 => 60,
                _ => 100,
            }),
        },
        _ => Power::default(),
    }
}

/// A pad's identity as the XInput backend sees it: the USB IDs when
/// `XInputGetCapabilitiesEx` gave them. XInput tells no name, and not
/// whether a wireless pad goes through a receiver or Bluetooth.
pub fn identity(caps: &XInputCaps) -> DeviceIdentity {
    let mut identity = DeviceIdentity::new(ProviderKind::Native, Backend::XInput, Os::Windows);
    identity.vendor_id = caps.vendor_id.filter(|&id| id != 0);
    identity.product_id = caps.product_id.filter(|&id| id != 0);
    identity.version = caps.version;
    identity
}

#[cfg(test)]
mod tests {
    use anygamepad_model::Transport;

    use super::*;

    #[test]
    fn layout_with_and_without_the_guide_button() {
        let wired = XInputCaps {
            subtype: 1,
            ..XInputCaps::default()
        };
        let pad = XInputPad::new(&wired, true);
        let layout = pad.layout();
        assert_eq!(layout.buttons.len(), 15);
        assert_eq!(layout.buttons[0], RawSource::Button(Button::South));
        assert_eq!(layout.buttons[14], RawSource::Button(Button::Home));
        assert_eq!(layout.axes.len(), 6);
        assert_eq!(layout.axes[1].source, RawSource::Axis(Axis::LeftStickY));
        assert_eq!(
            (layout.axes[0].min, layout.axes[0].max),
            (-32768.0, 32767.0)
        );
        assert_eq!((layout.axes[5].min, layout.axes[5].max), (0.0, 255.0));
        assert!(!layout.battery);
        assert!(pad.outputs().contains(Output::Rumble));

        let without = XInputPad::new(&wired, false).layout();
        assert_eq!(without.buttons.len(), 14);
        assert!(!without.buttons.contains(&RawSource::Button(Button::Home)));
        let wireless = XInputCaps {
            flags: CAPS_WIRELESS,
            ..wired
        };
        assert!(XInputPad::new(&wireless, true).layout().battery);
    }

    #[test]
    fn readings_fill_the_raw_state() {
        let pad = XInputPad::new(&XInputCaps::default(), true);
        let layout = pad.layout();
        let mut state = RawState::for_layout(&layout);
        let reading = XInputGamepad {
            buttons: 0x1000 | 0x0001 | GUIDE,
            left_trigger: 255,
            right_trigger: 0,
            thumb_lx: -32768,
            thumb_ly: 32767,
            thumb_rx: 0,
            thumb_ry: -100,
        };
        pad.fill(&reading, &mut state);
        let pressed: Vec<RawSource> = layout
            .buttons
            .iter()
            .zip(&state.buttons)
            .filter(|&(_, &value)| value == 1.0)
            .map(|(&source, _)| source)
            .collect();
        assert_eq!(
            pressed,
            [
                RawSource::Button(Button::South),
                RawSource::Button(Button::DPadUp),
                RawSource::Button(Button::Home),
            ]
        );
        assert_eq!(state.axes, [-32768.0, 32767.0, 0.0, -100.0, 255.0, 0.0]);

        // Without `XInputGetStateEx`, the Guide bit is not a button.
        let pad = XInputPad::new(&XInputCaps::default(), false);
        let mut state = RawState::for_layout(&pad.layout());
        pad.fill(&reading, &mut state);
        assert_eq!(state.buttons.iter().filter(|&&v| v == 1.0).count(), 2);
    }

    #[test]
    fn rumble_battery_and_identity() {
        let rumble = Rumble {
            low_frequency: 1.0,
            high_frequency: 0.5,
        };
        assert_eq!(vibration(rumble), (65535, 32768));
        assert_eq!(vibration(Rumble::default()), (0, 0));

        assert_eq!(power(battery_type::WIRED, 0).state, PowerState::NoBattery);
        let alkaline = power(battery_type::ALKALINE, 1);
        assert_eq!(alkaline.state, PowerState::OnBattery);
        assert_eq!(alkaline.percent, Some(25));
        assert_eq!(power(battery_type::NIMH, 3).percent, Some(100));
        assert_eq!(power(battery_type::DISCONNECTED, 0), Power::default());
        assert_eq!(power(0xff, 2), Power::default());

        let caps = XInputCaps {
            subtype: 1,
            flags: 0,
            vendor_id: Some(0x045e),
            product_id: Some(0x0b12),
            version: Some(0x0507),
        };
        let identity = identity(&caps);
        assert_eq!(identity.backend, Backend::XInput);
        assert_eq!(identity.os, Os::Windows);
        assert_eq!(identity.vendor_id, Some(0x045e));
        assert_eq!(identity.product_id, Some(0x0b12));
        assert_eq!(identity.transport, Transport::Unknown);
        assert_eq!(identity.product_name, None);
        let unknown = super::identity(&XInputCaps::default());
        assert_eq!((unknown.vendor_id, unknown.product_id), (None, None));
    }
}
