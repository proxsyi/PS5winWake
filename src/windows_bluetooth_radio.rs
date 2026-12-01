//! Windows Bluetooth API (`bluetoothapis.dll`) helpers: reading the local
//! adapter's own current address, and finding a paired device's address
//! by name, without needing a USB connection for either.

use std::ptr::null_mut;

use windows_sys::Win32::Devices::Bluetooth::{
    BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_FIND_RADIO_PARAMS,
    BLUETOOTH_RADIO_INFO, BluetoothFindDeviceClose, BluetoothFindFirstDevice,
    BluetoothFindFirstRadio, BluetoothFindNextDevice, BluetoothFindRadioClose,
    BluetoothGetRadioInfo,
};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};

use crate::BdAddr;

/// Errors from the Windows Bluetooth radio/device enumeration APIs.
#[derive(Debug)]
pub enum WindowsBluetoothRadioError {
    NoRadioFound,
    GetRadioInfoFailed(u32),
}

impl std::fmt::Display for WindowsBluetoothRadioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRadioFound => write!(f, "no local Bluetooth radio found"),
            Self::GetRadioInfoFailed(code) => write!(f, "BluetoothGetRadioInfo failed: {code}"),
        }
    }
}

impl std::error::Error for WindowsBluetoothRadioError {}

/// Reads the local Bluetooth adapter's own current address via
/// `BluetoothGetRadioInfo`. This is a read-only OS-level API call, not
/// the raw vendor IOCTL, and is the known-good restore target: it always
/// reflects whatever the adapter currently reports, so it can't go stale
/// relative to a hardcoded constant.
pub fn read_local_radio_address() -> Result<BdAddr, WindowsBluetoothRadioError> {
    let params = BLUETOOTH_FIND_RADIO_PARAMS {
        dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
    };
    let mut radio_handle: HANDLE = null_mut();
    let find_handle = unsafe { BluetoothFindFirstRadio(&params, &mut radio_handle) };
    if find_handle.is_null() {
        return Err(WindowsBluetoothRadioError::NoRadioFound);
    }

    let mut info: BLUETOOTH_RADIO_INFO = unsafe { std::mem::zeroed() };
    info.dwSize = size_of::<BLUETOOTH_RADIO_INFO>() as u32;
    let result = unsafe { BluetoothGetRadioInfo(radio_handle, &mut info) };

    unsafe {
        BluetoothFindRadioClose(find_handle);
        CloseHandle(radio_handle);
    }

    if result != 0 {
        return Err(WindowsBluetoothRadioError::GetRadioInfoFailed(result));
    }

    let octets = unsafe { info.address.Anonymous.rgBytes };
    Ok(BdAddr::from_hci_octets(octets))
}

/// Scans already-paired/remembered Bluetooth devices (no live inquiry,
/// no USB) for one whose name contains `name_substring` (case
/// insensitive), returning its address if found.
pub fn find_paired_device_address_by_name(
    name_substring: &str,
) -> Result<Option<BdAddr>, WindowsBluetoothRadioError> {
    let needle = name_substring.to_ascii_lowercase();

    let search_params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: 1,
        fReturnRemembered: 1,
        fReturnUnknown: 0,
        fReturnConnected: 1,
        fIssueInquiry: 0,
        cTimeoutMultiplier: 0,
        hRadio: null_mut(),
    };

    let mut device_info: BLUETOOTH_DEVICE_INFO = unsafe { std::mem::zeroed() };
    device_info.dwSize = size_of::<BLUETOOTH_DEVICE_INFO>() as u32;

    let find_handle = unsafe { BluetoothFindFirstDevice(&search_params, &mut device_info) };
    if find_handle.is_null() {
        // No paired devices at all is not an error condition for the
        // caller; it just means nothing matched.
        return Ok(None);
    }

    let mut found: Option<BdAddr> = None;
    loop {
        let name = String::from_utf16_lossy(
            &device_info.szName[..device_info
                .szName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(device_info.szName.len())],
        );
        if name.to_ascii_lowercase().contains(&needle) {
            let octets = unsafe { device_info.Address.Anonymous.rgBytes };
            found = Some(BdAddr::from_hci_octets(octets));
            break;
        }

        device_info = unsafe { std::mem::zeroed() };
        device_info.dwSize = size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
        let has_next = unsafe { BluetoothFindNextDevice(find_handle, &mut device_info) };
        if has_next == 0 {
            break;
        }
    }

    unsafe {
        BluetoothFindDeviceClose(find_handle);
    }

    Ok(found)
}
