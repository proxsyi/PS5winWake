# Changelog

All notable changes to this project are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versioning follows [Semantic Versioning](https://semver.org/).

## [1.1.0] - 2026-12-01

### Added
- `learn_ps5_target.exe` is now a double-click setup wizard (no console window): it asks manual vs. automatic, gives short on-screen instructions for whichever you pick, reports success or failure clearly, and offers Desktop/Start Menu shortcuts for `wake_ps5.exe` with a checkbox per option.
- `windows_gui`: small hand-built native dialogs (message boxes, a text-entry prompt, a checkbox prompt) using only `windows-sys`, no new GUI dependency.
- `windows_shortcuts`: Desktop/Start Menu `.lnk` creation via `WScript.Shell` (deliberate exception to "pure Rust" — `IShellLinkW`/`IPersistFile` aren't in the `windows-sys` bindings this crate uses, and hand-rolling the `.lnk` binary format is a correctness risk not worth taking for this).
- `BdAddr::parse_human_notation` validation error now surfaces directly in the manual-entry dialog instead of only in test fixtures.

## [1.0.0] - 2026-12-01

First release.

### Added
- Core Bluetooth HCI protocol encoding/parsing (`bth_vendor_ioctl`, event parsing), hardware-independent and unit tested.
- Windows Bluetooth vendor-command IOCTL transport (`windows_bth_ioctl`), using `IOCTL_BTH_HCI_VENDOR_COMMAND` against `GUID_BTHPORT_DEVICE_INTERFACE`.
- DualSense-family USB HID pairing-report reader (`windows_hid`).
- Crash-safety guard (`windows_crash_guard`) restoring the original Bluetooth address on Ctrl+C, console close, logoff, or shutdown.
- `learn_ps5_target`: one-time discovery of the PS5's and controller's Bluetooth addresses, either by reading a USB-connected controller's pairing report or by manual entry with the controller's address auto-detected from Windows' paired-device list. Saves the result to `%APPDATA%\PS5Wake\target.cfg`.
- `wake_ps5`: spoofs the local Bluetooth radio to the paired controller's address, triggers an `AF_BTH` socket connection toward the PS5 to generate the underlying wake signal, then restores the original address — read live from the adapter, not hardcoded.
- Prebuilt Windows binaries attached to this release; no Rust toolchain required to use the program.

### Verified
- MediaTek `0xFC1A` set-BD_ADDR vendor command confirmed working on real hardware (Command Complete, status 0x00).
- Successfully woke a real PS5 from Rest Mode; address fully restored and independently re-verified afterward.

### Documentation
- README leads with a plain-language "how it works" explanation and step-by-step usage (download a release or build from source); full technical investigation and sourcing moved to `docs/RESEARCH.md`.
- Clarified that the controller must be *most recently* wirelessly connected to the PS5 before the USB-read setup step — it remembers only one Bluetooth host at a time, so a more recent connection to another device silently overwrites what gets read.
