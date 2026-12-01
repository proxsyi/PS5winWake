//! Best-effort OS-level crash safety for temporary Bluetooth address
//! changes. Rust's `Drop`/panic unwinding does not run on `Ctrl+C`,
//! console close, logoff, or shutdown by default on Windows; this module
//! installs a `SetConsoleCtrlHandler` callback that fires the same raw
//! `IOCTL_BTH_HCI_VENDOR_COMMAND` restore write synchronously from the
//! handler thread before the OS is allowed to terminate the process.
//!
//! This is best-effort, not a guarantee: it cannot run on a hard kill
//! (`TerminateProcess`, power loss, driver crash) and Windows gives
//! `CTRL_CLOSE_EVENT`/`CTRL_SHUTDOWN_EVENT` handlers a limited window
//! (documented as up to 5 seconds, less for some events) to finish.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::IO::DeviceIoControl;

use crate::{BdAddr, build_mediatek_set_bd_addr_vendor_command, encode_mediatek_set_bd_addr};

use crate::IOCTL_BTH_HCI_VENDOR_COMMAND;
use crate::windows_bth_ioctl::BthRadioIoctlTransport;

static GUARD_HANDLE: AtomicUsize = AtomicUsize::new(0);
static GUARD_FIRED: AtomicBool = AtomicBool::new(false);
static mut RESTORE_COMMAND: [u8; 15] = [0; 15];
const RESTORE_COMMAND_LEN: usize = 15;

/// Installs the crash guard for `original_address` and opens its own
/// device handle (kept open for the lifetime of the process) so the
/// handler thread can act without touching the caller's own handle from
/// another thread. Call this before any temporary address write.
pub fn install(original_address: BdAddr) -> Result<(), String> {
    let path = BthRadioIoctlTransport::resolve_device_path().map_err(|e| e.to_string())?;
    // Re-open a dedicated handle for the guard thread's exclusive use.
    let mut wide_path: Vec<u16> = path.encode_utf16().collect();
    wide_path.push(0);
    let handle = unsafe {
        CreateFileW(
            wide_path.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null_mut(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    if handle as isize == -1 {
        return Err("CreateFileW failed opening guard handle".to_string());
    }

    let hci_command = encode_mediatek_set_bd_addr(original_address);
    let ioctl_buffer = build_mediatek_set_bd_addr_vendor_command(&hci_command);
    if ioctl_buffer.len() != RESTORE_COMMAND_LEN {
        return Err(format!(
            "unexpected vendor command buffer length {} (expected {RESTORE_COMMAND_LEN})",
            ioctl_buffer.len()
        ));
    }
    // SAFETY: single-writer before the handler is installed below; the
    // handler only reads this array afterward, never concurrently with
    // this write. Raw pointer avoids forming a reference to the static.
    unsafe {
        let command_ptr = std::ptr::addr_of_mut!(RESTORE_COMMAND) as *mut u8;
        std::ptr::copy_nonoverlapping(ioctl_buffer.as_ptr(), command_ptr, RESTORE_COMMAND_LEN);
    }

    GUARD_HANDLE.store(handle as usize, Ordering::SeqCst);

    let ok = unsafe { SetConsoleCtrlHandler(Some(handler), 1) };
    if ok == 0 {
        return Err("SetConsoleCtrlHandler failed".to_string());
    }
    Ok(())
}

/// Removes the handler and closes the guard's dedicated handle. Call this
/// after the temporary address has been restored through the normal path.
pub fn uninstall() {
    unsafe {
        SetConsoleCtrlHandler(Some(handler), 0);
    }
    let handle = GUARD_HANDLE.swap(0, Ordering::SeqCst);
    if handle != 0 {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(handle as HANDLE);
        }
    }
}

unsafe extern "system" fn handler(_ctrl_type: u32) -> i32 {
    // Only act once; a second signal while we're already restoring should
    // not re-enter and double-free the handle.
    if GUARD_FIRED.swap(true, Ordering::SeqCst) {
        return 1;
    }
    let handle = GUARD_HANDLE.load(Ordering::SeqCst);
    if handle != 0 {
        let mut bytes_returned: u32 = 0;
        // SAFETY: `handle` was opened by `install` and stays valid for the
        // guard's lifetime; RESTORE_COMMAND was fully written before this
        // handler could be registered. Raw pointers avoid creating a
        // shared reference to the mutable static.
        unsafe {
            let command_ptr = std::ptr::addr_of!(RESTORE_COMMAND) as *const u8;
            let mut output = [0u8; 16];
            DeviceIoControl(
                handle as HANDLE,
                IOCTL_BTH_HCI_VENDOR_COMMAND,
                command_ptr as *const c_void,
                RESTORE_COMMAND_LEN as u32,
                output.as_mut_ptr() as *mut c_void,
                output.len() as u32,
                &mut bytes_returned,
                null_mut(),
            );
        }
    }
    // Return FALSE (do not claim exclusive handling): this lets any other
    // registered handler in the same process -- notably
    // windows_notifications' own restore handler -- also get a chance to
    // run, regardless of which one Windows calls first. Our own restore
    // write above is already synchronous and complete by this point, so
    // there is nothing left to gain from blocking the rest of the chain.
    0
}
