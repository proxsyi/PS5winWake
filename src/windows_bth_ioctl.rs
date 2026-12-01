//! Windows transport for `HciCommandTransport` over `IOCTL_BTH_HCI_VENDOR_COMMAND`.
//!
//! This module performs real I/O against the local Bluetooth radio device
//! when built and run on Windows. It opens the radio's device interface
//! (`GUID_BTHPORT_DEVICE_INTERFACE`), sends one HCI command per call wrapped
//! in `BTH_VENDOR_SPECIFIC_COMMAND`, and returns the HCI event bytes from
//! the IOCTL's output buffer. It does not decide which HCI command to send;
//! callers compose it with `HciBluetoothAddressControl`.
//!
//! Nothing in this file runs unless a caller explicitly opens a transport
//! and issues a command through it. No binary in this crate does that
//! without an explicit, separately-approved invocation.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::Devices::Bluetooth::GUID_BTHPORT_DEVICE_INTERFACE;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
    SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces,
    SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::core::GUID;

use crate::{
    HciCommandTransport, IOCTL_BTH_HCI_VENDOR_COMMAND, VendorEventInfoTooShort,
    build_mediatek_set_bd_addr_vendor_command,
};

/// Errors opening the radio device or exchanging one vendor-wrapped command.
#[derive(Debug)]
pub enum BthRadioIoctlError {
    NoDeviceInterfaceFound,
    DeviceInterfaceDetail(u32),
    Open(u32),
    Ioctl(u32),
    OutputTooShort(VendorEventInfoTooShort),
}

impl std::fmt::Display for BthRadioIoctlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoDeviceInterfaceFound => {
                write!(f, "no GUID_BTHPORT_DEVICE_INTERFACE device interface found")
            }
            Self::DeviceInterfaceDetail(code) => {
                write!(f, "SetupDiGetDeviceInterfaceDetailW failed: {code}")
            }
            Self::Open(code) => write!(f, "CreateFileW failed: {code}"),
            Self::Ioctl(code) => write!(f, "DeviceIoControl failed: {code}"),
            Self::OutputTooShort(e) => write!(
                f,
                "IOCTL output buffer too short: got {} bytes, need at least {}",
                e.got, e.need
            ),
        }
    }
}

impl std::error::Error for BthRadioIoctlError {}

/// An open handle to the local Bluetooth radio's device interface, usable as
/// an `HciCommandTransport`. Closes the handle on drop.
pub struct BthRadioIoctlTransport {
    handle: HANDLE,
}

impl BthRadioIoctlTransport {
    /// Enumerates present `GUID_BTHPORT_DEVICE_INTERFACE` device interfaces
    /// and opens the first one found. This is the Microsoft-documented route
    /// (SetupDi + CreateFile), not the unverified `BluetoothFindFirstRadio`
    /// handle.
    pub fn open() -> Result<Self, BthRadioIoctlError> {
        let path = first_device_interface_path(&GUID_BTHPORT_DEVICE_INTERFACE)?;
        Self::open_path(&path)
    }

    /// Resolves the device path that `open()` would use, without opening
    /// it. Callers should print and sanity-check this before opening, so
    /// the exact device interface being touched is visible up front.
    pub fn resolve_device_path() -> Result<String, BthRadioIoctlError> {
        let path = first_device_interface_path(&GUID_BTHPORT_DEVICE_INTERFACE)?;
        Ok(String::from_utf16_lossy(
            &path[..path.len().saturating_sub(1)],
        ))
    }

    fn open_path(path: &[u16]) -> Result<Self, BthRadioIoctlError> {
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                0, // no read/write access requested; IOCTL access is separate
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null_mut(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(BthRadioIoctlError::Open(unsafe { GetLastError() }));
        }
        Ok(Self { handle })
    }
}

impl Drop for BthRadioIoctlTransport {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

impl HciCommandTransport for BthRadioIoctlTransport {
    type Error = BthRadioIoctlError;

    fn execute_command(&mut self, command: &[u8]) -> Result<Vec<u8>, Self::Error> {
        let input = build_mediatek_set_bd_addr_vendor_command(command);
        // 255 bytes covers the largest possible HCI event payload. Empirically
        // (self-write test against the test machine), the output buffer holds the raw HCI
        // event directly (e.g. 6 bytes for a Command Complete), not a
        // BTH_VENDOR_EVENT_INFO wrapper: that wrapper is documented for the
        // pattern-matched async vendor-event case, which this caller does not
        // use (MatchAnySinglePattern=false, no patterns).
        let mut output = vec![0u8; 255];
        let mut bytes_returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_BTH_HCI_VENDOR_COMMAND,
                input.as_ptr() as *const c_void,
                input.len() as u32,
                output.as_mut_ptr() as *mut c_void,
                output.len() as u32,
                &mut bytes_returned,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(BthRadioIoctlError::Ioctl(unsafe { GetLastError() }));
        }
        Ok(output[..bytes_returned as usize].to_vec())
    }
}

/// Finds the first present device interface path for `interface_guid` using
/// `SetupDiGetClassDevsW` + `SetupDiEnumDeviceInterfaces` +
/// `SetupDiGetDeviceInterfaceDetailW`, matching Microsoft's documented route
/// for `GUID_BTHPORT_DEVICE_INTERFACE`.
fn first_device_interface_path(interface_guid: &GUID) -> Result<Vec<u16>, BthRadioIoctlError> {
    unsafe {
        let device_info_set = SetupDiGetClassDevsW(
            interface_guid,
            std::ptr::null(),
            null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if device_info_set == -1isize {
            return Err(BthRadioIoctlError::NoDeviceInterfaceFound);
        }

        let mut interface_data = SP_DEVICE_INTERFACE_DATA {
            cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..std::mem::zeroed()
        };

        let found = SetupDiEnumDeviceInterfaces(
            device_info_set,
            null_mut(),
            interface_guid,
            0,
            &mut interface_data,
        );
        if found == 0 {
            SetupDiDestroyDeviceInfoList(device_info_set);
            return Err(BthRadioIoctlError::NoDeviceInterfaceFound);
        }

        let mut required_size: u32 = 0;
        SetupDiGetDeviceInterfaceDetailW(
            device_info_set,
            &interface_data,
            null_mut(),
            0,
            &mut required_size,
            null_mut(),
        );

        let mut buffer = vec![0u8; required_size as usize];
        let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;

        let ok = SetupDiGetDeviceInterfaceDetailW(
            device_info_set,
            &interface_data,
            detail,
            required_size,
            null_mut(),
            null_mut(),
        );
        let result = if ok == 0 {
            Err(BthRadioIoctlError::DeviceInterfaceDetail(GetLastError()))
        } else {
            Ok(wide_c_str_from_field(detail))
        };

        SetupDiDestroyDeviceInfoList(device_info_set);
        result
    }
}

/// Reads the NUL-terminated `DevicePath` field that follows `cbSize` in
/// `SP_DEVICE_INTERFACE_DETAIL_DATA_W`, as a `u16` slice `CreateFileW` can
/// consume directly.
unsafe fn wide_c_str_from_field(detail: *const SP_DEVICE_INTERFACE_DETAIL_DATA_W) -> Vec<u16> {
    unsafe {
        let path_ptr = (*detail).DevicePath.as_ptr();
        let mut len = 0usize;
        while *path_ptr.add(len) != 0 {
            len += 1;
        }
        let mut out = std::slice::from_raw_parts(path_ptr, len).to_vec();
        out.push(0);
        out
    }
}
