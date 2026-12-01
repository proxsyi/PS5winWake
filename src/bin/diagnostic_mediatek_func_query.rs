//! Diagnostic Test 1b (non-mutating, verified vendor command): send
//! MediaTek's `btmtk_usb_func_query()` WMT query (vendor opcode `0xFC6F`,
//! "is Bluetooth function enabled") via `IOCTL_BTH_HCI_VENDOR_COMMAND` and
//! print whatever comes back.
//!
//! This exists because Test 1 (standard HCI Read BD_ADDR, opcode `0x1009`)
//! failed with ERROR_INVALID_PARAMETER (87) even after fixing a buffer-size
//! bug, suggesting the IOCTL may reject standard-range opcodes outright.
//! This command stays inside the vendor opcode range (`0xFC00`-`0xFFFF`)
//! and is a verified read-only query reproduced from the upstream Linux
//! `btmtk.c` driver, not a guess. It changes no state. It must not run
//! without explicit approval for the specific machine it targets.

#[cfg(windows)]
fn real_main() {
    use ps5wake_core::windows_bth_ioctl::BthRadioIoctlTransport;
    use ps5wake_core::{HciCommandTransport, encode_mediatek_function_query};

    match BthRadioIoctlTransport::resolve_device_path() {
        Ok(path) => println!("Resolved GUID_BTHPORT_DEVICE_INTERFACE path: {path}"),
        Err(error) => {
            println!("ERROR resolving device path: {error}");
            return;
        }
    }

    match BthRadioIoctlTransport::open() {
        Ok(mut transport) => {
            let command = encode_mediatek_function_query();
            println!("Sending HCI bytes: {command:02X?}");
            match transport.execute_command(&command) {
                Ok(response) => println!("OK response bytes: {response:02X?}"),
                Err(error) => println!("ERROR execute_command failed: {error:?}"),
            }
        }
        Err(error) => println!("ERROR opening GUID_BTHPORT_DEVICE_INTERFACE: {error}"),
    }
}

#[cfg(not(windows))]
fn real_main() {
    eprintln!(
        "diagnostic_mediatek_func_query only runs on Windows; this is a cross-compile check only."
    );
}

fn main() {
    real_main();
}
