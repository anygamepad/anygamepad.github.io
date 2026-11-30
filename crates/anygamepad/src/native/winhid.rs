//! What the Windows HID provider reads, sans-IO (C5): which devices it
//! takes, their identity and transport, and [`CapsPad`], the generic pads
//! read through `hid.dll`'s report parser. The provider itself is
//! `windows::HidProvider`, on Windows.
//!
//! # Which devices
//!
//! Windows lists every HID interface (`GUID_DEVINTERFACE_HID`). The
//! provider takes those whose top-level collection is a Generic Desktop
//! Joystick, Game Pad or Multi-axis Controller ([`is_game_controller`]),
//! except the HID interfaces of XInput pads ([`is_xinput_path`]), which
//! the XInput provider reads: their HID view merges the triggers into one
//! axis and has no rumble.
//!
//! A pad the library has a protocol driver for (DualShock 4, DualSense,
//! Switch Pro Controller) is read through it
//! ([`HidPad`](super::hid::HidPad)), from its raw input reports. Windows
//! does not give user-mode programs the report descriptor, so any other
//! pad is read through `hid.dll`'s own parser (`HidP_GetUsages`,
//! `HidP_GetUsageValue`) with the capabilities it lists ([`CapsPad`]),
//! named by usage as the descriptor reader names them on Linux, macOS and
//! the web.
//!
//! # Privacy
//!
//! The provider reads the vendor and product IDs and the version
//! (`HidD_GetAttributes`), the product and manufacturer strings, and the
//! report capabilities; never `HidD_GetSerialNumberString`, nor the
//! PlayStation pads' pairing and factory reports. The interface path and
//! the container ID locate the device on the host (a Bluetooth path holds
//! the pad's address) and are never serialized
//! ([`DeviceLocation`](crate::provider::DeviceLocation)).

use anygamepad_hid::MAX_RAW_ELEMENTS;
use anygamepad_model::Transport;
use anygamepad_model::identity::{Backend, DeviceIdentity, Os, ProviderKind};
use anygamepad_model::raw::{Hat, RawAxisInfo, RawLayout, RawSource, RawState};

use crate::provider::ProviderError;

/// Usage page and usage of the top-level collections the provider takes:
/// Generic Desktop Joystick, Game Pad and Multi-axis Controller.
pub const GAME_CONTROLLERS: [(u16, u16); 3] = [(0x01, 0x04), (0x01, 0x05), (0x01, 0x08)];

const GENERIC_DESKTOP: u16 = 0x01;
const HAT_SWITCH: u16 = 0x39;
const BUTTON: u16 = 0x09;
const FIRST_VENDOR_PAGE: u16 = 0xff00;

/// Service class of Bluetooth Classic HID devices, in their interface path.
const BLUETOOTH_HID: &str = "{00001124-0000-1000-8000-00805f9b34fb}";

/// Service class of HID over GATT (Bluetooth LE), in their interface path.
const BLUETOOTH_LE_HID: &str = "{00001812-0000-1000-8000-00805f9b34fb}";

/// Whether a top-level collection is a game controller's.
pub fn is_game_controller(usage_page: u16, usage: u16) -> bool {
    GAME_CONTROLLERS.contains(&(usage_page, usage))
}

/// Whether a HID interface path is an XInput pad's (`IG_` in its hardware
/// ID): the XInput provider reads it.
pub fn is_xinput_path(path: &str) -> bool {
    path.to_ascii_lowercase().contains("&ig_")
}

/// The transport an interface path tells: the Bluetooth HID service
/// classes, a USB vendor ID (`VID_`), or unknown.
pub fn transport_from_path(path: &str) -> Transport {
    let path = path.to_ascii_lowercase();
    if path.contains(BLUETOOTH_HID) {
        Transport::Bluetooth
    } else if path.contains(BLUETOOTH_LE_HID) {
        Transport::BluetoothLe
    } else if path.contains("#vid_") {
        Transport::Usb
    } else {
        Transport::Unknown
    }
}

/// `IOCTL_HID_GET_FEATURE` (`hidclass.h`):
/// `CTL_CODE(FILE_DEVICE_KEYBOARD, 100, METHOD_OUT_DIRECT, FILE_ANY_ACCESS)`.
pub const IOCTL_HID_GET_FEATURE: u32 = (0x0b << 16) | (100 << 2) | 2;

/// Win32 error codes the providers tell apart (`winerror.h`).
pub mod win32 {
    /// `ERROR_FILE_NOT_FOUND`: the interface went away.
    pub const FILE_NOT_FOUND: u32 = 2;
    /// `ERROR_ACCESS_DENIED`.
    pub const ACCESS_DENIED: u32 = 5;
    /// `ERROR_INVALID_HANDLE`.
    pub const INVALID_HANDLE: u32 = 6;
    /// `ERROR_BAD_COMMAND`: the device does not take the request.
    pub const BAD_COMMAND: u32 = 22;
    /// `ERROR_GEN_FAILURE`: what a read on a removed device fails with.
    pub const GEN_FAILURE: u32 = 31;
    /// `ERROR_SHARING_VIOLATION`: another program holds the device.
    pub const SHARING_VIOLATION: u32 = 32;
    /// `ERROR_NO_SUCH_DEVICE`.
    pub const NO_SUCH_DEVICE: u32 = 433;
    /// `ERROR_OPERATION_ABORTED`.
    pub const OPERATION_ABORTED: u32 = 995;
    /// `ERROR_IO_INCOMPLETE`: an overlapped read still waits.
    pub const IO_INCOMPLETE: u32 = 996;
    /// `ERROR_IO_PENDING`: an overlapped request started.
    pub const IO_PENDING: u32 = 997;
    /// `ERROR_DEVICE_NOT_CONNECTED`: the device went away, or an XInput
    /// slot is empty.
    pub const DEVICE_NOT_CONNECTED: u32 = 1167;
}

/// The provider error of a failed Win32 call.
pub fn error(code: u32) -> ProviderError {
    match code {
        win32::FILE_NOT_FOUND
        | win32::INVALID_HANDLE
        | win32::GEN_FAILURE
        | win32::NO_SUCH_DEVICE
        | win32::OPERATION_ABORTED
        | win32::DEVICE_NOT_CONNECTED => ProviderError::Disconnected,
        win32::ACCESS_DENIED => ProviderError::PermissionDenied,
        win32::SHARING_VIOLATION => ProviderError::Busy,
        win32::BAD_COMMAND => ProviderError::Unsupported,
        code => ProviderError::Backend(format!("Win32 error {code}")),
    }
}

/// What the provider reads of a HID interface (see the
/// [module documentation](self) for what it never reads).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HidAttributes {
    /// `HIDD_ATTRIBUTES::VendorID`.
    pub vendor_id: u16,
    /// `HIDD_ATTRIBUTES::ProductID`.
    pub product_id: u16,
    /// `HIDD_ATTRIBUTES::VersionNumber`.
    pub version: u16,
    /// `HidD_GetProductString`.
    pub product: Option<String>,
    /// `HidD_GetManufacturerString`.
    pub manufacturer: Option<String>,
    /// From the interface path ([`transport_from_path`]).
    pub transport: Transport,
}

impl HidAttributes {
    /// The device's identity as the Windows HID backend sees it.
    pub fn identity(&self) -> DeviceIdentity {
        let mut identity =
            DeviceIdentity::new(ProviderKind::Native, Backend::WindowsHid, Os::Windows);
        identity.transport = self.transport;
        identity.vendor_id = Some(self.vendor_id).filter(|&id| id != 0);
        identity.product_id = Some(self.product_id).filter(|&id| id != 0);
        identity.version = Some(self.version);
        identity.vendor_name = self.manufacturer.clone().filter(|name| !name.is_empty());
        identity.product_name = self.product.clone().filter(|name| !name.is_empty());
        identity
    }
}

/// A string `hid.dll` wrote into a UTF-16 buffer: up to its first NUL.
pub fn wide_string(buffer: &[u16]) -> Option<String> {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..end]);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The paths of a `CM_Get_Device_Interface_List` result: NUL-separated,
/// ending with an empty one.
pub fn interface_paths(list: &[u16]) -> Vec<String> {
    list.split(|&c| c == 0)
        .take_while(|path| !path.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// Input button capabilities (`HIDP_BUTTON_CAPS`), as the provider uses
/// them: a usage or a range of usages of one page in one report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonCaps {
    /// `ReportID`.
    pub report_id: u8,
    /// `UsagePage`.
    pub usage_page: u16,
    /// `Range.UsageMin`, or `NotRange.Usage`.
    pub usage_min: u16,
    /// `Range.UsageMax`, or `NotRange.Usage`.
    pub usage_max: u16,
}

/// Input value capabilities (`HIDP_VALUE_CAPS`), as the provider uses
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueCaps {
    /// `ReportID`.
    pub report_id: u8,
    /// `UsagePage`.
    pub usage_page: u16,
    /// `Range.UsageMin`, or `NotRange.Usage`.
    pub usage_min: u16,
    /// `Range.UsageMax`, or `NotRange.Usage`.
    pub usage_max: u16,
    /// `IsRange`: one value per usage of the range.
    pub is_range: bool,
    /// `ReportCount`: more than 1 without a range is a value array, which
    /// the provider leaves out.
    pub report_count: u16,
    /// `BitSize`.
    pub bit_size: u16,
    /// `LogicalMin`.
    pub logical_min: i32,
    /// `LogicalMax`.
    pub logical_max: i32,
}

impl ValueCaps {
    /// The logical range, with the maximum read as unsigned when the
    /// minimum is not negative: descriptors often encode `0..255` as
    /// `15 00 25 ff`, whose maximum Windows reads as -1.
    fn logical_range(&self) -> (i64, i64) {
        let min = i64::from(self.logical_min);
        let mut max = i64::from(self.logical_max);
        if min >= 0 && max < min && (1..32).contains(&self.bit_size) {
            max = (1i64 << self.bit_size) - 1;
        }
        (min, max)
    }

    /// A raw value from `HidP_GetUsageValue`, sign-extended when the
    /// logical minimum is negative.
    fn signed(&self, raw: u32) -> i64 {
        let size = u32::from(self.bit_size);
        if self.logical_min < 0 && (1..32).contains(&size) {
            let shift = 32 - size;
            i64::from(((raw << shift) as i32) >> shift)
        } else {
            i64::from(raw)
        }
    }
}

/// What a [`CapsPad`] asks `hid.dll` about each input report.
pub trait HidpQuery {
    /// Writes into `usages` the usages of `page` that are on in the report
    /// (`HidP_GetUsages`); `false` when the report does not carry the page.
    fn usages(&mut self, page: u16, usages: &mut Vec<u16>) -> bool;

    /// The raw value of a usage in the report (`HidP_GetUsageValue`);
    /// `None` when the report does not carry it.
    fn value(&mut self, page: u16, usage: u16) -> Option<u32>;
}

/// The buttons of one usage page in one report.
#[derive(Clone, Debug)]
struct ButtonGroup {
    report_id: u8,
    page: u16,
    /// (usage, button index), sorted by usage.
    buttons: Vec<(u16, usize)>,
}

/// What a value feeds, as the descriptor reader decides it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Button(usize),
    AnalogButton(usize),
    Axis(usize),
    Hat { index: usize, four_way: bool },
}

#[derive(Clone, Copy, Debug)]
struct ValueSlot {
    caps: ValueCaps,
    usage: u16,
    target: Target,
}

/// A HID game controller read through `hid.dll`'s report parser, from the
/// input capabilities of its top-level collection: the generic pads on
/// Windows, where the report descriptor is out of reach.
///
/// Elements are named and valued as [`anygamepad_hid::RawReader`] names
/// them, so a profile written from a Linux, macOS or web report fits:
/// buttons by usage (pressed or not), the Hat Switch as a hat (its null
/// state or a value out of range read as centered), 1-bit or 0 to 1
/// values as buttons, wider values on the Button page as analog buttons
/// over their logical range, and every other value as an axis over its
/// logical range. Vendor-defined pages and usage 0 are left out; a usage
/// several reports carry is one element, fed by each.
#[derive(Clone, Debug)]
pub struct CapsPad {
    layout: RawLayout,
    groups: Vec<ButtonGroup>,
    values: Vec<ValueSlot>,
    /// The latest value of every element: a report updates only the
    /// elements it carries.
    latest: RawState,
    /// Scratch list for `HidpQuery::usages`.
    usages: Vec<u16>,
}

impl CapsPad {
    /// The pad these input capabilities describe, if they hold at least
    /// one button, axis or hat.
    pub fn new(buttons: &[ButtonCaps], values: &[ValueCaps]) -> Option<Self> {
        let mut layout = RawLayout::default();
        let mut groups: Vec<ButtonGroup> = Vec::new();
        for caps in buttons {
            if caps.usage_page >= FIRST_VENDOR_PAGE || caps.usage_min > caps.usage_max {
                continue;
            }
            let group = match groups
                .iter()
                .position(|g| g.report_id == caps.report_id && g.page == caps.usage_page)
            {
                Some(index) => index,
                None => {
                    groups.push(ButtonGroup {
                        report_id: caps.report_id,
                        page: caps.usage_page,
                        buttons: Vec::new(),
                    });
                    groups.len() - 1
                }
            };
            // Bounded, so a range over a whole page stays cheap.
            let usages = (caps.usage_min.max(1)..=caps.usage_max).take(MAX_RAW_ELEMENTS);
            for usage in usages {
                let source = RawSource::Hid {
                    page: caps.usage_page,
                    usage,
                };
                if let Some(index) = element(&mut layout.buttons, source, |&button| button) {
                    groups[group].buttons.push((usage, index));
                }
            }
        }
        for group in &mut groups {
            group.buttons.sort_unstable();
            group.buttons.dedup_by_key(|&mut (usage, _)| usage);
        }
        groups.retain(|group| !group.buttons.is_empty());

        let mut slots = Vec::new();
        for caps in values {
            let array = !caps.is_range && caps.report_count > 1;
            if caps.usage_page >= FIRST_VENDOR_PAGE || array || caps.usage_min > caps.usage_max {
                continue;
            }
            let (min, max) = caps.logical_range();
            let digital = caps.bit_size == 1 || (min == 0 && max == 1);
            for usage in (caps.usage_min.max(1)..=caps.usage_max).take(MAX_RAW_ELEMENTS) {
                let source = RawSource::Hid {
                    page: caps.usage_page,
                    usage,
                };
                let target = if caps.usage_page == GENERIC_DESKTOP && usage == HAT_SWITCH {
                    element(&mut layout.hats, source, |&hat| hat).map(|index| Target::Hat {
                        index,
                        four_way: max - min == 3,
                    })
                } else if digital {
                    element(&mut layout.buttons, source, |&button| button).map(Target::Button)
                } else if caps.usage_page == BUTTON {
                    element(&mut layout.buttons, source, |&button| button).map(Target::AnalogButton)
                } else {
                    let axis = RawAxisInfo {
                        source,
                        min: min as f32,
                        max: max as f32,
                    };
                    element(&mut layout.axes, axis, |axis| axis.source).map(Target::Axis)
                };
                if let Some(target) = target {
                    slots.push(ValueSlot {
                        caps: *caps,
                        usage,
                        target,
                    });
                }
            }
        }
        if layout.buttons.is_empty() && layout.axes.is_empty() && layout.hats.is_empty() {
            return None;
        }
        let latest = RawState::for_layout(&layout);
        Some(Self {
            layout,
            groups,
            values: slots,
            latest,
            usages: Vec::new(),
        })
    }

    /// The elements the pad reports.
    pub fn layout(&self) -> &RawLayout {
        &self.layout
    }

    /// Reads input report `report_id` through `query`: only the elements
    /// the report carries change.
    pub fn read(&mut self, report_id: u8, query: &mut impl HidpQuery) {
        for group in self.groups.iter().filter(|g| g.report_id == report_id) {
            self.usages.clear();
            if !query.usages(group.page, &mut self.usages) {
                continue;
            }
            for &(usage, index) in &group.buttons {
                self.latest.buttons[index] = if self.usages.contains(&usage) {
                    1.0
                } else {
                    0.0
                };
            }
        }
        for slot in self.values.iter().filter(|s| s.caps.report_id == report_id) {
            let Some(raw) = query.value(slot.caps.usage_page, slot.usage) else {
                continue;
            };
            let value = slot.caps.signed(raw);
            let (min, max) = slot.caps.logical_range();
            let offset = value - min;
            let span = max - min;
            match slot.target {
                Target::Button(index) => {
                    self.latest.buttons[index] = if offset > 0 { 1.0 } else { 0.0 };
                }
                Target::AnalogButton(index) => {
                    self.latest.buttons[index] = if span > 0 {
                        (offset as f32 / span as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                }
                Target::Axis(index) => self.latest.axes[index] = value as f32,
                Target::Hat { index, four_way } => {
                    self.latest.hats[index] = match (four_way, i32::try_from(offset)) {
                        (true, Ok(quarter @ 0..4)) => Hat::from_hid(quarter * 2),
                        (false, Ok(eighth)) => Hat::from_hid(eighth),
                        _ => Hat::CENTERED,
                    };
                }
            }
        }
    }

    /// Writes the latest values into `state`, which must fit the layout.
    pub fn fill(&self, state: &mut RawState) {
        state.buttons.copy_from_slice(&self.latest.buttons);
        state.axes.copy_from_slice(&self.latest.axes);
        state.hats.copy_from_slice(&self.latest.hats);
        state.motion.clear();
    }
}

/// The index of the element of `list` with `new`'s source, added if new.
/// `None` when the list is full.
fn element<T: Copy>(list: &mut Vec<T>, new: T, source: impl Fn(&T) -> RawSource) -> Option<usize> {
    let wanted = source(&new);
    if let Some(index) = list.iter().position(|element| source(element) == wanted) {
        return Some(index);
    }
    if list.len() >= MAX_RAW_ELEMENTS {
        return None;
    }
    list.push(new);
    Some(list.len() - 1)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn hid(page: u16, usage: u16) -> RawSource {
        RawSource::Hid { page, usage }
    }

    #[test]
    fn device_paths() {
        let usb = r"\\?\hid#vid_054c&pid_0ce6&mi_03#7&2c4f0d4e&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let bluetooth = r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&09cc#9&1a2b3c4d&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let ble = r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02045e_PID&0b13_REV&0509_aabbccddeeff#a&1&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let xinput = r"\\?\HID#VID_045E&PID_028E&IG_00#3&1b2c3d4e&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(transport_from_path(usb), Transport::Usb);
        assert_eq!(transport_from_path(bluetooth), Transport::Bluetooth);
        assert_eq!(transport_from_path(ble), Transport::BluetoothLe);
        assert_eq!(
            transport_from_path(r"\\?\HID#something"),
            Transport::Unknown
        );
        assert!(is_xinput_path(xinput));
        assert!(!is_xinput_path(usb));
        assert!(!is_xinput_path(bluetooth));
    }

    #[test]
    fn game_controller_collections() {
        assert!(is_game_controller(0x01, 0x05));
        assert!(is_game_controller(0x01, 0x04));
        assert!(is_game_controller(0x01, 0x08));
        // Keyboard, mouse, a vendor collection.
        assert!(!is_game_controller(0x01, 0x06));
        assert!(!is_game_controller(0x01, 0x02));
        assert!(!is_game_controller(0xff00, 0x05));
    }

    #[test]
    fn feature_ioctl() {
        // The value hidapi uses.
        assert_eq!(IOCTL_HID_GET_FEATURE, 0x000b_0192);
    }

    #[test]
    fn errors() {
        assert_eq!(
            error(win32::DEVICE_NOT_CONNECTED),
            ProviderError::Disconnected
        );
        assert_eq!(error(win32::GEN_FAILURE), ProviderError::Disconnected);
        assert_eq!(error(win32::ACCESS_DENIED), ProviderError::PermissionDenied);
        assert_eq!(error(win32::SHARING_VIOLATION), ProviderError::Busy);
        assert_eq!(
            error(1784),
            ProviderError::Backend("Win32 error 1784".into())
        );
    }

    #[test]
    fn strings_and_lists() {
        let mut buffer: Vec<u16> = "Wireless Controller".encode_utf16().collect();
        buffer.extend([0, 0x41, 0x42]);
        assert_eq!(wide_string(&buffer).as_deref(), Some("Wireless Controller"));
        assert_eq!(wide_string(&[0, 0x41]), None);
        assert_eq!(wide_string(&[0x20, 0x20]), None);
        let mut list: Vec<u16> = r"\\?\hid#a".encode_utf16().collect();
        list.push(0);
        list.extend(r"\\?\hid#b".encode_utf16());
        list.extend([0, 0]);
        assert_eq!(interface_paths(&list), [r"\\?\hid#a", r"\\?\hid#b"]);
        assert!(interface_paths(&[0]).is_empty());
    }

    #[test]
    fn identity() {
        let attributes = HidAttributes {
            vendor_id: 0x2dc8,
            product_id: 0x6001,
            version: 0x0100,
            product: Some("8BitDo SN30 Pro".into()),
            manufacturer: Some(String::new()),
            transport: Transport::Usb,
        };
        let identity = attributes.identity();
        assert_eq!(identity.backend, Backend::WindowsHid);
        assert_eq!(identity.os, Os::Windows);
        assert_eq!(identity.vendor_id, Some(0x2dc8));
        assert_eq!(identity.product_id, Some(0x6001));
        assert_eq!(identity.version, Some(0x0100));
        assert_eq!(identity.product_name.as_deref(), Some("8BitDo SN30 Pro"));
        assert_eq!(identity.vendor_name, None);
        assert_eq!(identity.transport, Transport::Usb);
        assert_eq!(identity.descriptor_hash, None);
    }

    /// One report as `hid.dll` would parse it.
    #[derive(Default)]
    struct Report {
        usages: BTreeMap<u16, Vec<u16>>,
        values: BTreeMap<(u16, u16), u32>,
    }

    impl HidpQuery for Report {
        fn usages(&mut self, page: u16, usages: &mut Vec<u16>) -> bool {
            self.usages
                .get(&page)
                .map(|on| usages.extend_from_slice(on))
                .is_some()
        }

        fn value(&mut self, page: u16, usage: u16) -> Option<u32> {
            self.values.get(&(page, usage)).copied()
        }
    }

    /// A generic pad: report 1 with 12 buttons, a hat with a null state and
    /// two signed sticks; report 2 with an 8-bit throttle written `0..-1`.
    fn caps() -> (Vec<ButtonCaps>, Vec<ValueCaps>) {
        let value = |report_id, page, usage, bit_size, logical_min, logical_max| ValueCaps {
            report_id,
            usage_page: page,
            usage_min: usage,
            usage_max: usage,
            is_range: false,
            report_count: 1,
            bit_size,
            logical_min,
            logical_max,
        };
        let buttons = vec![ButtonCaps {
            report_id: 1,
            usage_page: BUTTON,
            usage_min: 1,
            usage_max: 12,
        }];
        let values = vec![
            value(1, 0x01, 0x39, 4, 0, 7),
            ValueCaps {
                usage_min: 0x30,
                usage_max: 0x31,
                is_range: true,
                report_count: 2,
                ..value(1, 0x01, 0x30, 16, -32768, 32767)
            },
            value(2, 0x02, 0xbb, 8, 0, -1),
            // A vendor value and a value array: left out.
            value(1, 0xff00, 0x01, 8, 0, 255),
            ValueCaps {
                report_count: 4,
                ..value(1, 0x01, 0x35, 8, 0, 255)
            },
        ];
        (buttons, values)
    }

    #[test]
    fn layout_from_caps() {
        let (buttons, values) = caps();
        let pad = CapsPad::new(&buttons, &values).unwrap();
        let layout = pad.layout();
        assert_eq!(layout.buttons.len(), 12);
        assert_eq!(layout.buttons[0], hid(0x09, 1));
        assert_eq!(layout.buttons[11], hid(0x09, 12));
        assert_eq!(layout.hats, [hid(0x01, 0x39)]);
        let axes: Vec<_> = layout
            .axes
            .iter()
            .map(|a| (a.source, a.min, a.max))
            .collect();
        assert_eq!(
            axes,
            [
                (hid(0x01, 0x30), -32768.0, 32767.0),
                (hid(0x01, 0x31), -32768.0, 32767.0),
                // `25 ff` read as 255.
                (hid(0x02, 0xbb), 0.0, 255.0),
            ]
        );
    }

    #[test]
    fn reports_update_the_elements_they_carry() {
        let (buttons, values) = caps();
        let mut pad = CapsPad::new(&buttons, &values).unwrap();
        let mut state = RawState::for_layout(pad.layout());

        let mut first = Report::default();
        first.usages.insert(BUTTON, vec![1, 12]);
        first.values.insert((0x01, 0x39), 2); // right
        first.values.insert((0x01, 0x30), 0x8000); // -32768
        first.values.insert((0x01, 0x31), 0x7fff);
        pad.read(1, &mut first);
        let mut second = Report::default();
        second.values.insert((0x02, 0xbb), 200);
        pad.read(2, &mut second);
        pad.fill(&mut state);
        assert_eq!(state.buttons[0], 1.0);
        assert_eq!(state.buttons[1], 0.0);
        assert_eq!(state.buttons[11], 1.0);
        assert_eq!(state.hats, [Hat(Hat::RIGHT)]);
        assert_eq!(state.axes, [-32768.0, 32767.0, 200.0]);

        // Report 1 again, the hat in its null state: the throttle keeps its
        // value, released buttons read 0.
        let mut third = Report::default();
        third.usages.insert(BUTTON, vec![]);
        third.values.insert((0x01, 0x39), 8);
        third.values.insert((0x01, 0x30), 0);
        third.values.insert((0x01, 0x31), 0);
        pad.read(1, &mut third);
        pad.fill(&mut state);
        assert_eq!(state.buttons[0], 0.0);
        assert_eq!(state.buttons[11], 0.0);
        assert_eq!(state.hats, [Hat::CENTERED]);
        assert_eq!(state.axes, [0.0, 0.0, 200.0]);
    }

    #[test]
    fn four_way_hats_analog_and_digital_values() {
        let value = |page, usage, bit_size, logical_min, logical_max| ValueCaps {
            report_id: 0,
            usage_page: page,
            usage_min: usage,
            usage_max: usage,
            is_range: false,
            report_count: 1,
            bit_size,
            logical_min,
            logical_max,
        };
        let values = [
            value(0x01, 0x39, 2, 0, 3),
            value(BUTTON, 5, 8, 0, 255),
            value(0x01, 0x90, 1, 0, 1),
        ];
        let mut pad = CapsPad::new(&[], &values).unwrap();
        assert_eq!(pad.layout().buttons, [hid(BUTTON, 5), hid(0x01, 0x90)]);
        let mut state = RawState::for_layout(pad.layout());
        let mut report = Report::default();
        report.values.insert((0x01, 0x39), 1); // a quarter turn: right
        report.values.insert((BUTTON, 5), 51);
        report.values.insert((0x01, 0x90), 1);
        pad.read(0, &mut report);
        pad.fill(&mut state);
        assert_eq!(state.hats, [Hat(Hat::RIGHT)]);
        assert_eq!(state.buttons, [0.2, 1.0]);
    }

    #[test]
    fn caps_without_controls_are_refused() {
        assert!(CapsPad::new(&[], &[]).is_none());
        let vendor = ButtonCaps {
            report_id: 0,
            usage_page: 0xff01,
            usage_min: 1,
            usage_max: 8,
        };
        assert!(CapsPad::new(&[vendor], &[]).is_none());
    }
}
