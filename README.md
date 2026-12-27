# PS5winWake

**Wake a PS5 over Bluetooth from a Windows PC**

## How it works

A real PS5 controller wakes the console by signaling it over Bluetooth using the controller's own identity. PS5winWake borrows that trick: it temporarily tells your PC's Bluetooth adapter to use your paired controller's address, signals the PS5, then immediately switches back.

1. **Learn once** — read the PS5's and controller's Bluetooth addresses (via USB or manual entry) and save them locally.
2. **Spoof** — temporarily set the PC's Bluetooth radio address to match the paired controller's.
3. **Signal** — trigger a Bluetooth connection attempt toward the PS5; this is the actual wake signal.
4. **Restore** — immediately switch the radio address back to its real one, verified with a live read-back.

Every step reports the real hardware response instead of assuming success.

## Status

Proven on real hardware: successfully woke a PS5 from both Rest Mode and a full shutdown. Repeat-run reliability testing and support for chipsets beyond MediaTek are still in progress — see [Contributing chipset support](#contributing-chipset-support) if you'd like to add your own. The full technical investigation and sourcing that led here is in [`docs/RESEARCH.md`](docs/RESEARCH.md).

## Requirements

- Windows 10/11 with a Bluetooth adapter (see [Supported chipsets](#supported-chipsets) below)
- A DualSense or DualSense Edge controller that can be wirelessly connected to the target PS5 (needed for the one-time USB setup step — see Usage below)
- [Rust](https://rustup.rs) toolchain, if building from source

## Supported chipsets

| Chipset family | Manufacturer ID | Verified on | Status |
|---|---|---|---|
| MediaTek | `0x0046` | MT7961 | ✅ Confirmed — Rest Mode and full shutdown wake both verified on real hardware |

Every other chipset (Intel, Realtek, Broadcom, CSR, Qualcomm, and others) isn't implemented yet — we only have MediaTek hardware to test against. See [Contributing chipset support](#contributing-chipset-support) below if you have a different adapter and want to add it.

## Usage

### 1. Get the program

**Option A — download a release.** Grab the latest `.exe` files from the [Releases page](https://github.com/proxsyi/PS5winWake/releases) — no Rust toolchain needed.

**Option B — build from source.**

```sh
cargo build --release
```

This produces three executables in `target/release/`: `learn_ps5_target.exe`, `wake_ps5.exe`, and `uninstall.exe`.

### 2. Learn your PS5's address (one time only)

Double-click `learn_ps5_target.exe`. It walks you through everything with on-screen prompts:

1. Asks whether you want to type in the PS5's address manually or read it automatically from the controller over USB.
2. Gives you short step-by-step instructions for whichever you picked (what to check on the PS5/controller before continuing).
3. Runs it, and tells you clearly if something went wrong or if it worked.
4. Offers to create a Desktop and/or Start Menu shortcut for `wake_ps5.exe`, with a checkbox for each.

If you pick manual entry, you'll be prompted for the PS5's MAC (WiFi) address — see below for where to find it. If you pick automatic, reconnect the controller to the PS5 wirelessly first (press the PS button on the controller while the PS5 is on), so the PS5 is its *most recent* Bluetooth connection — the controller only remembers one host at a time, so if it's connected to something else (like this PC) more recently, that overwrites what it remembers and the read will give you the wrong address. Then plug the controller into the PC via USB.

**Where to find your PS5's MAC address:** on the PS5, go to **Settings → System → System Information**, and use the **Wi-Fi MAC**. One caveat: this isn't always the exact Bluetooth address — on the console this was tested against, the real Bluetooth address was the Wi-Fi MAC with the last byte +1 (common on combo Wi-Fi/Bluetooth chips, but not guaranteed on every PS5). If the wake doesn't work with the Wi-Fi MAC as-is, try +1 on the last byte, or just use the automatic USB method instead — it reads the exact address directly from the controller, no guessing.

Either way, both addresses are saved to `%APPDATA%\PS5Wake\target.cfg`. You only need to repeat this if you want to target a different PS5.

### 3. Wake it

Double-click `wake_ps5.exe`, or use the Desktop/Start Menu shortcut if you created one. Windows will ask you to approve running it as administrator — click yes. (It needs this to talk to the Bluetooth radio directly; it doesn't install anything or make any permanent change.)

No MAC address, no controller, no manual confirmation needed from this point on.

Bluetooth is enabled automatically if it was Off, then switched back Off after the wake transaction finishes or fails. If Bluetooth was already On, its power state is left alone. Windows PowerShell's built-in WinRT radio API is used by a temporary hidden helper; no additional installation or permanent process is needed.

For troubleshooting, run `wake_ps5.exe --check-radio` from an elevated terminal. It checks and restores the radio power state without sending a wake signal or changing its address.

Windows may show a "new Bluetooth device found" notification when the PS5 powers on. `wake_ps5.exe` suppresses that one specific notification automatically for the duration of each run, then restores it to exactly whatever it was before — no permanent setting change, nothing else touched.

## Uninstalling

Double-click `uninstall.exe`. It deletes the saved PS5 setup, removes the Desktop/Start Menu shortcuts if you created them, deletes the program's own files (including itself) from the folder it's running in, and checks for the one leftover state a hard-killed `wake_ps5.exe` run could leave behind — the Bluetooth notification stuck off. Fixing that specific leftover needs administrator rights; everything else doesn't. If it finds that stuck state without being run as admin, it tells you plainly and shows you how to fix it (right-click → Run as administrator) rather than failing silently.

## Safety

- Never leaves a permanent change: the adapter's address is restored immediately after every attempt, and the restore target is read live from the adapter itself rather than hardcoded.
- A crash-safety handler restores the original address on Ctrl+C, console close, logoff, or shutdown. It can't protect against a hard kill or power loss.
- The temporary radio helper restores Off after an ordinary or unexpected wake-process exit, after address and notification cleanup on ordinary exits. If both processes are terminated or the computer loses power, automatic restoration cannot be guaranteed.
- No drivers are installed or modified, and no existing Bluetooth pairings are touched.

## Project layout

```
build.rs                      embeds wake_ps5.exe's requireAdministrator manifest
src/
  lib.rs                      library entry point
  bth_vendor_ioctl.rs         MediaTek vendor command encoding (platform-independent)
  windows_bth_ioctl.rs        Windows Bluetooth IOCTL transport
  windows_bluetooth_radio.rs  BluetoothGetRadioInfo / paired-device lookup
  windows_radio_power.rs/.ps1 Temporary Bluetooth-only power session and restoration
  windows_hid.rs              DualSense USB HID pairing-report reader
  windows_crash_guard.rs      Ctrl+C / shutdown restore handler
  windows_gui.rs              dark-themed, centered native dialogs for the setup wizard
  windows_shortcuts.rs        Desktop/Start Menu .lnk shortcut creation
  windows_privileges.rs       enables SeLoadDriverPrivilege for the vendor IOCTL
  windows_notifications.rs    suppresses + restores the Bluetooth "new device" notification
  wake_config.rs              saved-target file format (platform-independent)
  windows_wake_config.rs      saved-target file I/O
  bin/learn_ps5_target.rs     one-time setup tool
  bin/wake_ps5.rs             the wake tool
  bin/uninstall.rs            removes everything the program wrote
tests/                        protocol and integration tests
docs/RESEARCH.md              full technical investigation and sourcing
```

## Testing

```sh
cargo test
```

## Packaging a release

```sh
scripts/package-release.sh
```

Builds `learn_ps5_target.exe`, `wake_ps5.exe`, and `uninstall.exe` from a clean `target/`, and zips them with this README. The shipped-binary list lives explicitly at the top of that script — update it there when adding a new user-facing tool under `src/bin/`.

## Contributing chipset support

This project only has MediaTek hardware to test against, so that's the only chipset family implemented so far. If you own a Bluetooth adapter from a different vendor (Intel, Realtek, Broadcom, CSR, Qualcomm, etc.) and are willing to find and verify its vendor command, [`docs/ADDING_CHIPSET_SUPPORT.md`](docs/ADDING_CHIPSET_SUPPORT.md) walks through exactly where that plugs into the code, how to test it safely in the right order, and what to include in your PR. Add your chipset to the [Supported chipsets](#supported-chipsets) table above once it's verified.

## License

[MIT](LICENSE)
