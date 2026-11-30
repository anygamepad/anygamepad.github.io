//! The Windows native providers (C5).
//!
//! - [`HidProvider`]: HID game controllers through `hid.dll`: the
//!   PlayStation and Switch Pro pads through their protocol drivers, any
//!   other pad through Windows' own report parser
//!   ([`CapsPad`](super::winhid::CapsPad)).
//! - [`XInputProvider`]: the pads XInput drives (Xbox 360, Xbox One and
//!   Series, and the many pads in XInput mode), which it has already
//!   normalized.
//!
//! Each pad belongs to one of them: the HID provider leaves out the HID
//! interfaces of XInput pads (see [`winhid`](super::winhid)).
//!
//! # Threads
//!
//! Neither provider needs a thread or a message loop of its own: the HID
//! provider reads with overlapped I/O, collected without waiting in
//! `poll`, and lists the HID interfaces again every
//! [`RESCAN_INTERVAL`] in `update`; XInput is polled. Both are `Send`.
//!
//! # Unsafe code
//!
//! `hid.dll`, `cfgmgr32.dll`, `kernel32.dll` and XInput are C APIs: every
//! call into them is `unsafe` in their bindings (`windows-sys`), and each
//! block says why it is sound.
#![allow(unsafe_code)]

mod hid;
mod xinput;

pub use hid::{HidProvider, RESCAN_INTERVAL};
pub use xinput::XInputProvider;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};

/// An owned Win32 handle (a file or an event), closed on drop.
#[derive(Debug)]
struct Handle(HANDLE);

impl Handle {
    /// Takes ownership of a handle a Win32 call returned; `None` for the
    /// null and invalid values these calls fail with.
    fn new(raw: HANDLE) -> Option<Self> {
        (!raw.is_null() && raw != INVALID_HANDLE_VALUE).then_some(Self(raw))
    }

    fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is valid (checked in `new`) and owned by this
        // value, so it is closed exactly once.
        unsafe { CloseHandle(self.0) };
    }
}

// SAFETY: a Win32 kernel object handle is not tied to the thread that
// opened it; any thread may use or close it.
unsafe impl Send for Handle {}

/// The calling thread's last Win32 error.
fn last_error() -> u32 {
    // SAFETY: reads a thread-local value; no preconditions.
    unsafe { GetLastError() }
}

/// A NUL-terminated UTF-16 copy of `text`, for wide-string parameters.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{Access, DeviceId, Provider, ProviderError, ProviderEvent};

    /// Checks every device a provider lists right after it starts: these
    /// tests run on CI's Windows runners, usually with no game controller,
    /// where they still call into `hid.dll`, `cfgmgr32.dll` and XInput.
    fn list(provider: &mut dyn Provider) {
        let mut events = Vec::new();
        provider.update(&mut events).unwrap();
        provider.update(&mut events).unwrap();
        for event in events {
            let ProviderEvent::Added(id) = event else {
                continue;
            };
            let info = provider.info(id).unwrap().clone();
            assert_eq!(info.identity.os, anygamepad_model::identity::Os::Windows);
            if provider.open(id, Access::ObserveOnly).is_ok() {
                let mut state = anygamepad_model::raw::RawState::for_layout(&info.layout);
                let _ = provider.poll(id, &mut state);
                provider.close(id);
            }
        }
    }

    #[test]
    fn hid_provider_starts() {
        let mut provider = HidProvider::new().unwrap();
        list(&mut provider);
        assert_eq!(
            provider.open(DeviceId(u64::MAX), Access::Shared),
            Err(ProviderError::UnknownDevice)
        );
    }

    #[test]
    fn xinput_provider_starts() {
        let mut provider = XInputProvider::new();
        list(&mut provider);
        assert_eq!(
            provider.open(DeviceId(u64::MAX), Access::Shared),
            Err(ProviderError::UnknownDevice)
        );
    }

    #[test]
    fn providers_are_send() {
        fn send<T: Send>() {}
        send::<HidProvider>();
        send::<XInputProvider>();
    }

    #[test]
    fn handles() {
        assert!(Handle::new(std::ptr::null_mut()).is_none());
        assert!(Handle::new(INVALID_HANDLE_VALUE).is_none());
        assert_eq!(wide("ab"), [0x61, 0x62, 0]);
    }
}
