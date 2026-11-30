//! [`HidProvider`]: HID game controllers through `hid.dll`.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use anygamepad_model::identity::ProviderKind;
use anygamepad_model::raw::RawState;
use anygamepad_model::{OutputCommand, OutputSet, Rumble};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_DevNode_PropertyW,
    CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW,
    CM_Get_Device_Interface_PropertyW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS,
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetManufacturerString,
    HidD_GetPreparsedData, HidD_GetProductString, HidP_GetButtonCaps, HidP_GetCaps,
    HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps, HidP_Input, HidP_MaxUsageListLength,
    PHIDP_PREPARSED_DATA,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_ContainerId, DEVPKEY_Device_InstanceId,
};
use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, DeviceIoControl, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent};
use windows_sys::core::GUID;

use super::{Handle, last_error, wide};
use crate::native::hid::HidPad;
use crate::native::winhid::{
    self, ButtonCaps, CapsPad, HidAttributes, HidpQuery, ValueCaps, interface_paths, wide_string,
    win32,
};
use crate::protocol::driver::Request;
use crate::provider::{
    Access, DeviceId, DeviceInfo, DeviceLocation, Provider, ProviderError, ProviderEvent,
};

/// How often [`Provider::update`] lists the HID interfaces again.
pub const RESCAN_INTERVAL: Duration = Duration::from_millis(500);

/// Input reports a poll takes from one device at most, so a flood of
/// reports cannot keep `poll` from returning.
const MAX_REPORTS_PER_POLL: usize = 256;

/// How long an output or feature report may take before it is cancelled.
const REQUEST_TIMEOUT_MS: u32 = 500;

/// Product and manufacturer strings: 126 characters and a NUL, the most a
/// USB string descriptor holds.
const STRING_CHARS: usize = 127;

/// `hid.dll`'s preparsed data of a device, freed on drop.
struct Preparsed(PHIDP_PREPARSED_DATA);

impl Drop for Preparsed {
    fn drop(&mut self) {
        // SAFETY: `HidD_GetPreparsedData` allocated it and this value owns
        // it, so it is freed exactly once.
        unsafe { HidD_FreePreparsedData(self.0) };
    }
}

/// The report sizes `HidP_GetCaps` tells, report ID byte included.
#[derive(Clone, Copy, Debug)]
struct Lengths {
    input: usize,
    output: usize,
    feature: usize,
}

/// How a pad's reports are read.
enum Pad {
    /// Through its protocol driver, from raw reports.
    Driven(HidPad),
    /// Through `hid.dll`'s parser, with the device's preparsed data.
    Generic {
        pad: CapsPad,
        preparsed: Preparsed,
        /// The longest usage list `HidP_GetUsages` can return.
        max_usages: usize,
    },
}

/// The overlapped read kept pending on an open device. Boxed: Windows
/// writes into the `OVERLAPPED` and the buffer until the read completes or
/// is cancelled, so neither may move.
struct PendingRead {
    overlapped: OVERLAPPED,
    event: Handle,
    buffer: Vec<u8>,
    /// A read is in flight.
    pending: bool,
}

// SAFETY: the `OVERLAPPED` holds the event handle and Windows' own
// bookkeeping, which any thread may use; the read in flight belongs to the
// provider that owns this value, whichever thread it moves to.
unsafe impl Send for PendingRead {}

struct Open {
    access: Access,
    file: Handle,
    read: Box<PendingRead>,
}

struct Entry {
    /// The interface path; never logged or serialized.
    path: String,
    info: DeviceInfo,
    pad: Pad,
    lengths: Lengths,
    open: Option<Open>,
    disconnected: bool,
    /// Windows refused to open the device.
    denied: bool,
}

/// The Windows HID provider (see the [module documentation](super)).
pub struct HidProvider {
    guid: GUID,
    entries: BTreeMap<DeviceId, Entry>,
    /// Interfaces listed that the provider does not take (not game
    /// controllers, XInput pads, or gone while probed), by path.
    ignored: BTreeSet<String>,
    next_id: u64,
    last_scan: Option<Instant>,
    epoch: Instant,
}

impl HidProvider {
    /// A provider of the HID game controllers (see
    /// [`winhid`](crate::native::winhid)).
    pub fn new() -> Result<Self, ProviderError> {
        let mut guid = GUID::from_u128(0);
        // SAFETY: writes the HID interface class GUID into `guid`.
        unsafe { HidD_GetHidGuid(&mut guid) };
        Ok(Self {
            guid,
            entries: BTreeMap::new(),
            ignored: BTreeSet::new(),
            next_id: 1,
            last_scan: None,
            epoch: Instant::now(),
        })
    }

    fn now_us(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_micros()).unwrap_or(u64::MAX)
    }

    /// The paths of the HID interfaces present now.
    fn interfaces(&self) -> Result<Vec<String>, ProviderError> {
        // The list can grow between the two calls: try again then.
        for _ in 0..4 {
            let mut length = 0u32;
            // SAFETY: writes the list's length, in characters, to `length`.
            let result = unsafe {
                CM_Get_Device_Interface_List_SizeW(
                    &mut length,
                    &self.guid,
                    std::ptr::null(),
                    CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
                )
            };
            if result != CR_SUCCESS {
                return Err(ProviderError::Backend(format!(
                    "listing HID interfaces failed ({result})"
                )));
            }
            let mut list = vec![0u16; length as usize];
            // SAFETY: `list` has room for `length` characters.
            let result = unsafe {
                CM_Get_Device_Interface_ListW(
                    &self.guid,
                    std::ptr::null(),
                    list.as_mut_ptr(),
                    length,
                    CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
                )
            };
            if result == CR_SUCCESS {
                return Ok(interface_paths(&list));
            }
        }
        Err(ProviderError::Backend(
            "listing HID interfaces failed".into(),
        ))
    }

    /// Compares the HID interfaces with the entries.
    fn scan(&mut self, events: &mut Vec<ProviderEvent>) -> Result<(), ProviderError> {
        let paths = self.interfaces()?;
        let present: BTreeSet<&str> = paths.iter().map(String::as_str).collect();
        let gone: Vec<DeviceId> = self
            .entries
            .iter()
            .filter(|(_, entry)| !present.contains(entry.path.as_str()))
            .map(|(&id, _)| id)
            .collect();
        for id in gone {
            if let Some(mut entry) = self.entries.remove(&id) {
                release(&mut entry);
            }
            events.push(ProviderEvent::Removed(id));
        }
        self.ignored.retain(|path| present.contains(path.as_str()));

        for path in &paths {
            let known = self.ignored.contains(path)
                || self.entries.values().any(|entry| &entry.path == path);
            if known {
                continue;
            }
            match probe(path) {
                Some(entry) => {
                    let id = DeviceId(self.next_id);
                    self.next_id += 1;
                    self.entries.insert(id, entry);
                    events.push(ProviderEvent::Added(id));
                }
                None => {
                    self.ignored.insert(path.clone());
                }
            }
        }
        Ok(())
    }

    fn entry_mut(&mut self, device: DeviceId) -> Result<&mut Entry, ProviderError> {
        let entry = self
            .entries
            .get_mut(&device)
            .ok_or(ProviderError::UnknownDevice)?;
        if entry.disconnected {
            return Err(ProviderError::Disconnected);
        }
        Ok(entry)
    }
}

impl Drop for HidProvider {
    fn drop(&mut self) {
        for entry in self.entries.values_mut() {
            release(entry);
        }
    }
}

/// Opens an interface path; `None` with the Win32 error when Windows
/// refuses. `access` 0 queries the device without reading it, which
/// Windows allows even for devices others hold.
fn open_path(path: &str, access: u32, share: u32, flags: u32) -> Result<Handle, u32> {
    let path = wide(path);
    // SAFETY: `path` is a NUL-terminated UTF-16 string that outlives the
    // call; no security attributes or template file.
    let raw = unsafe {
        CreateFileW(
            path.as_ptr(),
            access,
            share,
            std::ptr::null(),
            OPEN_EXISTING,
            flags,
            std::ptr::null_mut(),
        )
    };
    Handle::new(raw).ok_or_else(last_error)
}

/// A string `hid.dll` reads from the device (product or manufacturer).
fn device_string(
    file: &Handle,
    read: unsafe extern "system" fn(
        windows_sys::Win32::Foundation::HANDLE,
        *mut core::ffi::c_void,
        u32,
    ) -> bool,
) -> Option<String> {
    let mut buffer = [0u16; STRING_CHARS];
    // SAFETY: the buffer holds `STRING_CHARS` UTF-16 units, its size in
    // bytes is passed, and `read` writes at most that many.
    let read = unsafe {
        read(
            file.raw(),
            buffer.as_mut_ptr().cast(),
            (STRING_CHARS * 2) as u32,
        )
    };
    read.then(|| wide_string(&buffer)).flatten()
}

/// The device's input capabilities, as [`CapsPad`] takes them.
fn input_caps(preparsed: &Preparsed, caps: &HIDP_CAPS) -> (Vec<ButtonCaps>, Vec<ValueCaps>) {
    let mut buttons: Vec<HIDP_BUTTON_CAPS> = Vec::with_capacity(caps.NumberInputButtonCaps.into());
    let mut count = caps.NumberInputButtonCaps;
    // SAFETY: `buttons` has room for `count` capabilities, which
    // `HidP_GetButtonCaps` overwrites, then writes how many it wrote.
    let status =
        unsafe { HidP_GetButtonCaps(HidP_Input, buttons.as_mut_ptr(), &mut count, preparsed.0) };
    if status == HIDP_STATUS_SUCCESS {
        // SAFETY: `HidP_GetButtonCaps` initialized the first `count`
        // capabilities, no more than the capacity.
        unsafe { buttons.set_len(count.min(caps.NumberInputButtonCaps).into()) };
    }
    let mut values: Vec<HIDP_VALUE_CAPS> = Vec::with_capacity(caps.NumberInputValueCaps.into());
    let mut count = caps.NumberInputValueCaps;
    // SAFETY: as for the button capabilities.
    let status =
        unsafe { HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut count, preparsed.0) };
    if status == HIDP_STATUS_SUCCESS {
        // SAFETY: as for the button capabilities.
        unsafe { values.set_len(count.min(caps.NumberInputValueCaps).into()) };
    }
    let buttons = buttons
        .iter()
        .map(|caps| {
            // SAFETY: `IsRange` tells which member of the union Windows
            // filled; both are plain integers.
            let (min, max) = unsafe {
                if caps.IsRange {
                    (caps.Anonymous.Range.UsageMin, caps.Anonymous.Range.UsageMax)
                } else {
                    (caps.Anonymous.NotRange.Usage, caps.Anonymous.NotRange.Usage)
                }
            };
            ButtonCaps {
                report_id: caps.ReportID,
                usage_page: caps.UsagePage,
                usage_min: min,
                usage_max: max,
            }
        })
        .collect();
    let values = values
        .iter()
        .map(|caps| {
            // SAFETY: as for the button capabilities.
            let (min, max) = unsafe {
                if caps.IsRange {
                    (caps.Anonymous.Range.UsageMin, caps.Anonymous.Range.UsageMax)
                } else {
                    (caps.Anonymous.NotRange.Usage, caps.Anonymous.NotRange.Usage)
                }
            };
            ValueCaps {
                report_id: caps.ReportID,
                usage_page: caps.UsagePage,
                usage_min: min,
                usage_max: max,
                is_range: caps.IsRange,
                report_count: caps.ReportCount,
                bit_size: caps.BitSize,
                logical_min: caps.LogicalMin,
                logical_max: caps.LogicalMax,
            }
        })
        .collect();
    (buttons, values)
}

/// A device property read through `cfgmgr32.dll`, as raw bytes.
fn property(read: impl Fn(*mut u32, *mut u8, *mut u32) -> u32, expected: usize) -> Option<Vec<u8>> {
    let mut kind = 0u32;
    let mut size = expected as u32;
    let mut buffer = vec![0u8; expected];
    let result = read(&mut kind, buffer.as_mut_ptr(), &mut size);
    (result == CR_SUCCESS).then(|| {
        buffer.truncate(size as usize);
        buffer
    })
}

/// The container ID of the device behind an interface: the key Windows
/// gives every node of one physical device. Never serialized.
fn container(path: &str) -> Option<String> {
    let interface = wide(path);
    // A device instance ID is at most 200 characters (`MAX_DEVICE_ID_LEN`).
    let instance = property(
        |kind, buffer, size| {
            // SAFETY: `interface` is NUL-terminated; `buffer` holds `*size`
            // bytes, which the call writes at most, then the size written.
            unsafe {
                CM_Get_Device_Interface_PropertyW(
                    interface.as_ptr(),
                    &DEVPKEY_Device_InstanceId,
                    kind,
                    buffer,
                    size,
                    0,
                )
            }
        },
        402,
    )?;
    let instance: Vec<u16> = instance
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|&c| c != 0)
        .chain([0])
        .collect();
    let mut node = 0u32;
    // SAFETY: `instance` is a NUL-terminated device instance ID; the call
    // writes the device node handle to `node`.
    let result =
        unsafe { CM_Locate_DevNodeW(&mut node, instance.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
    if result != CR_SUCCESS {
        return None;
    }
    let id = property(
        |kind, buffer, size| {
            // SAFETY: as above, for the device node's container ID.
            unsafe {
                CM_Get_DevNode_PropertyW(node, &DEVPKEY_Device_ContainerId, kind, buffer, size, 0)
            }
        },
        16,
    )?;
    let bytes: [u8; 16] = id.try_into().ok()?;
    let data1 = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let data2 = u16::from_le_bytes([bytes[4], bytes[5]]);
    let data3 = u16::from_le_bytes([bytes[6], bytes[7]]);
    let tail: String = bytes[8..].iter().map(|b| format!("{b:02x}")).collect();
    Some(format!(
        "{{{data1:08x}-{data2:04x}-{data3:04x}-{}-{}}}",
        &tail[..4],
        &tail[4..]
    ))
}

/// Builds the entry of a newly listed interface, or `None` when the
/// provider does not take it.
fn probe(path: &str) -> Option<Entry> {
    if winhid::is_xinput_path(path) {
        return None;
    }
    let file = open_path(path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE, 0).ok()?;
    let mut preparsed_raw: PHIDP_PREPARSED_DATA = 0;
    // SAFETY: `file` is an open HID interface; the call allocates the
    // preparsed data, which `Preparsed` frees.
    if !unsafe { HidD_GetPreparsedData(file.raw(), &mut preparsed_raw) } {
        return None;
    }
    let preparsed = Preparsed(preparsed_raw);
    // SAFETY: `HIDP_CAPS` is plain data, valid when zeroed.
    let mut caps: HIDP_CAPS = unsafe { std::mem::zeroed() };
    // SAFETY: the preparsed data is valid; the call fills `caps`.
    if unsafe { HidP_GetCaps(preparsed.0, &mut caps) } != HIDP_STATUS_SUCCESS
        || !winhid::is_game_controller(caps.UsagePage, caps.Usage)
    {
        return None;
    }
    let mut attributes = HIDD_ATTRIBUTES {
        Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
        VendorID: 0,
        ProductID: 0,
        VersionNumber: 0,
    };
    // SAFETY: `attributes.Size` is set, as the call requires.
    if !unsafe { HidD_GetAttributes(file.raw(), &mut attributes) } {
        return None;
    }
    let attributes = HidAttributes {
        vendor_id: attributes.VendorID,
        product_id: attributes.ProductID,
        version: attributes.VersionNumber,
        product: device_string(&file, HidD_GetProductString),
        manufacturer: device_string(&file, HidD_GetManufacturerString),
        transport: winhid::transport_from_path(path),
    };
    let lengths = Lengths {
        input: caps.InputReportByteLength.into(),
        output: caps.OutputReportByteLength.into(),
        feature: caps.FeatureReportByteLength.into(),
    };
    if lengths.input == 0 {
        return None;
    }
    let pad = match HidPad::new(
        attributes.vendor_id,
        attributes.product_id,
        attributes.transport,
        None,
    ) {
        Some(pad) => Pad::Driven(pad),
        None => {
            let (buttons, values) = input_caps(&preparsed, &caps);
            let pad = CapsPad::new(&buttons, &values)?;
            // SAFETY: the preparsed data is valid; usage page 0 asks for
            // the longest list over every page.
            let max_usages = unsafe { HidP_MaxUsageListLength(HidP_Input, 0, preparsed.0) };
            Pad::Generic {
                pad,
                preparsed,
                max_usages: max_usages as usize,
            }
        }
    };
    let (layout, outputs) = match &pad {
        Pad::Driven(pad) => (pad.layout(), pad.outputs()),
        Pad::Generic { pad, .. } => (pad.layout().clone(), OutputSet::default()),
    };
    let info = DeviceInfo {
        identity: attributes.identity(),
        location: DeviceLocation::new(Some(path.to_owned()), container(path)),
        layout,
        outputs,
    };
    Some(Entry {
        path: path.to_owned(),
        info,
        pad,
        lengths,
        open: None,
        disconnected: false,
        denied: false,
    })
}

/// The Win32 access and sharing of an access mode: read-only to observe,
/// unshared when exclusive (other programs cannot open the pad after it,
/// though Windows' own input stacks still read it: hiding it is A6's).
fn access_flags(access: Access) -> (u32, u32) {
    match access {
        Access::ObserveOnly => (GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE),
        Access::Exclusive => (GENERIC_READ | GENERIC_WRITE, FILE_SHARE_NONE),
        _ => (
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
        ),
    }
}

/// A manual-reset event for overlapped I/O.
fn event() -> Result<Handle, ProviderError> {
    // SAFETY: an unnamed manual-reset event, not signaled, with default
    // security.
    let raw = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    Handle::new(raw).ok_or_else(|| winhid::error(last_error()))
}

/// Opens a device for reading.
fn open_device(entry: &mut Entry, access: Access) -> Result<(), ProviderError> {
    let (desired, share) = access_flags(access);
    let file =
        open_path(&entry.path, desired, share, FILE_FLAG_OVERLAPPED).map_err(winhid::error)?;
    let event = event()?;
    let overlapped = overlapped(&event);
    entry.open = Some(Open {
        access,
        file,
        read: Box::new(PendingRead {
            overlapped,
            event,
            buffer: vec![0; entry.lengths.input],
            pending: false,
        }),
    });
    Ok(())
}

/// Cancels an open device's pending read and closes it.
fn release(entry: &mut Entry) {
    let Some(mut open) = entry.open.take() else {
        return;
    };
    if open.read.pending {
        let mut transferred = 0u32;
        // SAFETY: cancels the read started with this `OVERLAPPED`, then
        // waits for Windows to be done with it and the buffer, which stay
        // allocated until after the wait.
        unsafe {
            CancelIoEx(open.file.raw(), &open.read.overlapped);
            GetOverlappedResult(open.file.raw(), &open.read.overlapped, &mut transferred, 1);
        }
        open.read.pending = false;
    }
}

/// `hid.dll`'s parser over one input report, for [`CapsPad::read`].
struct Query<'a> {
    preparsed: PHIDP_PREPARSED_DATA,
    report: &'a mut [u8],
    list: Vec<u16>,
}

impl HidpQuery for Query<'_> {
    fn usages(&mut self, page: u16, usages: &mut Vec<u16>) -> bool {
        let mut length = self.list.len() as u32;
        // SAFETY: `list` has room for `length` usages; the report buffer
        // and the preparsed data are the device's, valid for the call.
        let status = unsafe {
            HidP_GetUsages(
                HidP_Input,
                page,
                0,
                self.list.as_mut_ptr(),
                &mut length,
                self.preparsed,
                self.report.as_mut_ptr(),
                self.report.len() as u32,
            )
        };
        if status != HIDP_STATUS_SUCCESS {
            return false;
        }
        usages.extend_from_slice(&self.list[..(length as usize).min(self.list.len())]);
        true
    }

    fn value(&mut self, page: u16, usage: u16) -> Option<u32> {
        let mut value = 0u32;
        // SAFETY: the report buffer and the preparsed data are the
        // device's, valid for the call, which writes `value`.
        let status = unsafe {
            HidP_GetUsageValue(
                HidP_Input,
                page,
                0,
                usage,
                &mut value,
                self.preparsed,
                self.report.as_ptr(),
                self.report.len() as u32,
            )
        };
        (status == HIDP_STATUS_SUCCESS).then_some(value)
    }
}

/// Hands one input report (report ID first) to the pad.
fn receive(pad: &mut Pad, report: &mut [u8]) {
    match pad {
        Pad::Driven(pad) => pad.receive(report),
        Pad::Generic {
            pad,
            preparsed,
            max_usages,
        } => {
            let report_id = report.first().copied().unwrap_or(0);
            let mut query = Query {
                preparsed: preparsed.0,
                report,
                list: vec![0; (*max_usages).max(1)],
            };
            pad.read(report_id, &mut query);
        }
    }
}

/// Takes the input reports that arrived since the last call, keeping one
/// overlapped read pending.
fn drain(open: &mut Open, pad: &mut Pad) -> Result<(), ProviderError> {
    let read = &mut *open.read;
    for _ in 0..MAX_REPORTS_PER_POLL {
        if !read.pending {
            // SAFETY: the event belongs to this read and nothing waits on it.
            unsafe { ResetEvent(read.event.raw()) };
            // SAFETY: the buffer and the `OVERLAPPED` are boxed and stay
            // allocated until the read completes or `release` cancels it.
            let started = unsafe {
                ReadFile(
                    open.file.raw(),
                    read.buffer.as_mut_ptr(),
                    read.buffer.len() as u32,
                    std::ptr::null_mut(),
                    &mut read.overlapped,
                )
            };
            if started == 0 && last_error() != win32::IO_PENDING {
                return Err(winhid::error(last_error()));
            }
            read.pending = true;
        }
        let mut transferred = 0u32;
        // SAFETY: asks without waiting about the read started with this
        // `OVERLAPPED` on this file.
        let done =
            unsafe { GetOverlappedResult(open.file.raw(), &read.overlapped, &mut transferred, 0) };
        if done == 0 {
            let error = last_error();
            if error == win32::IO_INCOMPLETE {
                return Ok(());
            }
            read.pending = false;
            return Err(winhid::error(error));
        }
        read.pending = false;
        let length = (transferred as usize).min(read.buffer.len());
        receive(pad, &mut read.buffer[..length]);
    }
    Ok(())
}

/// Waits for an overlapped request on `file` to finish, at most
/// `timeout_ms`: the bytes it transferred. A request that takes longer is
/// cancelled, and waited for until Windows is done with its buffers.
fn finish(
    file: &Handle,
    overlapped: &OVERLAPPED,
    started: i32,
    timeout_ms: u32,
) -> Result<u32, ProviderError> {
    if started == 0 && last_error() != win32::IO_PENDING {
        return Err(winhid::error(last_error()));
    }
    let mut transferred = 0u32;
    // SAFETY: waits for the request started with this `OVERLAPPED`.
    let done =
        unsafe { GetOverlappedResultEx(file.raw(), overlapped, &mut transferred, timeout_ms, 0) };
    if done != 0 {
        return Ok(transferred);
    }
    let error = last_error();
    if error != WAIT_TIMEOUT {
        return Err(winhid::error(error));
    }
    // SAFETY: cancels the request, then waits until Windows is done with
    // its `OVERLAPPED` and buffers, which the caller keeps until then.
    unsafe {
        CancelIoEx(file.raw(), overlapped);
        GetOverlappedResult(file.raw(), overlapped, &mut transferred, 1);
    }
    Err(ProviderError::Backend("HID request timed out".into()))
}

/// An `OVERLAPPED` signaling `event`.
fn overlapped(event: &Handle) -> OVERLAPPED {
    // SAFETY: `OVERLAPPED` is plain data, valid when zeroed.
    let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
    overlapped.hEvent = event.raw();
    overlapped
}

/// Writes an output report (report ID first), padded to the device's
/// output report length as Windows requires.
fn write_output(file: &Handle, report: &[u8], length: usize) -> Result<(), ProviderError> {
    if length == 0 {
        return Err(ProviderError::Unsupported);
    }
    let mut buffer = report.to_vec();
    if buffer.len() < length {
        buffer.resize(length, 0);
    }
    let event = event()?;
    let mut overlapped = overlapped(&event);
    // SAFETY: `buffer` and `overlapped` outlive the write: `finish` waits
    // for it to complete, or cancels it and waits, before they drop.
    let started = unsafe {
        WriteFile(
            file.raw(),
            buffer.as_ptr(),
            buffer.len() as u32,
            std::ptr::null_mut(),
            &mut overlapped,
        )
    };
    finish(file, &overlapped, started, REQUEST_TIMEOUT_MS).map(|_| ())
}

/// Reads feature report `report_id`; the reply starts with the ID.
/// `IOCTL_HID_GET_FEATURE` rather than `HidD_GetFeature`, which takes no
/// `OVERLAPPED` on a handle opened for overlapped I/O, as hidapi does.
fn read_feature(file: &Handle, report_id: u8, length: usize) -> Result<Vec<u8>, ProviderError> {
    let mut buffer = vec![0u8; length.max(2)];
    buffer[0] = report_id;
    let event = event()?;
    let mut overlapped = overlapped(&event);
    // SAFETY: the buffer holds `buffer.len()` bytes, the call's input (the
    // report ID) and output; it and `overlapped` outlive the request, as
    // `finish` ensures.
    let started = unsafe {
        DeviceIoControl(
            file.raw(),
            winhid::IOCTL_HID_GET_FEATURE,
            buffer.as_ptr().cast(),
            buffer.len() as u32,
            buffer.as_mut_ptr().cast(),
            buffer.len() as u32,
            std::ptr::null_mut(),
            &mut overlapped,
        )
    };
    let read = finish(file, &overlapped, started, REQUEST_TIMEOUT_MS)? as usize;
    // An unnumbered report's count leaves out the 0 it starts with.
    let read = read + usize::from(report_id == 0);
    buffer.truncate(read.clamp(1, buffer.len()));
    Ok(buffer)
}

/// Sends what a driven pad asks for until it has nothing more.
fn transmit(entry: &mut Entry, now_us: u64) -> Result<(), ProviderError> {
    let (Pad::Driven(pad), Some(open)) = (&mut entry.pad, &entry.open) else {
        return Ok(());
    };
    while let Some(request) = pad.transmit(now_us) {
        match request {
            Request::Output(report) => write_output(&open.file, &report, entry.lengths.output)?,
            Request::ReadFeature(id) => match read_feature(&open.file, id, entry.lengths.feature) {
                Ok(reply) => pad.feature(&reply),
                Err(ProviderError::Disconnected) => return Err(ProviderError::Disconnected),
                Err(_) => pad.feature_failed(),
            },
        }
    }
    Ok(())
}

impl Provider for HidProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Native
    }

    /// Devices the provider takes that Windows refused to open.
    fn inaccessible(&self) -> usize {
        self.entries.values().filter(|entry| entry.denied).count()
    }

    fn update(&mut self, events: &mut Vec<ProviderEvent>) -> Result<(), ProviderError> {
        let removed: Vec<DeviceId> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.disconnected)
            .map(|(&id, _)| id)
            .collect();
        for id in removed {
            if let Some(mut entry) = self.entries.remove(&id) {
                release(&mut entry);
                // Windows can list a removed interface for a moment: not a
                // new device in the meantime.
                self.ignored.insert(entry.path);
            }
            events.push(ProviderEvent::Removed(id));
        }

        let now = Instant::now();
        if self
            .last_scan
            .is_some_and(|last| now.duration_since(last) < RESCAN_INTERVAL)
        {
            return Ok(());
        }
        self.last_scan = Some(now);
        self.scan(events)
    }

    fn info(&self, device: DeviceId) -> Option<&DeviceInfo> {
        self.entries
            .get(&device)
            .filter(|entry| !entry.disconnected)
            .map(|entry| &entry.info)
    }

    fn open(&mut self, device: DeviceId, access: Access) -> Result<(), ProviderError> {
        let now_us = self.now_us();
        let entry = self.entry_mut(device)?;
        let reopen = entry
            .open
            .as_ref()
            .is_some_and(|open| access_flags(open.access) != access_flags(access));
        if reopen {
            release(entry);
        }
        if entry.open.is_none() {
            let result = open_device(entry, access);
            entry.denied = result == Err(ProviderError::PermissionDenied);
            result?;
        }
        let open = entry.open.as_mut().expect("opened above");
        open.access = access;
        if access != Access::ObserveOnly {
            if let Pad::Driven(pad) = &mut entry.pad {
                pad.start();
            }
            let result = transmit(entry, now_us);
            if result == Err(ProviderError::Disconnected) {
                entry.disconnected = true;
            }
            result?;
        }
        Ok(())
    }

    fn close(&mut self, device: DeviceId) {
        let now_us = self.now_us();
        let Some(entry) = self.entries.get_mut(&device) else {
            return;
        };
        let observing = entry
            .open
            .as_ref()
            .is_none_or(|open| open.access == Access::ObserveOnly);
        if !observing {
            if let Pad::Driven(pad) = &mut entry.pad {
                if pad.send(OutputCommand::Rumble(Rumble::default())) {
                    let _ = transmit(entry, now_us);
                }
            }
        }
        release(entry);
    }

    fn poll(&mut self, device: DeviceId, state: &mut RawState) -> Result<(), ProviderError> {
        let now_us = self.now_us();
        let entry = self.entry_mut(device)?;
        if !state.fits(&entry.info.layout) {
            return Err(ProviderError::Backend(
                "state does not fit the layout".into(),
            ));
        }
        let open = entry.open.as_mut().ok_or(ProviderError::NotOpen)?;
        let access = open.access;
        if let Err(error) = drain(open, &mut entry.pad) {
            if error == ProviderError::Disconnected {
                entry.disconnected = true;
            }
            return Err(error);
        }
        if access != Access::ObserveOnly {
            let result = transmit(entry, now_us);
            if result == Err(ProviderError::Disconnected) {
                entry.disconnected = true;
            }
            result?;
        }
        match &mut entry.pad {
            Pad::Driven(pad) => pad.fill(state),
            Pad::Generic { pad, .. } => pad.fill(state),
        }
        Ok(())
    }

    fn send(&mut self, device: DeviceId, command: OutputCommand) -> Result<(), ProviderError> {
        let now_us = self.now_us();
        let entry = self.entry_mut(device)?;
        let open = entry.open.as_ref().ok_or(ProviderError::NotOpen)?;
        let Pad::Driven(pad) = &mut entry.pad else {
            return Err(ProviderError::Unsupported);
        };
        if open.access == Access::ObserveOnly || !pad.send(command) {
            return Err(ProviderError::Unsupported);
        }
        transmit(entry, now_us)
    }
}
