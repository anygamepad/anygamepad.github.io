//! [`XInputProvider`]: the pads XInput drives.

use std::time::{Duration, Instant};

use anygamepad_model::identity::ProviderKind;
use anygamepad_model::raw::RawState;
use anygamepad_model::{OutputCommand, Power, Rumble};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Input::XboxController::{
    BATTERY_DEVTYPE_GAMEPAD, XINPUT_BATTERY_INFORMATION, XINPUT_CAPABILITIES, XINPUT_FLAG_GAMEPAD,
    XINPUT_STATE, XINPUT_VIBRATION, XInputGetBatteryInformation, XInputGetCapabilities,
    XInputGetState, XInputSetState,
};

use super::wide;
use crate::native::winhid::{self, win32};
use crate::native::xinput::{self, SLOTS, XInputCaps, XInputGamepad, XInputPad};
use crate::provider::{
    Access, DeviceId, DeviceInfo, DeviceLocation, Provider, ProviderError, ProviderEvent,
};

/// How often [`Provider::update`] looks at the empty slots: asking XInput
/// about an empty slot is slow.
const EMPTY_SLOT_INTERVAL: Duration = Duration::from_secs(1);

/// How often a wireless pad's battery is read.
const BATTERY_INTERVAL: Duration = Duration::from_secs(5);

/// `xinput1_4.dll`'s ordinal of `XInputGetStateEx`.
const GET_STATE_EX: usize = 100;

/// `xinput1_4.dll`'s ordinal of `XInputGetCapabilitiesEx`.
const GET_CAPABILITIES_EX: usize = 108;

/// `XInputGetStateEx`: `XInputGetState` with the Guide button.
type GetStateEx = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;

/// `XInputGetCapabilitiesEx`: its first parameter must be 1.
type GetCapabilitiesEx = unsafe extern "system" fn(u32, u32, u32, *mut CapabilitiesEx) -> u32;

/// `XINPUT_CAPABILITIES_EX`, as SDL declares it.
#[repr(C)]
#[derive(Clone, Copy)]
struct CapabilitiesEx {
    capabilities: XINPUT_CAPABILITIES,
    vendor_id: u16,
    product_id: u16,
    product_version: u16,
    unknown1: u16,
    unknown2: u32,
}

struct Slot {
    id: DeviceId,
    info: DeviceInfo,
    pad: XInputPad,
    open: Option<Access>,
    power: Power,
    last_battery: Option<Instant>,
}

/// The Windows XInput provider (see the [module documentation](super)).
pub struct XInputProvider {
    get_state_ex: Option<GetStateEx>,
    get_capabilities_ex: Option<GetCapabilitiesEx>,
    slots: [Option<Slot>; SLOTS as usize],
    next_id: u64,
    last_empty_scan: Option<Instant>,
}

impl XInputProvider {
    /// A provider of XInput's four slots.
    pub fn new() -> Self {
        let name = wide("xinput1_4.dll");
        // SAFETY: `name` is NUL-terminated; the library is the one this
        // crate links XInput from, so loading it only adds a reference,
        // never released while the process runs.
        let module = unsafe { LoadLibraryW(name.as_ptr()) };
        let (mut get_state_ex, mut get_capabilities_ex) = (None, None);
        if !module.is_null() {
            // SAFETY: an ordinal in the low word of the name pointer
            // (`MAKEINTRESOURCEA`) looks the export up by ordinal.
            let state = unsafe { GetProcAddress(module, GET_STATE_EX as *const u8) };
            // SAFETY: as above.
            let caps = unsafe { GetProcAddress(module, GET_CAPABILITIES_EX as *const u8) };
            // SAFETY: ordinal 100 of `xinput1_4.dll` is `XInputGetStateEx`,
            // with `XInputGetState`'s signature (SDL relies on the same).
            get_state_ex = state.map(|f| unsafe {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, GetStateEx>(f)
            });
            // SAFETY: ordinal 108 is `XInputGetCapabilitiesEx`, with the
            // signature SDL declares.
            get_capabilities_ex = caps.map(|f| unsafe {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, GetCapabilitiesEx>(f)
            });
        }
        Self {
            get_state_ex,
            get_capabilities_ex,
            slots: [const { None }; SLOTS as usize],
            next_id: 1,
            last_empty_scan: None,
        }
    }

    /// A slot's reading; `Err` with the Win32 error when it is empty.
    fn state(&self, slot: u32) -> Result<XInputGamepad, u32> {
        // SAFETY: `XINPUT_STATE` is plain data, valid when zeroed.
        let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
        let result = match self.get_state_ex {
            // SAFETY: `slot` is below `XUSER_MAX_COUNT`; the call fills
            // `state`.
            Some(get) => unsafe { get(slot, &mut state) },
            // SAFETY: as above.
            None => unsafe { XInputGetState(slot, &mut state) },
        };
        if result != 0 {
            return Err(result);
        }
        let pad = state.Gamepad;
        Ok(XInputGamepad {
            buttons: pad.wButtons,
            left_trigger: pad.bLeftTrigger,
            right_trigger: pad.bRightTrigger,
            thumb_lx: pad.sThumbLX,
            thumb_ly: pad.sThumbLY,
            thumb_rx: pad.sThumbRX,
            thumb_ry: pad.sThumbRY,
        })
    }

    /// A connected slot's capabilities, with the USB IDs when
    /// `XInputGetCapabilitiesEx` answers.
    fn caps(&self, slot: u32) -> Option<XInputCaps> {
        if let Some(get) = self.get_capabilities_ex {
            // SAFETY: plain data, valid when zeroed.
            let mut caps: CapabilitiesEx = unsafe { std::mem::zeroed() };
            // SAFETY: the first parameter must be 1; the call fills `caps`.
            if unsafe { get(1, slot, XINPUT_FLAG_GAMEPAD, &mut caps) } == 0 {
                return Some(XInputCaps {
                    subtype: caps.capabilities.SubType,
                    flags: caps.capabilities.Flags,
                    vendor_id: Some(caps.vendor_id),
                    product_id: Some(caps.product_id),
                    version: Some(caps.product_version),
                });
            }
        }
        // SAFETY: plain data, valid when zeroed.
        let mut caps: XINPUT_CAPABILITIES = unsafe { std::mem::zeroed() };
        // SAFETY: `slot` is below `XUSER_MAX_COUNT`; the call fills `caps`.
        if unsafe { XInputGetCapabilities(slot, XINPUT_FLAG_GAMEPAD, &mut caps) } != 0 {
            return None;
        }
        Some(XInputCaps {
            subtype: caps.SubType,
            flags: caps.Flags,
            ..XInputCaps::default()
        })
    }

    fn slot_of(&self, device: DeviceId) -> Option<usize> {
        self.slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|slot| slot.id == device))
    }

    fn open_slot(&mut self, device: DeviceId) -> Result<(u32, &mut Slot), ProviderError> {
        let index = self.slot_of(device).ok_or(ProviderError::UnknownDevice)?;
        let slot = self.slots[index].as_mut().expect("found above");
        if slot.open.is_none() {
            return Err(ProviderError::NotOpen);
        }
        Ok((index as u32, slot))
    }
}

impl Default for XInputProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Sets a slot's motors.
fn vibrate(slot: u32, rumble: Rumble) -> Result<(), ProviderError> {
    let (left, right) = xinput::vibration(rumble);
    let vibration = XINPUT_VIBRATION {
        wLeftMotorSpeed: left,
        wRightMotorSpeed: right,
    };
    // SAFETY: `slot` is below `XUSER_MAX_COUNT`; the call reads
    // `vibration`.
    match unsafe { XInputSetState(slot, &vibration) } {
        0 => Ok(()),
        error => Err(winhid::error(error)),
    }
}

/// A wireless pad's battery.
fn battery(slot: u32) -> Power {
    let mut info = XINPUT_BATTERY_INFORMATION {
        BatteryType: 0,
        BatteryLevel: 0,
    };
    // SAFETY: `slot` is below `XUSER_MAX_COUNT`; the call fills `info`.
    if unsafe { XInputGetBatteryInformation(slot, BATTERY_DEVTYPE_GAMEPAD, &mut info) } != 0 {
        return Power::default();
    }
    xinput::power(info.BatteryType, info.BatteryLevel)
}

impl Provider for XInputProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Native
    }

    fn update(&mut self, events: &mut Vec<ProviderEvent>) -> Result<(), ProviderError> {
        let now = Instant::now();
        let scan_empty = self
            .last_empty_scan
            .is_none_or(|last| now.duration_since(last) >= EMPTY_SLOT_INTERVAL);
        if scan_empty {
            self.last_empty_scan = Some(now);
        }
        for index in 0..SLOTS {
            let occupied = self.slots[index as usize].is_some();
            if !occupied && !scan_empty {
                continue;
            }
            let connected = match self.state(index) {
                Ok(_) => true,
                Err(win32::DEVICE_NOT_CONNECTED) => false,
                Err(error) => return Err(winhid::error(error)),
            };
            match (occupied, connected) {
                (true, false) => {
                    let slot = self.slots[index as usize].take().expect("occupied");
                    events.push(ProviderEvent::Removed(slot.id));
                }
                (false, true) => {
                    let Some(caps) = self.caps(index) else {
                        continue;
                    };
                    let pad = XInputPad::new(&caps, self.get_state_ex.is_some());
                    let id = DeviceId(self.next_id);
                    self.next_id += 1;
                    let info = DeviceInfo {
                        identity: xinput::identity(&caps),
                        // XInput tells no path: the slot is no location.
                        location: DeviceLocation::default(),
                        layout: pad.layout(),
                        outputs: pad.outputs(),
                    };
                    self.slots[index as usize] = Some(Slot {
                        id,
                        info,
                        pad,
                        open: None,
                        power: Power::default(),
                        last_battery: None,
                    });
                    events.push(ProviderEvent::Added(id));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn info(&self, device: DeviceId) -> Option<&DeviceInfo> {
        self.slot_of(device)
            .and_then(|index| self.slots[index].as_ref())
            .map(|slot| &slot.info)
    }

    /// [`Access::Exclusive`] is unsupported: XInput cannot hide a pad from
    /// other programs (A6 does that with HidHide).
    fn open(&mut self, device: DeviceId, access: Access) -> Result<(), ProviderError> {
        let index = self.slot_of(device).ok_or(ProviderError::UnknownDevice)?;
        if access == Access::Exclusive {
            return Err(ProviderError::Unsupported);
        }
        let slot = self.slots[index].as_mut().expect("found above");
        slot.open = Some(access);
        Ok(())
    }

    fn close(&mut self, device: DeviceId) {
        let Some(index) = self.slot_of(device) else {
            return;
        };
        let slot = self.slots[index].as_mut().expect("found above");
        if slot
            .open
            .take()
            .is_some_and(|access| access != Access::ObserveOnly)
        {
            let _ = vibrate(index as u32, Rumble::default());
        }
    }

    fn poll(&mut self, device: DeviceId, state: &mut RawState) -> Result<(), ProviderError> {
        let index = self.slot_of(device).ok_or(ProviderError::UnknownDevice)?;
        let reading = self.state(index as u32);
        let (slot_index, slot) = self.open_slot(device)?;
        if !state.fits(&slot.info.layout) {
            return Err(ProviderError::Backend(
                "state does not fit the layout".into(),
            ));
        }
        let reading = reading.map_err(winhid::error)?;
        slot.pad.fill(&reading, state);
        if slot.info.layout.battery {
            let now = Instant::now();
            if slot
                .last_battery
                .is_none_or(|last| now.duration_since(last) >= BATTERY_INTERVAL)
            {
                slot.last_battery = Some(now);
                slot.power = battery(slot_index);
            }
            state.power = slot.power;
        }
        Ok(())
    }

    fn send(&mut self, device: DeviceId, command: OutputCommand) -> Result<(), ProviderError> {
        let (index, slot) = self.open_slot(device)?;
        match (slot.open, command) {
            (Some(Access::ObserveOnly), _) => Err(ProviderError::Unsupported),
            (_, OutputCommand::Rumble(rumble)) => vibrate(index, rumble),
            _ => Err(ProviderError::Unsupported),
        }
    }
}
