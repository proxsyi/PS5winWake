//! Double-click-friendly uninstaller. Removes everything PS5winWake ever
//! wrote: the saved target config under `%APPDATA%\PS5Wake\`, the Desktop
//! and Start Menu "Wake PS5" shortcuts if present, the program's own
//! files (including itself) from whichever folder it's running in, and
//! re-enables the Bluetooth "new device" notification if an earlier,
//! hard-killed `wake_ps5.exe` run left it suppressed.
//!
//! No admin elevation is required to run this and almost everything it
//! touches is per-user-writable (AppData, Desktop, Start Menu
//! "Programs", and whatever folder the user put the program in) -- the
//! one exception is the notification fix above, which needs admin
//! rights only if that specific leftover state is actually found; this
//! attempts it either way and reports plainly if it couldn't fix it
//! without elevation. Doesn't touch the Bluetooth adapter itself at all.

#![windows_subsystem = "windows"]

#[cfg(windows)]
fn real_main() {
    use std::path::{Path, PathBuf};

    use ps5wake_core::windows_gui::{message_box_info, prompt_choice};
    use ps5wake_core::windows_notifications::{self, StuckNotificationCheck};
    use ps5wake_core::windows_shortcuts::{desktop_dir, start_menu_dir};
    use ps5wake_core::windows_wake_config::default_config_path;

    const TITLE: &str = "Uninstall PS5winWake";

    let Some(choice) = prompt_choice(
        TITLE,
        "This removes PS5winWake from this PC:\n\n\
         - Deletes the saved PS5 setup, if any\n\
         - Removes the Desktop and Start Menu shortcuts, if any\n\
         - Re-enables the Bluetooth notification if a previous run left it off\n\
         - Deletes the program's files in this folder\n\n\
         This can't be undone. Continue?",
        &["Uninstall", "Cancel"],
    ) else {
        return;
    };
    if choice != 0 {
        return;
    }

    let mut removed: Vec<String> = Vec::new();
    let mut not_found: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();

    fn remove_file(
        label: &str,
        path: &Path,
        removed: &mut Vec<String>,
        not_found: &mut Vec<String>,
        failed: &mut Vec<String>,
    ) {
        if !path.exists() {
            not_found.push(label.to_string());
            return;
        }
        match std::fs::remove_file(path) {
            Ok(()) => removed.push(label.to_string()),
            Err(error) => failed.push(format!("{label} ({error})")),
        }
    }

    // Saved PS5 target.
    if let Ok(config_path) = default_config_path() {
        remove_file(
            "saved PS5 setup",
            &config_path,
            &mut removed,
            &mut not_found,
            &mut failed,
        );
        // Best-effort: drop the now-probably-empty PS5Wake folder too.
        if let Some(parent) = config_path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    } else {
        not_found.push("saved PS5 setup".to_string());
    }

    // Shortcuts.
    if let Ok(desktop) = desktop_dir() {
        remove_file(
            "Desktop shortcut",
            &desktop.join("Wake PS5.lnk"),
            &mut removed,
            &mut not_found,
            &mut failed,
        );
    }
    if let Ok(start_menu) = start_menu_dir() {
        remove_file(
            "Start Menu shortcut",
            &start_menu.join("Wake PS5.lnk"),
            &mut removed,
            &mut not_found,
            &mut failed,
        );
    }

    // The one leftover state a hard-killed wake_ps5.exe run could leave
    // behind (every other exit path, including Ctrl+C/console-close/
    // logoff/shutdown, already restores this itself -- see
    // windows_notifications). Reading needs no special rights; fixing it
    // needs admin rights this program doesn't otherwise require, so this
    // is attempted but may not succeed -- reported honestly either way.
    match windows_notifications::fix_if_left_suppressed() {
        StuckNotificationCheck::NotStuck => {}
        StuckNotificationCheck::FixedBackToEnabled => {
            removed.push("Bluetooth notification setting (was left off)".to_string());
        }
        StuckNotificationCheck::StuckButCouldNotFix(error) => {
            failed.push(format!(
                "Bluetooth notification setting is still off from an earlier \
                 interrupted run ({error}) -- right-click uninstall.exe and choose \
                 \"Run as administrator\" to fix it automatically"
            ));
        }
    }

    // The program's own files, wherever this copy of it is running from.
    let own_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|dir| dir.to_path_buf()));
    let self_path: Option<PathBuf> = std::env::current_exe().ok();

    if let Some(dir) = &own_dir {
        remove_file(
            "learn_ps5_target.exe",
            &dir.join("learn_ps5_target.exe"),
            &mut removed,
            &mut not_found,
            &mut failed,
        );
        remove_file(
            "wake_ps5.exe",
            &dir.join("wake_ps5.exe"),
            &mut removed,
            &mut not_found,
            &mut failed,
        );
        remove_file(
            "README.md",
            &dir.join("README.md"),
            &mut removed,
            &mut not_found,
            &mut failed,
        );
    }

    let mut summary = String::new();
    if !removed.is_empty() {
        summary.push_str(&format!("Removed: {}\n", removed.join(", ")));
    }
    if !not_found.is_empty() {
        summary.push_str(&format!("Already gone: {}\n", not_found.join(", ")));
    }
    if !failed.is_empty() {
        summary.push_str(&format!("Couldn't remove: {}\n", failed.join(", ")));
    }
    summary.push_str("\nThis window will close now.");

    message_box_info("Uninstall complete", &summary);

    // Finally, delete this program itself. A running .exe can't delete its
    // own file directly, so hand that off to a tiny, short-lived helper
    // script timed to run just after this one exits.
    if let Some(path) = self_path {
        schedule_self_delete(&path);
    }

    fn schedule_self_delete(path: &Path) {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        // A plain batch file on disk, rather than a one-line command
        // string passed through `cmd /C`, sidesteps cmd.exe's quirky
        // (and easy to get subtly wrong) quote-parsing rules for text
        // following /C when that text itself contains multiple quoted
        // paths.
        //
        // `timeout /t N` refuses to run without a real console (which a
        // GUI-subsystem parent doesn't have) and fails instantly with no
        // delay — `ping` has no such restriction and is the standard
        // trick for a short, console-free pause here. ~2 seconds, enough
        // for this process to fully exit and release its file lock.
        let bat_path = path.with_file_name("ps5wake_uninstall_helper.bat");
        let script = format!(
            "@echo off\r\nping -n 3 127.0.0.1 >nul\r\ndel /f /q \"{}\"\r\ndel /f /q \"%~f0\"\r\n",
            path.display()
        );
        if std::fs::write(&bat_path, script).is_err() {
            return;
        }
        let _ = std::process::Command::new("cmd")
            .args(["/C", &bat_path.display().to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

#[cfg(not(windows))]
fn real_main() {
    eprintln!("uninstall only runs on Windows; this is a cross-compile check only.");
}

fn main() {
    real_main();
}
