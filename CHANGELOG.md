# Changelog

All notable changes to this project are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versioning follows [Semantic Versioning](https://semver.org/).

## [1.8.0] - 2026-12-27

### Added
- Wake runs now read the Windows Bluetooth radio power state first. If it is Off, temporarily enable Bluetooth, wait for the adapter, and restore Off after the wake transaction or an error. If it is already On, leave its power state untouched. A temporary, hidden WinRT helper serializes overlapping wake attempts and restores the radio when the wake process releases its pipe, even on unexpected parent exit. No driver, pairing, or other radio changes.
- `wake_ps5.exe --check-radio` performs the radio lifecycle and reads the adapter without sending a wake signal or writing its Bluetooth address. `--version` reports the release without touching the radio.

## [1.7.0] - 2026-12-01

### Added
- `uninstall.exe` now also checks for and fixes the one leftover state a hard-killed `wake_ps5.exe` run could leave behind: the Bluetooth "new device found" notification stuck suppressed (every other exit path, including Ctrl+C/console-close/logoff/shutdown, already restores it itself). Reading the setting needs no special rights; fixing it needs administrator rights this program doesn't otherwise require, so it attempts the fix either way and reports the limitation plainly (with the "Run as administrator" fix) rather than silently failing or claiming success it didn't achieve. `windows_notifications::fix_if_left_suppressed`. Verified on real hardware for all three outcomes: nothing stuck, stuck and fixed (elevated), stuck and correctly reported as unfixable (non-elevated).

## [1.6.0] - 2026-12-01

### Changed
- The Windows "new Bluetooth device found" notification is now suppressed automatically by `wake_ps5.exe` for the duration of each run, and restored to exactly its prior state (including "didn't exist at all", not just a different number) when the run ends — on every exit path, and best-effort on Ctrl+C/console-close/logoff/shutdown via its own crash-safety handler, mirroring the existing Bluetooth-address restore guard. This replaces the earlier README guidance of manually flipping the registry value yourself: the program now handles it per-run, so it's no longer a permanent system change at all. New `windows_notifications` module; only the one documented value (`AllowPromptedProximalConnections`) is touched. Verified on real hardware for both the "value existed" and "value was absent" prior states.
- `windows_crash_guard`'s Ctrl+C/shutdown handler now returns `FALSE` instead of `TRUE`, so a second independent crash-safety handler in the same process (the new notification guard) is guaranteed to also run regardless of which one Windows calls first.

## [1.5.0] - 2026-12-01

### Verified
- Full-shutdown wake confirmed working on real hardware, in addition to the previously-confirmed Rest Mode wake. Both power states are now proven.

### Added
- `docs/ADDING_CHIPSET_SUPPORT.md`: a guide for adding support for a Bluetooth chipset beyond the currently-supported MediaTek, covering where a new vendor command plugs into the code (`bth_vendor_ioctl.rs`, `HciBluetoothAddressControl::set_local_address`), the required test order (idempotent command → change-and-restore with live read-back → real wake → crash-safety), and PR requirements. Chosen over trying to implement every chipset ourselves, since we only have MediaTek hardware to verify against.
- README "Supported chipsets" compatibility table and a "Contributing chipset support" section linking the new guide.
- README note on the Windows "new Bluetooth device found" notification some users may see when the PS5 powers on, and the single, narrowly-scoped registry value (`AllowPromptedProximalConnections`) that controls just that notification.

## [1.4.0] - 2026-12-01

### Added
- `uninstall.exe`: a new double-click tool that removes everything PS5winWake ever wrote — the saved PS5 config under `%APPDATA%\PS5Wake\`, the Desktop/Start Menu shortcuts if created, and the program's own files (including itself) from whichever folder it's running in. No admin rights needed. Verified on real hardware: confirms every file and folder is actually gone afterward, not just that the delete calls were attempted.

### Fixed
- Self-deleting the running `.exe`: an initial `timeout /t N`-based delay silently failed with no delay at all when launched from a GUI-subsystem process (no console), causing the delete to race the parent's own file lock. Switched to a `ping`-based delay (no console requirement) inside a small temporary `.bat` helper file, rather than passing a complex quoted command string through `cmd /C` (cmd.exe's quoting rules for text following `/C` are easy to get subtly wrong with multiple embedded quoted paths).

## [1.3.0] - 2026-12-01

### Changed
- `wake_ps5.exe` no longer shows any dialog — it runs silently (confirmed working via a real double-click + UAC approval against real hardware). All UI lives in `learn_ps5_target.exe` only.
- Every `learn_ps5_target.exe` dialog is now dark-themed and centered: dark title bar (`DWMWA_USE_IMMERSIVE_DARK_MODE`), a dark charcoal background, a modern font (Segoe UI), and owner-drawn buttons with a blue accent on the primary action (red accent for errors). Verified by screenshot, including a fix for ClearType color-fringing on light text over a near-black background (switched to grayscale antialiasing).

## [1.2.0] - 2026-12-01

### Fixed
- `wake_ps5.exe` silently failed with `ERROR_PRIVILEGE_NOT_HELD` whenever it was actually double-clicked (or otherwise launched from an interactive desktop session) — the raw Bluetooth vendor IOCTL needs `SeLoadDriverPrivilege`, which is present but *disabled by default* even in an Administrator's token until a process explicitly enables it. This was invisible before because every working test in earlier development ran over SSH, whose session happens to start with all privileges already enabled. `wake_ps5.exe` now embeds a `requireAdministrator` manifest (so double-clicking it prompts for elevation) and explicitly enables the privilege via `AdjustTokenPrivileges` on startup. Verified against real hardware from the actual interactive-session code path this fixes.

### Changed
- Reworked every setup-wizard dialog to use plain, short text and buttons labelled with what they actually do (`Automatic (USB)` / `Manual entry`, `Continue`, `Save` / `Cancel`, `Create` / `Skip`) instead of generic Yes/No/OK. Verified by screenshot that no dialog text is clipped or overlapping.
- `wake_ps5.exe` now shows a result dialog (success or error) instead of only printing to a console window that closes itself before anyone can read it.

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
