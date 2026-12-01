//! Desktop/Start Menu shortcut (`.lnk`) creation and known-folder lookup.
//!
//! `IShellLinkW`/`IPersistFile` (the proper COM way to build `.lnk` files)
//! are not present in the `windows-sys` bindings this crate depends on,
//! and hand-rolling the MS-SHLLINK binary format correctly is a real
//! correctness risk for a feature whose whole point is a smooth first
//! run. `WScript.Shell`'s `CreateShortcut` has shipped on every Windows
//! release since Windows 98 and is the same mechanism countless
//! installers rely on, so this deliberately shells out to PowerShell for
//! just this one operation rather than reimplementing it from scratch.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, SHGetKnownFolderPath};
use windows_sys::core::GUID;

/// Errors creating a shortcut or resolving a known folder.
#[derive(Debug)]
pub enum ShortcutError {
    KnownFolderLookupFailed(i32),
    PowerShellLaunchFailed(std::io::Error),
    PowerShellExitedWithError(std::process::ExitStatus),
}

impl std::fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::KnownFolderLookupFailed(hr) => {
                write!(f, "SHGetKnownFolderPath failed: {hr:#X}")
            }
            Self::PowerShellLaunchFailed(error) => write!(f, "couldn't launch powershell: {error}"),
            Self::PowerShellExitedWithError(status) => {
                write!(f, "powershell exited with {status}")
            }
        }
    }
}

impl std::error::Error for ShortcutError {}

fn known_folder(folder_id: &GUID) -> Result<PathBuf, ShortcutError> {
    unsafe {
        let mut path_ptr: *mut u16 = null_mut();
        let hr = SHGetKnownFolderPath(folder_id, 0, null_mut(), &mut path_ptr);
        if hr != 0 || path_ptr.is_null() {
            return Err(ShortcutError::KnownFolderLookupFailed(hr));
        }
        let len = (0..).take_while(|&i| *path_ptr.add(i) != 0).count();
        let slice = std::slice::from_raw_parts(path_ptr, len);
        let path = PathBuf::from(String::from_utf16_lossy(slice));
        CoTaskMemFree(path_ptr as *const c_void);
        Ok(path)
    }
}

/// The current user's Desktop folder.
pub fn desktop_dir() -> Result<PathBuf, ShortcutError> {
    known_folder(&FOLDERID_Desktop)
}

/// The current user's per-user Start Menu "Programs" folder (shortcuts
/// placed here show up in Start Menu search).
pub fn start_menu_dir() -> Result<PathBuf, ShortcutError> {
    known_folder(&FOLDERID_Programs)
}

fn powershell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Creates (or overwrites) a `.lnk` shortcut at `shortcut_path` pointing
/// at `target_exe`, launched with `working_dir` as its working directory.
pub fn create_shortcut(
    shortcut_path: &Path,
    target_exe: &Path,
    working_dir: &Path,
    description: &str,
) -> Result<(), ShortcutError> {
    let script = format!(
        "$shell = New-Object -ComObject WScript.Shell; \
         $shortcut = $shell.CreateShortcut({}); \
         $shortcut.TargetPath = {}; \
         $shortcut.WorkingDirectory = {}; \
         $shortcut.Description = {}; \
         $shortcut.Save()",
        powershell_quote(&shortcut_path.display().to_string()),
        powershell_quote(&target_exe.display().to_string()),
        powershell_quote(&working_dir.display().to_string()),
        powershell_quote(description),
    );

    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()
        .map_err(ShortcutError::PowerShellLaunchFailed)?;

    if !status.success() {
        return Err(ShortcutError::PowerShellExitedWithError(status));
    }
    Ok(())
}
