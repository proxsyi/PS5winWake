//! Double-click-friendly setup wizard. Walks the user through learning
//! the PS5's and controller's Bluetooth addresses (via USB read or
//! manual entry), saves them, then offers to create Desktop/Start Menu
//! shortcuts for `wake_ps5.exe`. Pure dialogs — no console window.
//!
//! This is read-only / local-file-only: it never touches the Bluetooth
//! adapter's own address.

#![windows_subsystem = "windows"]

#[cfg(windows)]
fn real_main() {
    use ps5wake_core::wake_config::SavedTarget;
    use ps5wake_core::windows_gui::{message_box_error, message_box_info, prompt_choice};
    use ps5wake_core::windows_wake_config::save_target;

    const TITLE: &str = "PS5winWake Setup";

    let Some(choice) = prompt_choice(
        TITLE,
        "This saves your PS5's Bluetooth address once, so Wake PS5\n\
         can wake it later with no controller and no typing.\n\n\
         How do you want to give us the address?",
        &["Automatic (USB)", "Manual entry"],
    ) else {
        return;
    };

    let target = if choice == 0 {
        match run_usb_setup(TITLE) {
            Some(target) => target,
            None => return,
        }
    } else {
        match run_manual_setup(TITLE) {
            Some(target) => target,
            None => return,
        }
    };

    match save_target(&target) {
        Ok(path) => {
            message_box_info(
                "Setup complete",
                &format!(
                    "Saved!\n\nPS5 address: {}\nController address: {}\n\nSaved to: {}\n\n\
                     You can now run wake_ps5.exe any time to wake your PS5.",
                    target.ps5_address,
                    target.controller_address,
                    path.display()
                ),
            );
        }
        Err(error) => {
            message_box_error(
                "Setup failed",
                &format!("Learned the addresses, but couldn't save them: {error}"),
            );
            return;
        }
    }

    offer_shortcuts();

    fn run_manual_setup(title: &str) -> Option<SavedTarget> {
        use ps5wake_core::BdAddr;
        use ps5wake_core::windows_bluetooth_radio::find_paired_device_address_by_name;
        use ps5wake_core::windows_gui::{message_box_error, prompt_continue, prompt_text};

        prompt_continue(
            "Before you continue",
            "On your PS5, go to:\n\
             Settings > System > System Information\n\n\
             and note the Wi-Fi MAC address shown there.\n\
             You'll type it in on the next screen.",
            "Continue",
        );
        let address_text = prompt_text(
            "Enter your PS5's MAC address",
            "PS5 MAC address (format XX:XX:XX:XX:XX:XX):",
        )?;
        if address_text.trim().is_empty() {
            message_box_error("Cancelled", "Setup was cancelled. No changes were made.");
            return None;
        }
        let ps5_address = match BdAddr::parse_human_notation(address_text.trim()) {
            Ok(address) => address,
            Err(error) => {
                message_box_error(
                    title,
                    &format!(
                        "That doesn't look like a valid MAC address: {error}\n\n\
                         Expected format: XX:XX:XX:XX:XX:XX"
                    ),
                );
                return None;
            }
        };
        match find_paired_device_address_by_name("DualSense") {
            Ok(Some(controller_address)) => Some(SavedTarget {
                ps5_address,
                controller_address,
            }),
            Ok(None) => {
                message_box_error(
                    title,
                    "No paired DualSense controller was found in Windows' Bluetooth \
                     settings.\n\nConnect your controller to this PC via Bluetooth at \
                     least once, then try again.",
                );
                None
            }
            Err(error) => {
                message_box_error(
                    title,
                    &format!("Couldn't look up the paired controller: {error}"),
                );
                None
            }
        }
    }

    fn run_usb_setup(title: &str) -> Option<SavedTarget> {
        use ps5wake_core::windows_gui::{message_box_error, prompt_continue};
        use ps5wake_core::{enumerate_dualsense_usb_devices, read_dualsense_pairing_addresses};

        prompt_continue(
            "Before you continue",
            "1. Turn on your PS5.\n\
             2. On the controller, press the PS button to reconnect\n\
             \u{0020}\u{0020}\u{0020}it to the PS5 wirelessly. This must be the controller's\n\
             \u{0020}\u{0020}\u{0020}most recent Bluetooth connection.\n\
             3. Plug the controller into this PC with a USB cable.",
            "Continue",
        );
        let devices = match enumerate_dualsense_usb_devices() {
            Ok(devices) => devices,
            Err(error) => {
                message_box_error(
                    title,
                    &format!("Couldn't check for a USB controller: {error:?}"),
                );
                return None;
            }
        };
        if devices.is_empty() {
            message_box_error(
                title,
                "No DualSense-family controller was found connected via USB.\n\n\
                 Make sure it's plugged in with a USB cable, then run this program again.",
            );
            return None;
        }
        match read_dualsense_pairing_addresses(&devices[0]) {
            Ok(addresses) => Some(SavedTarget {
                ps5_address: addresses.console,
                controller_address: addresses.controller,
            }),
            Err(error) => {
                message_box_error(
                    title,
                    &format!("Couldn't read the controller's pairing info: {error:?}"),
                );
                None
            }
        }
    }

    fn offer_shortcuts() {
        use ps5wake_core::windows_gui::{message_box_info, prompt_checkboxes};
        use ps5wake_core::windows_shortcuts::{create_shortcut, desktop_dir, start_menu_dir};

        let Some(wake_exe) = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(|dir| dir.join("wake_ps5.exe")))
            .filter(|path| path.exists())
        else {
            return;
        };
        let Some(working_dir) = wake_exe.parent().map(|dir| dir.to_path_buf()) else {
            return;
        };

        let Some(choices) = prompt_checkboxes(
            "Create shortcuts?",
            &[
                "Desktop shortcut for Wake PS5",
                "Start Menu shortcut for Wake PS5",
            ],
        ) else {
            return;
        };

        let mut created = Vec::new();
        let mut failed = Vec::new();

        if choices.first().copied().unwrap_or(false) {
            match desktop_dir() {
                Ok(desktop) => {
                    let shortcut_path = desktop.join("Wake PS5.lnk");
                    match create_shortcut(&shortcut_path, &wake_exe, &working_dir, "Wake PS5") {
                        Ok(()) => created.push("Desktop".to_string()),
                        Err(error) => failed.push(format!("Desktop ({error})")),
                    }
                }
                Err(error) => failed.push(format!("Desktop ({error})")),
            }
        }
        if choices.get(1).copied().unwrap_or(false) {
            match start_menu_dir() {
                Ok(start_menu) => {
                    let shortcut_path = start_menu.join("Wake PS5.lnk");
                    match create_shortcut(&shortcut_path, &wake_exe, &working_dir, "Wake PS5") {
                        Ok(()) => created.push("Start Menu".to_string()),
                        Err(error) => failed.push(format!("Start Menu ({error})")),
                    }
                }
                Err(error) => failed.push(format!("Start Menu ({error})")),
            }
        }

        if created.is_empty() && failed.is_empty() {
            return;
        }
        let mut message = String::new();
        if !created.is_empty() {
            message.push_str(&format!("Created: {}\n", created.join(", ")));
        }
        if !failed.is_empty() {
            message.push_str(&format!("Failed: {}\n", failed.join(", ")));
        }
        message_box_info("Shortcuts", &message);
    }
}

#[cfg(not(windows))]
fn real_main() {
    eprintln!("learn_ps5_target only runs on Windows; this is a cross-compile check only.");
}

fn main() {
    real_main();
}
