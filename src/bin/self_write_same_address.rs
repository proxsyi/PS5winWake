//! Approved self-write test: send MediaTek's 0xFC1A set-BD_ADDR vendor
//! command with the SAME address the adapter already reports
//! (00:11:22:33:44:55, HCI octet order; independently cross-validated
//! against BluetoothGetRadioInfo and Get-NetAdapter's MAC). This is a
//! self-write, not a spoof: if it succeeds nothing observably changes; if
//! it fails nothing changes either. Prints the raw HCI response bytes, not
//! just success/failure, and does not assume a timeout means no effect:
//! it also re-reads BluetoothGetRadioInfo-equivalent state is left to the
//! caller to re-check externally after this runs.
//!
//! Approved for exactly this address only. Do not change ADDRESS_OCTETS
//! and run without separate approval.

#[cfg(windows)]
fn real_main() {
    use ps5wake_core::windows_bth_ioctl::BthRadioIoctlTransport;
    use ps5wake_core::{BdAddr, HciCommandTransport, encode_mediatek_set_bd_addr};

    // Current real address, confirmed via BluetoothGetRadioInfo and
    // Get-NetAdapter's MacAddress (55-44-33-22-11-00 reversed to HCI order).
    const ADDRESS_OCTETS: [u8; 6] = [0x1A, 0x04, 0x8F, 0x7B, 0x56, 0xDC];

    match BthRadioIoctlTransport::resolve_device_path() {
        Ok(path) => println!("Resolved GUID_BTHPORT_DEVICE_INTERFACE path: {path}"),
        Err(error) => {
            println!("ERROR resolving device path: {error}");
            return;
        }
    }

    match BthRadioIoctlTransport::open() {
        Ok(mut transport) => {
            let address = BdAddr::from_hci_octets(ADDRESS_OCTETS);
            let command = encode_mediatek_set_bd_addr(address);
            println!("Sending HCI bytes: {command:02X?}");
            match transport.execute_command(&command) {
                Ok(response) => {
                    println!("OK raw response bytes: {response:02X?}");
                    if response.len() >= 6 && response[0] == 0x0E {
                        println!(
                            "Decoded: event=CommandComplete param_len={} num_hci_packets={} opcode={:02X}{:02X} status={:02X}",
                            response[1], response[2], response[4], response[3], response[5]
                        );
                    } else {
                        println!(
                            "Response does not look like a standard Command Complete event; treat as unparsed raw data above."
                        );
                    }
                }
                Err(error) => println!("ERROR execute_command failed: {error:?}"),
            }
        }
        Err(error) => println!("ERROR opening GUID_BTHPORT_DEVICE_INTERFACE: {error}"),
    }
}

#[cfg(not(windows))]
fn real_main() {
    eprintln!("self_write_same_address only runs on Windows; this is a cross-compile check only.");
}

fn main() {
    real_main();
}
