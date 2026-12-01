//! Diagnostic Test 1 (non-mutating): read the local Bluetooth radio's
//! BD_ADDR by sending standard HCI Read BD_ADDR (0x1009) wrapped in
//! `IOCTL_BTH_HCI_VENDOR_COMMAND`, and print it alongside whatever
//! `BluetoothGetRadioInfo`-equivalent OS-reported value is already known.
//!
//! This binary sends exactly one command and performs no address write, no
//! restoration, and no connection attempt. It exists to answer: does this
//! IOCTL path work at all against the real adapter, and does it return a
//! value distinguishable from a cached one. It must not run without
//! explicit approval for the specific machine it targets.

#[cfg(windows)]
fn real_main() {
    use ps5wake_core::windows_bth_ioctl::BthRadioIoctlTransport;
    use ps5wake_core::{BluetoothAddressControl, HciBluetoothAddressControl};

    match BthRadioIoctlTransport::resolve_device_path() {
        Ok(path) => println!("Resolved GUID_BTHPORT_DEVICE_INTERFACE path: {path}"),
        Err(error) => {
            println!("ERROR resolving device path: {error}");
            return;
        }
    }

    match BthRadioIoctlTransport::open() {
        Ok(transport) => {
            let mut control = HciBluetoothAddressControl::new(transport);
            match control.read_local_address() {
                Ok(address) => println!("OK read_local_address = {address:?}"),
                Err(error) => println!("ERROR read_local_address failed: {error:?}"),
            }
        }
        Err(error) => println!("ERROR opening GUID_BTHPORT_DEVICE_INTERFACE: {error}"),
    }
}

#[cfg(not(windows))]
fn real_main() {
    eprintln!("diagnostic_read_bd_addr only runs on Windows; this is a cross-compile check only.");
}

fn main() {
    real_main();
}
