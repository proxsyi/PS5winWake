//! Enables a named Windows privilege (e.g. `SeLoadDriverPrivilege`) in the
//! current process's token.
//!
//! Administrator tokens normally hold most privileges *disabled by
//! default* — present in the token, but requiring an explicit
//! `AdjustTokenPrivileges` call before an API that checks for them (like
//! the raw Bluetooth vendor IOCTL this project uses) will actually use
//! them. Running as Administrator alone is not enough; this must be
//! called too, and the process must already be elevated for the
//! privilege to be present at all.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Enables `privilege_name` (e.g. `"SeLoadDriverPrivilege"`) in the current
/// process's token. Returns an error if the privilege isn't present in the
/// token at all (most commonly: the process isn't running elevated) or if
/// enabling it is otherwise refused.
pub fn enable_privilege(privilege_name: &str) -> Result<(), String> {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return Err(format!("OpenProcessToken failed: {}", GetLastError()));
        }

        let wide_name = to_wide(privilege_name);
        let mut luid = std::mem::zeroed();
        if LookupPrivilegeValueW(null_mut(), wide_name.as_ptr(), &mut luid) == 0 {
            let error = GetLastError();
            CloseHandle(token);
            return Err(format!(
                "LookupPrivilegeValueW({privilege_name}) failed: {error}"
            ));
        }

        let privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        let ok = AdjustTokenPrivileges(token, 0, &privileges, 0, null_mut(), null_mut());
        let adjust_error = GetLastError();
        CloseHandle(token);
        if ok == 0 {
            return Err(format!("AdjustTokenPrivileges failed: {adjust_error}"));
        }
        // AdjustTokenPrivileges can report success while silently not
        // enabling anything if the privilege wasn't present in the token
        // (e.g. not running elevated); that case surfaces as
        // ERROR_NOT_ALL_ASSIGNED (1300) via GetLastError even on success.
        if adjust_error == 1300 {
            return Err(format!(
                "{privilege_name} is not held by this process (not running as Administrator?)"
            ));
        }
        Ok(())
    }
}
