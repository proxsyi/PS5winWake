//! Read-only diagnostic: enumerate present DualSense-family USB HID
//! devices and read the pairing-information feature report (report ID
//! 0x09), which contains the controller's own BD_ADDR and the BD_ADDR of
//! the console it is paired to. This sends no output report and changes
//! no state; it is a single HidD_GetFeature call per matched interface.

#[cfg(windows)]
fn real_main() {
    use ps5wake_core::{enumerate_dualsense_usb_devices, read_dualsense_pairing_addresses};

    let devices = match enumerate_dualsense_usb_devices() {
        Ok(devices) => devices,
        Err(error) => {
            println!("ERROR enumerate_dualsense_usb_devices failed: {error:?}");
            return;
        }
    };

    println!("Found {} DualSense-family USB interface(s)", devices.len());
    for device in &devices {
        println!("  model={:?}", device.model);
    }

    for device in &devices {
        match read_dualsense_pairing_addresses(device) {
            Ok(addresses) => {
                println!(
                    "OK model={:?} controller={:?} console={:?}",
                    device.model, addresses.controller, addresses.console
                );
            }
            Err(error) => {
                println!("model={:?} -> ERROR: {error:?}", device.model);
            }
        }
    }
}

#[cfg(not(windows))]
fn real_main() {
    eprintln!(
        "diagnostic_dualsense_pairing only runs on Windows; this is a cross-compile check only."
    );
}

fn main() {
    real_main();
}
