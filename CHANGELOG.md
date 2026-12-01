# Changelog

All notable changes to this project are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versioning follows [Semantic Versioning](https://semver.org/).

## [0.4.1] - 2026-12-01

### Fixed
- README: clarified that the controller must be *most recently* wirelessly connected to the PS5 before the USB-read setup step. The DualSense remembers only one Bluetooth host at a time, so a more recent connection to another device (e.g. the PC) silently overwrites what `learn_ps5_target` reads — confirmed by direct observation, not assumption.

## [0.4.0] - 2026-12-01

### Added
- First GitHub Release: prebuilt `learn_ps5_target.exe` and `wake_ps5.exe`, no Rust toolchain required to use the program.

### Changed
- README's manual-entry example replaced with an explicit placeholder (`YOUR_PS5_MAC_ADDRESS_HERE`) instead of a real-looking address, so it reads as "put your own address here," not a copy-pasteable value.
- README documents both ways to get the program: downloading the release or building from source.

## [0.3.0] - 2026-12-01

### Changed
- Project renamed to PS5winWake (repository and documentation; the Rust crate name is unchanged).
- README rewritten: leads with a plain-language "how it works" explanation and step-by-step usage, instead of the research log.
- Moved the full technical investigation and sourcing into `docs/RESEARCH.md`.

## [0.2.1] - 2026-12-01

### Changed
- Renamed the `wake_attempt` binary to `wake_ps5`.

## [0.2.0] - 2026-12-01

### Added
- `learn_ps5_target` binary: one-time discovery of the PS5's and controller's Bluetooth addresses, either by reading a USB-connected controller's pairing report or by manual entry with the controller's address auto-detected from Windows' paired-device list.
- Saved-target file format (`wake_config`) and Windows I/O wrapper (`windows_wake_config`), persisted to `%APPDATA%\PS5Wake\target.cfg`.
- `windows_bluetooth_radio`: live local-radio address read (`BluetoothGetRadioInfo`) and paired-device lookup by name (`BluetoothFindFirstDevice`).
- `BdAddr` human-notation parsing/formatting and `SOCKADDR_BTH` numeric conversion.

### Changed
- `wake_attempt` (now `wake_ps5`) no longer hardcodes any address: the PS5 and controller addresses come from the saved target, and the restore target is read live from the adapter every run.

## [0.1.0] - 2026-11-30

### Added
- Core Bluetooth HCI protocol encoding/parsing (`bth_vendor_ioctl`, event parsing), hardware-independent and unit tested.
- Windows Bluetooth vendor-command IOCTL transport (`windows_bth_ioctl`), using `IOCTL_BTH_HCI_VENDOR_COMMAND` against `GUID_BTHPORT_DEVICE_INTERFACE`.
- DualSense-family USB HID pairing-report reader (`windows_hid`).
- Crash-safety guard (`windows_crash_guard`) restoring the original Bluetooth address on Ctrl+C, console close, logoff, or shutdown.
- `wake_attempt` binary: spoofs the local radio to a paired controller's address, triggers an `AF_BTH` socket connection toward the PS5 to generate the underlying wake signal, then restores the original address.

### Verified
- MediaTek `0xFC1A` set-BD_ADDR vendor command confirmed working on real hardware (Command Complete, status 0x00).
- Successfully woke a real PS5 from Rest Mode; address fully restored and independently re-verified afterward.
