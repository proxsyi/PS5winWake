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
//! A temporary radio-power session leaves Bluetooth On if it started On,
//! or restores Off after all wake cleanup if it was initially Off.
//! A SetConsoleCtrlHandler guard is installed before the spoof so
//! Ctrl+C/console-close/logoff/shutdown also triggers the restore write.
//!
//! Requires separate approval per the project's standing rule: this
//! writes a real, different address, not a no-op self-write.

#[cfg(windows)]
fn real_main() -> Result<(), String> {
    use ps5wake_core::windows_bluetooth_radio::read_local_radio_address;
    use ps5wake_core::windows_radio_power::RadioPowerSession;
    use ps5wake_core::windows_wake_config::load_saved_target;
    use std::{
        thread,
        time::{Duration, Instant},
    };

    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--version" {
        println!("PS5winWake {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let check_only = args.len() == 1 && args[0] == "--check-radio";
    if !args.is_empty() && !check_only {
        return Err("Usage: wake_ps5.exe [--check-radio | --version]".into());
    }

    // Validate prerequisites before changing radio power.
    let target = if check_only {
        None
    } else {
        println!("Loading saved target...");
        let saved = load_saved_target()
            .map_err(|error| format!("Couldn't load the saved PS5: {error}"))?
            .ok_or("No PS5 has been set up yet. Run learn_ps5_target.exe first.")?;
        println!("Enabling SeLoadDriverPrivilege (required for the vendor IOCTL)...");
        ps5wake_core::windows_privileges::enable_privilege("SeLoadDriverPrivilege").map_err(
            |error| {
                format!("Couldn't get the permission this needs: {error}. Run as administrator.")
            },
        )?;
        Some(saved)
    };
    let radio = RadioPowerSession::start()?;
    if radio.temporarily_enabled() {
        println!("Bluetooth was Off; enabled temporarily and will restore Off after cleanup.");
    } else {
        println!("Bluetooth was already On; leaving its power state unchanged.");
    }

    let operation = (|| {
        // Radio state can transition before the Win32 Bluetooth device is
        // enumerated. Only wait when this run actually had to turn it on.
        let deadline = Instant::now() + Duration::from_secs(5);
        let address = loop {
            match read_local_radio_address() {
                Ok(address) => break address,
                Err(_) if radio.temporarily_enabled() && Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(100));
                }
                Err(error) => {
                    return Err(format!(
                        "Couldn't read this PC's Bluetooth address; no wake signal was sent: {error}"
                    ));
                }
            }
        };
        if let Some(target) = target {
            run_wake(target, address)
        } else {
            println!("Radio check passed. No address write or wake signal sent.");
            Ok(())
        }
    })();
    let cleanup = radio.finish();
    match (operation, cleanup) {
        (Ok(()), Ok(())) => {
            println!("Bluetooth power cleanup confirmed.");
            Ok(())
        }
        (Err(error), Ok(())) => {
            println!("Bluetooth power cleanup confirmed.");
            Err(error)
        }
        (Ok(()), Err(error)) => Err(format!("Bluetooth cleanup could not be confirmed: {error}")),
        (Err(error), Err(cleanup)) => Err(format!(
            "{error}; Bluetooth cleanup could not be confirmed: {cleanup}"
        )),
    }
}

#[cfg(windows)]
fn run_wake(
    target: ps5wake_core::wake_config::SavedTarget,
    original_address: ps5wake_core::BdAddr,
) -> Result<(), String> {
    use std::mem::size_of;
    use std::ptr::null_mut;
    use std::time::{Duration, Instant};

    use ps5wake_core::windows_bth_ioctl::BthRadioIoctlTransport;
    use ps5wake_core::windows_crash_guard;
    use ps5wake_core::windows_notifications;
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

    println!(
        "Saved target: ps5={} controller={}",
        target.ps5_address, target.controller_address
    );
    println!("Current real address: {original_address}");
    println!("Resolving device path...");
    let device_path = BthRadioIoctlTransport::resolve_device_path().map_err(|error| {
        format!("Couldn't find a compatible Bluetooth adapter; no wake signal sent: {error}")
    })?;
    println!("Device path: {device_path}");

    let mut wsadata: WSADATA = unsafe { std::mem::zeroed() };
    let wsa_startup_result = unsafe { WSAStartup(0x0202, &mut wsadata) };
    if wsa_startup_result != 0 {
        return Err(format!(
            "Couldn't start networking; no wake signal sent (code {wsa_startup_result})."
        ));
    }

    println!("Suppressing the Windows \"new Bluetooth device found\" notification for this run...");
    let notification_prior = match windows_notifications::suppress_for_this_run() {
        Ok(prior) => {
            println!("Notification suppressed; will restore it when this run finishes.");
            Some(prior)
        }
        Err(error) => {
            println!("WARNING: couldn't suppress that notification, continuing anyway ({error}).");
            None
        }
    };

    println!("Installing crash guard (restore target = current real address)...");
    if let Err(error) = windows_crash_guard::install(original_address) {
        if let Some(prior) = notification_prior {
            windows_notifications::restore_and_uninstall(prior);
        }
        unsafe {
            WSACleanup();
        }
        return Err(format!(
            "Couldn't set up a safety net; no wake signal sent: {error}"
        ));
    }
    println!("Crash guard installed.");

    let mut transport = match BthRadioIoctlTransport::open() {
        Ok(transport) => transport,
        Err(error) => {
            windows_crash_guard::uninstall();
            if let Some(prior) = notification_prior {
                windows_notifications::restore_and_uninstall(prior);
            }
            unsafe {
                WSACleanup();
            }
            return Err(format!(
                "Couldn't open the Bluetooth adapter; no wake signal sent: {error}"
            ));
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
        let restore_ok =
            send_set_address(&mut transport, original_address, "RESTORE-AFTER-FAILED-SET");
        windows_crash_guard::uninstall();
        if let Some(prior) = notification_prior {
            windows_notifications::restore_and_uninstall(prior);
        }
        unsafe {
            WSACleanup();
        }
        return Err(if restore_ok {
            "Couldn't prepare the Bluetooth adapter; no wake signal was sent. The Bluetooth address restore reported success.".into()
        } else {
            "Couldn't prepare the Bluetooth adapter; no wake signal was sent, and the address restore could not be confirmed.".into()
        });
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
    let mut restore_ok = send_set_address(&mut transport, original_address, "RESTORE");
    if !restore_ok {
        println!(
            "CRITICAL: restore write did not report success=00. Retrying once before giving up."
        );
        restore_ok = send_set_address(&mut transport, original_address, "RESTORE-RETRY");
    }

    if !restore_ok {
        println!(
            "CRITICAL: restore write did not report success=00 even after a retry. \
             This PC's Bluetooth address may still be the controller's. Turn \
             Bluetooth off and back on, or restart this PC, before trying again."
        );
    }

    windows_crash_guard::uninstall();
    if let Some(prior) = notification_prior {
        windows_notifications::restore_and_uninstall(prior);
        println!("Notification setting restored.");
    }
    println!("Crash guard uninstalled. Run complete.");

    unsafe {
        WSACleanup();
    }
    if !restore_ok {
        return Err("Original Bluetooth address restore could not be confirmed.".into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn real_main() -> Result<(), String> {
    Err("wake_ps5 only runs on Windows; this is a cross-compile check only.".into())
}

fn main() -> std::process::ExitCode {
    match real_main() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ERROR: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
