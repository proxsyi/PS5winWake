//! One-time setup: discover and save the PS5's Bluetooth address (and
//! the paired controller's own address) so future wake attempts never
//! need the controller plugged in or a MAC address typed in again.
//!
//! Two modes:
//!   learn_ps5_target.exe
//!     Reads both addresses live from a DualSense-family controller
//!     connected via USB right now (must have been wirelessly paired to
//!     the target PS5 at least once already).
//!   learn_ps5_target.exe <PS5_BD_ADDR>
//!     Accepts the PS5's address manually (e.g. AA:BB:CC:DD:EE:FF) and
//!     auto-detects the controller's own address from Windows' existing
//!     Bluetooth pairing list (no USB needed for this path).
//!
//! This is read-only / local-file-only: it never touches the Bluetooth
//! adapter's own address.

#[cfg(windows)]
fn real_main() {
    use ps5wake_core::wake_config::SavedTarget;
    use ps5wake_core::windows_bluetooth_radio::find_paired_device_address_by_name;
    use ps5wake_core::windows_wake_config::save_target;
    use ps5wake_core::{BdAddr, enumerate_dualsense_usb_devices, read_dualsense_pairing_addresses};

    let args: Vec<String> = std::env::args().skip(1).collect();

    let target = if let Some(manual_ps5_address) = args.first() {
        println!("Manual mode: PS5 address = {manual_ps5_address}");
        let ps5_address = match BdAddr::parse_human_notation(manual_ps5_address) {
            Ok(address) => address,
            Err(error) => {
                println!("ERROR parsing PS5 address: {error}");
                return;
            }
        };
        println!("Looking up a paired DualSense controller's own address...");
        let controller_address = match find_paired_device_address_by_name("DualSense") {
            Ok(Some(address)) => {
                println!("Found paired controller: {address}");
                address
            }
            Ok(None) => {
                println!(
                    "ERROR: no paired Bluetooth device with 'DualSense' in its name was found. \
                     Pair the controller to this PC over Bluetooth at least once, or run this \
                     tool with the controller connected via USB instead (no argument)."
                );
                return;
            }
            Err(error) => {
                println!("ERROR looking up paired controller: {error}");
                return;
            }
        };
        SavedTarget {
            ps5_address,
            controller_address,
        }
    } else {
        println!("USB mode: reading pairing report from a connected DualSense controller...");
        let devices = match enumerate_dualsense_usb_devices() {
            Ok(devices) => devices,
            Err(error) => {
                println!("ERROR enumerate_dualsense_usb_devices failed: {error:?}");
                return;
            }
        };
        if devices.is_empty() {
            println!(
                "ERROR: no DualSense-family controller found connected via USB. Plug it in, or \
                 run this tool with a PS5 address argument instead (manual mode)."
            );
            return;
        }
        let device = &devices[0];
        println!("Found controller: model={:?}", device.model);
        match read_dualsense_pairing_addresses(device) {
            Ok(addresses) => {
                println!(
                    "Read controller={} console(ps5)={}",
                    addresses.controller, addresses.console
                );
                SavedTarget {
                    ps5_address: addresses.console,
                    controller_address: addresses.controller,
                }
            }
            Err(error) => {
                println!("ERROR reading pairing report: {error:?}");
                return;
            }
        }
    };

    match save_target(&target) {
        Ok(path) => println!(
            "Saved target to {}: ps5={} controller={}",
            path.display(),
            target.ps5_address,
            target.controller_address
        ),
        Err(error) => println!("ERROR saving target: {error}"),
    }
}

#[cfg(not(windows))]
fn real_main() {
    eprintln!("learn_ps5_target only runs on Windows; this is a cross-compile check only.");
}

fn main() {
    real_main();
}
