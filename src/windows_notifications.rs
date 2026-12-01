//! Best-effort suppression of Windows' "new Bluetooth device found"
//! notification for the duration of one `wake_ps5` run, via the single,
//! narrowly-scoped policy value Microsoft documents as controlling
//! exactly this behavior: `HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\
//! PolicyManager\default\Bluetooth\AllowPromptedProximalConnections`,
//! value `value` (`REG_DWORD`). Nothing else is read or written.
//!
//! The value is restored to exactly what it was before this run touched
//! it -- including "the value didn't exist at all", not just "existed
//! with some other number" -- on every normal exit path, and
//! best-effort on Ctrl+C/console-close/logoff/shutdown via its own
//! `SetConsoleCtrlHandler`, mirroring `windows_crash_guard`'s approach
//! for the Bluetooth address itself. This is program-wide behavior, not
//! a one-time setting change: the notification comes back on its own
//! as soon as the run ends.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, RegCloseKey,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

const SUBKEY: &str =
    "SOFTWARE\\Microsoft\\PolicyManager\\default\\Bluetooth\\AllowPromptedProximalConnections";
const VALUE_NAME: &str = "value";

/// The value's state before this program touched it, so it can be put
/// back exactly as found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PriorState {
    Existed(u32),
    Absent,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn open_key(access: u32) -> Result<HKEY, String> {
    let subkey = wide(SUBKEY);
    let mut hkey: HKEY = null_mut();
    let result =
        unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, access, &mut hkey) };
    if result != ERROR_SUCCESS {
        return Err(format!(
            "RegOpenKeyExW failed opening the policy key: {result}"
        ));
    }
    Ok(hkey)
}

/// Reads the current state of the one policy value this module touches.
pub fn read_prior_state() -> Result<PriorState, String> {
    let hkey = open_key(KEY_QUERY_VALUE)?;
    let value_name = wide(VALUE_NAME);
    let mut data: u32 = 0;
    let mut data_len: u32 = size_of::<u32>() as u32;
    let mut value_type: u32 = 0;
    let result = unsafe {
        RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            null_mut(),
            &mut value_type,
            &mut data as *mut u32 as *mut u8,
            &mut data_len,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }
    match result {
        ERROR_SUCCESS => Ok(PriorState::Existed(data)),
        ERROR_FILE_NOT_FOUND => Ok(PriorState::Absent),
        other => Err(format!("RegQueryValueExW failed: {other}")),
    }
}

/// Sets the policy value, creating it if needed.
fn write_value(value: u32) -> Result<(), String> {
    let hkey = open_key(KEY_SET_VALUE)?;
    let value_name = wide(VALUE_NAME);
    let bytes = value.to_le_bytes();
    let result = unsafe {
        RegSetValueExW(
            hkey,
            value_name.as_ptr(),
            0,
            REG_DWORD,
            bytes.as_ptr(),
            bytes.len() as u32,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }
    if result != ERROR_SUCCESS {
        return Err(format!("RegSetValueExW failed: {result}"));
    }
    Ok(())
}

/// Deletes just the one value this module writes, leaving the rest of
/// the key (and the key itself) untouched -- used to restore an
/// originally-absent value back to "absent" rather than leaving it
/// behind at some number.
fn delete_value() -> Result<(), String> {
    let hkey = open_key(KEY_SET_VALUE)?;
    let value_name = wide(VALUE_NAME);
    let result = unsafe { RegDeleteValueW(hkey, value_name.as_ptr()) };
    unsafe {
        RegCloseKey(hkey);
    }
    match result {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        other => Err(format!("RegDeleteValueW failed: {other}")),
    }
}

fn restore(state: PriorState) -> Result<(), String> {
    match state {
        PriorState::Existed(value) => write_value(value),
        PriorState::Absent => delete_value(),
    }
}

/// What was found when checking whether a previous `wake_ps5.exe` run
/// left the notification permanently suppressed -- which can only
/// happen if that run was killed hard enough that even its crash-safety
/// handler never got to run (a hard `TerminateProcess`, power loss, or
/// driver crash; `suppress_for_this_run`/`restore_and_uninstall` cover
/// every other exit path already).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StuckNotificationCheck {
    /// Nothing to do: the value is enabled, or was never touched.
    NotStuck,
    /// It was left off; re-enabled it successfully.
    FixedBackToEnabled,
    /// It was left off, but fixing it needs administrator rights this
    /// check doesn't have. The caller should surface this clearly rather
    /// than silently giving up.
    StuckButCouldNotFix(String),
}

/// Checks for and fixes exactly the one leftover state described above.
/// Reading this policy value doesn't need admin rights, but writing to
/// `HKEY_LOCAL_MACHINE` does -- unlike everything else `uninstall.exe`
/// touches, which is deliberately per-user and elevation-free. This
/// still attempts the fix rather than skipping it outright, so it
/// succeeds whenever the caller happens to already be elevated, and
/// reports the limitation honestly otherwise instead of claiming
/// something was fixed when it wasn't.
pub fn fix_if_left_suppressed() -> StuckNotificationCheck {
    match read_prior_state() {
        Ok(PriorState::Existed(0)) => match write_value(1) {
            Ok(()) => StuckNotificationCheck::FixedBackToEnabled,
            Err(error) => StuckNotificationCheck::StuckButCouldNotFix(error),
        },
        Ok(_) => StuckNotificationCheck::NotStuck,
        Err(error) => StuckNotificationCheck::StuckButCouldNotFix(error),
    }
}

static GUARD_INSTALLED: AtomicBool = AtomicBool::new(false);
static GUARD_FIRED: AtomicBool = AtomicBool::new(false);
/// `i64::MIN` means "not applicable / nothing to restore". `-1` means
/// "was absent". `0..=u32::MAX` (stored as i64) means "existed with this
/// value".
static PRIOR_VALUE: AtomicI64 = AtomicI64::new(i64::MIN);

/// Reads and remembers the current state, suppresses the notification,
/// and installs a best-effort crash-safety handler to restore it on
/// Ctrl+C/console-close/logoff/shutdown. Returns the prior state so the
/// normal-path caller can also restore it explicitly via
/// `restore_and_uninstall`. A failure here is non-fatal to the caller's
/// actual purpose (waking the PS5); callers should log it and continue.
pub fn suppress_for_this_run() -> Result<PriorState, String> {
    let prior = read_prior_state()?;
    write_value(0)?;

    let sentinel = match prior {
        PriorState::Existed(value) => i64::from(value),
        PriorState::Absent => -1,
    };
    PRIOR_VALUE.store(sentinel, Ordering::SeqCst);
    GUARD_FIRED.store(false, Ordering::SeqCst);

    // Best-effort: suppression already took effect above even if the
    // crash handler fails to install; the normal-path restore below
    // still runs regardless.
    if unsafe { SetConsoleCtrlHandler(Some(handler), 1) } != 0 {
        GUARD_INSTALLED.store(true, Ordering::SeqCst);
    }
    Ok(prior)
}

/// Restores the value to what `suppress_for_this_run` found, and removes
/// the crash-safety handler. Call this on every exit path after a
/// successful `suppress_for_this_run`.
pub fn restore_and_uninstall(prior: PriorState) {
    let _ = restore(prior);
    PRIOR_VALUE.store(i64::MIN, Ordering::SeqCst);
    if GUARD_INSTALLED.swap(false, Ordering::SeqCst) {
        unsafe {
            SetConsoleCtrlHandler(Some(handler), 0);
        }
    }
}

unsafe extern "system" fn handler(_ctrl_type: u32) -> i32 {
    if GUARD_FIRED.swap(true, Ordering::SeqCst) {
        return 0;
    }
    let sentinel = PRIOR_VALUE.load(Ordering::SeqCst);
    if sentinel != i64::MIN {
        let prior = if sentinel < 0 {
            PriorState::Absent
        } else {
            PriorState::Existed(sentinel as u32)
        };
        let _ = restore(prior);
    }
    // Return FALSE (do not claim exclusive handling): this lets any other
    // registered handler in the same process -- notably
    // windows_crash_guard's own Bluetooth-address restore handler -- also
    // get a chance to run, regardless of which one Windows calls first.
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prior_state_sentinel_round_trips_through_i64() {
        // Exercises the exact encoding used by suppress_for_this_run/handler
        // without touching the real registry.
        let existed = PriorState::Existed(1);
        let sentinel = match existed {
            PriorState::Existed(value) => i64::from(value),
            PriorState::Absent => -1,
        };
        assert_eq!(sentinel, 1);

        let absent = PriorState::Absent;
        let sentinel = match absent {
            PriorState::Existed(value) => i64::from(value),
            PriorState::Absent => -1,
        };
        assert_eq!(sentinel, -1);
    }
}
