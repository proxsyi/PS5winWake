use std::{
    io,
    os::windows::io::{
        AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle, RawHandle,
    },
    ptr::null_mut,
};

use windows_sys::Win32::Devices::HumanInterfaceDevice::HidD_GetFeature;
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

use crate::{
    DUALSENSE_PAIRING_REPORT_LEN, DualSenseModel, FeatureReportReadError, PairingAddresses,
    classify_dualsense_usb_interface, fetch_dualsense_pairing_addresses,
};

/// A supported controller's HID path, copied from the discovery snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DualSenseUsbDevice {
    pub model: DualSenseModel,
    path: Vec<u16>,
}

/// Enumerate present USB DualSense-family HID interfaces with the Windows-native backend.
///
/// This function was not executed during offline testing. The `hidapi` backend
/// may briefly open present HID interfaces with zero requested access to query
/// metadata; this call sends no input, output, or feature reports. Do not call
/// it on user hardware until explicit device-access approval is given.
pub fn enumerate_dualsense_usb_devices() -> Result<Vec<DualSenseUsbDevice>, hidapi::HidError> {
    let api = hidapi::HidApi::new()?;
    let devices = api
        .device_list()
        .filter_map(|device| {
            let model = classify_dualsense_usb_interface(
                matches!(device.bus_type(), hidapi::BusType::Usb),
                device.vendor_id(),
                device.product_id(),
            )?;
            Some(DualSenseUsbDevice {
                model,
                path: device
                    .path()
                    .to_str()
                    .ok()?
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect(),
            })
        })
        .collect();
    Ok(devices)
}

/// Failures while opening a selected controller or reading its feature report.
#[derive(Debug)]
pub enum WindowsHidError {
    Open(io::Error),
    FeatureReport(FeatureReportReadError),
}

/// Open the selected controller briefly and read its pairing feature report.
///
/// This opens only the descriptor returned by `enumerate_dualsense_usb_devices`,
/// uses zero requested access, sends no output report, and closes the handle on
/// return. This function was compile-checked only and must not be called on user
/// hardware until explicit device-access approval is given.
pub fn read_dualsense_pairing_addresses(
    device: &DualSenseUsbDevice,
) -> Result<PairingAddresses, WindowsHidError> {
    // SAFETY: `path` is a valid, NUL-terminated UTF-16 path copied from HID
    // discovery; null security/template pointers request no special behavior.
    let raw_handle = unsafe {
        CreateFileW(
            device.path.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null_mut(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        )
    };
    if raw_handle == INVALID_HANDLE_VALUE {
        return Err(WindowsHidError::Open(io::Error::last_os_error()));
    }

    // SAFETY: `raw_handle` is a valid CreateFileW result and ownership is
    // transferred exactly once; OwnedHandle closes it when this function ends.
    let owned_handle = unsafe { OwnedHandle::from_raw_handle(raw_handle as RawHandle) };
    read_pairing_addresses_from_handle(owned_handle.as_handle())
        .map_err(WindowsHidError::FeatureReport)
}

fn read_pairing_addresses_from_handle(
    handle: BorrowedHandle<'_>,
) -> Result<PairingAddresses, FeatureReportReadError> {
    fetch_dualsense_pairing_addresses(|report| {
        // SAFETY: the borrowed handle remains valid for this synchronous call;
        // the buffer is initialized, writable, and exactly the expected size.
        let success = unsafe {
            HidD_GetFeature(
                handle.as_raw_handle() as HANDLE,
                report.as_mut_ptr().cast(),
                DUALSENSE_PAIRING_REPORT_LEN as u32,
            )
        };
        success.then_some(DUALSENSE_PAIRING_REPORT_LEN)
    })
}
