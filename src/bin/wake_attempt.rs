//! Mutating hardware action: temporarily spoof the local Bluetooth
//! radio's address to the saved controller's address (proven mechanism:
//! MediaTek 0xFC1A via IOCTL_BTH_HCI_VENDOR_COMMAND), attempt a plain
//! WinSock AF_BTH connect() to the saved PS5 address (Windows' own
//! Bluetooth stack issues the underlying HCI page for any outgoing
//! socket connect()), then restore the original address and report the
//! raw HCI response at every step.
//!
//! No addresses are hardcoded: the PS5 and controller addresses come
//! from the target learned once via `learn_ps5_target` (saved under
//! `%APPDATA%\PS5Wake\target.cfg`), and the restore target is read live
//! from the adapter itself via `BluetoothGetRadioInfo` every run, so it
//! can never go stale relative to a baked-in constant.
//!
//! A SetConsoleCtrlHandler guard is installed before the spoof so
//! Ctrl+C/console-close/logoff/shutdown also triggers the restore write.
//!
//! Requires separate approval per the project's standing rule: this
//! writes a real, different address, not a no-op self-write.

#[cfg(windows)]
fn real_main() {
    use std::mem::size_of;
    use std::ptr::null_mut;
    use std::time::{Duration, Instant};

    use ps5wake_core::windows_bluetooth_radio::read_local_radio_address;
    use ps5wake_core::windows_bth_ioctl::BthRadioIoctlTransport;
    use ps5wake_core::windows_crash_guard;
    use ps5wake_core::windows_wake_config::load_saved_target;
    use ps5wake_core::{BdAddr, HciCommandTransport, encode_mediatek_set_bd_addr};

    use windows_sys::Win32::Devices::Bluetooth::{AF_BTH, BTHPROTO_RFCOMM, SOCKADDR_BTH};
    use windows_sys::Win32::Networking::WinSock::{
        FD_SET, FIONBIO, SOCK_STREAM, SOCKET, SOCKET_ERROR, TIMEVAL, WSACleanup, WSADATA,
        WSAStartup, closesocket, connect, ioctlsocket, select, socket,
    };

    fn send_set_address(
        transport: &mut BthRadioIoctlTransport,
        address: BdAddr,
        label: &str,
    ) -> bool {
        let command = encode_mediatek_set_bd_addr(address);
        println!("[{label}] sending HCI bytes: {command:02X?}");
        match transport.execute_command(&command) {
            Ok(response) => {
                println!("[{label}] OK raw response: {response:02X?}");
                let success = response.len() >= 6 && response[0] == 0x0E && response[5] == 0x00;
                if !success {
                    println!("[{label}] WARNING: response does not indicate status=00 success");
                }
                success
            }
            Err(error) => {
                println!("[{label}] ERROR execute_command failed: {error:?}");
                false
            }
        }
    }

    println!("Loading saved target...");
    let target = match load_saved_target() {
        Ok(Some(target)) => target,
        Ok(None) => {
            println!(
                "ERROR: no saved target found. Run learn_ps5_target.exe once first (with the \
                 controller connected via USB, or with a manually supplied PS5 address)."
            );
            return;
        }
        Err(error) => {
            println!("ERROR loading saved target: {error}");
            return;
        }
    };
    println!(
        "Saved target: ps5={} controller={}",
        target.ps5_address, target.controller_address
    );

    println!("Reading the adapter's current real address (restore target)...");
    let original_address = match read_local_radio_address() {
        Ok(address) => {
            println!("Current real address: {address}");
            address
        }
        Err(error) => {
            println!("ERROR reading local radio address: {error}. Aborting before any mutation.");
            return;
        }
    };

    println!("Resolving device path...");
    let device_path = match BthRadioIoctlTransport::resolve_device_path() {
        Ok(path) => path,
        Err(error) => {
            println!("ERROR resolving device path: {error}");
            return;
        }
    };
    println!("Device path: {device_path}");

    let mut wsadata: WSADATA = unsafe { std::mem::zeroed() };
    let wsa_startup_result = unsafe { WSAStartup(0x0202, &mut wsadata) };
    if wsa_startup_result != 0 {
        println!("ERROR WSAStartup failed: {wsa_startup_result}. Aborting before any mutation.");
        return;
    }

    println!("Installing crash guard (restore target = current real address)...");
    if let Err(error) = windows_crash_guard::install(original_address) {
        println!("ERROR installing crash guard: {error}. Aborting before any mutation.");
        return;
    }
    println!("Crash guard installed.");

    let mut transport = match BthRadioIoctlTransport::open() {
        Ok(transport) => transport,
        Err(error) => {
            println!("ERROR opening device: {error}. Aborting before any mutation.");
            windows_crash_guard::uninstall();
            return;
        }
    };

    let set_ok = send_set_address(
        &mut transport,
        target.controller_address,
        "SET-TO-CONTROLLER",
    );
    if !set_ok {
        println!(
            "Spoof write did not report success; restoring original address now as a precaution."
        );
        send_set_address(&mut transport, original_address, "RESTORE-AFTER-FAILED-SET");
        windows_crash_guard::uninstall();
        return;
    }

    let ps5_bth_addr = target.ps5_address.to_bth_addr_value();
    println!("Attempting AF_BTH connect() to PS5 ({ps5_bth_addr:012X}) to trigger a page...");
    let connect_outcome = unsafe {
        let s: SOCKET = socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32);
        if s == usize::MAX {
            "ERROR: socket() failed".to_string()
        } else {
            let mut nonblocking: u32 = 1;
            ioctlsocket(s, FIONBIO, &mut nonblocking);

            let addr = SOCKADDR_BTH {
                addressFamily: AF_BTH,
                btAddr: ps5_bth_addr,
                serviceClassId: std::mem::zeroed(),
                port: 1,
            };
            let result = connect(
                s,
                &addr as *const SOCKADDR_BTH as *const _,
                size_of::<SOCKADDR_BTH>() as i32,
            );
            let outcome = if result == 0 {
                "connect() returned immediately (connected)".to_string()
            } else {
                // Expect WSAEWOULDBLOCK; wait briefly for the attempt to
                // resolve one way or the other via select().
                let mut write_fds: FD_SET = std::mem::zeroed();
                write_fds.fd_count = 1;
                write_fds.fd_array[0] = s;
                let mut except_fds: FD_SET = std::mem::zeroed();
                except_fds.fd_count = 1;
                except_fds.fd_array[0] = s;
                let timeout = TIMEVAL {
                    tv_sec: 6,
                    tv_usec: 0,
                };
                let deadline = Instant::now() + Duration::from_secs(7);
                let select_result =
                    select(0, null_mut(), &mut write_fds, &mut except_fds, &timeout);
                let elapsed = Instant::now().duration_since(deadline - Duration::from_secs(7));
                if select_result == SOCKET_ERROR {
                    format!("select() failed after {elapsed:?}")
                } else if select_result == 0 {
                    format!(
                        "timed out waiting for connect() outcome after {elapsed:?} (page should still have been sent)"
                    )
                } else if write_fds.fd_count > 0 {
                    format!("connect() succeeded after {elapsed:?}")
                } else {
                    format!(
                        "connect() failed/refused after {elapsed:?} (page should still have been sent)"
                    )
                }
            };
            let mut linger_buf: u32 = 0;
            let _ = ioctlsocket(s, FIONBIO, &mut linger_buf);
            closesocket(s);
            outcome
        }
    };
    println!("Connect attempt outcome: {connect_outcome}");

    println!("Restoring original address ({original_address}) now...");
    let restore_ok = send_set_address(&mut transport, original_address, "RESTORE");
    if !restore_ok {
        println!(
            "CRITICAL: restore write did not report success=00. Retrying once before giving up."
        );
        let retry_ok = send_set_address(&mut transport, original_address, "RESTORE-RETRY");
        if !retry_ok {
            println!(
                "CRITICAL: restore retry also failed. The adapter may still report the \
                 controller's address. Do not run wake attempts again until this is fixed."
            );
        }
    }

    windows_crash_guard::uninstall();
    println!("Crash guard uninstalled. Run complete.");

    unsafe {
        WSACleanup();
    }
}

#[cfg(not(windows))]
fn real_main() {
    eprintln!("wake_attempt only runs on Windows; this is a cross-compile check only.");
}

fn main() {
    real_main();
}
