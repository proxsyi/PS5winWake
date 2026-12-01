# PS5Wake

Rust-first, native Windows PS5 wake research project.

Current phase: protocol research, offline build/test work, and read-only TESTPC adapter identification. The PS5Wake program has not been run against hardware; no Bluetooth commands, address writes, or PS5 interaction occurred. Veyra integration remains unauthorized until user inspection and approval.

The core encodes HCI Create Connection and Create Connection Cancel commands, parses Command Status, Command Complete, and Connection Complete, and includes a pure attempt coordinator that gates timeout cancellation on a successful Create Connection Command Status, correlates both event streams, and distinguishes a Connection Complete during cancellation without claiming the cancel succeeded or the link remains active. Cancellation is confirmed only after a successful cancel Command Complete for the target and its matching Connection Complete with status 0x02; malformed, nonmatching, or error responses remain unconfirmed. The connection tracker lets caller-side wait logic identify the currently pending phase when its external deadline expires; this does not end the attempt, and late events remain trackable. Callers must resolve/cancel any in-flight procedure before restoring a temporary adapter address. It also provides synthetic DualSense pairing-report parsing, USB VID/PID classification for DualSense and Edge, and Windows-gated HID discovery plus a selected-device feature-report read path. HCI event parsing is based on the [Bluetooth Core Specification v7.0, Part E](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core_v7.0/out/en/host-controller-interface/host-controller-interface--hci--functional-specification.html) HCI event layouts. The discovery path uses `hidapi`'s Windows-native backend; enumeration may briefly open present HID interfaces with zero requested access to read metadata. The separate reader opens only the selected HID path with zero requested access, reads one feature report, and closes the handle. A hardware-independent address-override transaction verifies the temporary address by read-back before running the operation and verifies the original address after ordinary restoration; it attempts restoration even if setting the temporary address reports failure. During Rust panic unwinding it makes a best-effort restoration attempt if the operation or temporary setter panics. A panic in this fallback cannot be reported, and process termination or panic=abort remain unrecoverable. It is not connected to a Windows adapter. None of the HID paths have been run on user hardware. Host tests and Windows-target compile checks do not verify Windows runtime, physical report layout, adapter compatibility, address restoration on hardware, or PS5 wake.

## Windows API feasibility (research only)

The reviewed Microsoft documentation does not establish a generic, supported user-mode route for sending standard HCI Create Connection while safely changing and restoring a local radio address.[1][2][5]
Windows Bluetooth sockets document RFCOMM rather than a raw BR/EDR HCI interface.[1]
The documented Win32 Bluetooth API catalog includes radio-information and service APIs, but no generic local BD_ADDR setter.[2]
`BluetoothSetLocalServiceInfo` configures a service, is documented only for profile-driver developers, requires `SE_LOAD_DRIVER_NAME`, and its `btAddr` field identifies a remote device.[3][4]
This is a bounded finding about the reviewed API surface, not proof that no vendor-specific path exists.

`IOCTL_BTH_HCI_VENDOR_COMMAND` is documented for vendor-specific commands, requires `SE_LOAD_DRIVER_NAME`, and targets radios using manufacturer/LMP-version fields; it is not evidence of a portable standard-HCI transport.[5]
Microsoft's documented HCI opcode ranges reserve `0xFC00`–`0xFFFF` for vendor-defined commands, while `Create Connection` is the standard opcode `0x0405`; therefore the vendor-command IOCTL is not documented as a route to issue this standard command.[9][10]
`IOCTL_BTHX_WRITE_HCI` and Bluetooth Request Blocks are documented for profile-driver/kernel workflows, not ordinary applications.[6][7][23]

Decision: do not guess at vendor commands or treat driver interfaces as a general-purpose application API. Any candidate adapter route must be tied to its actual chipset/driver support and separately assessed for privileges, cancellation, and address restoration. Read-only TESTPC checks also queried Windows Bluetooth radio information: Bluetooth PnP listed the MediaTek adapter and DualSense Edge as present/OK, and `BluetoothFindFirstRadio`/`BluetoothGetRadioInfo` returned radio name TESTPC and manufacturer ID 70 (address redacted). The short-lived PowerShell process explicitly closed both returned handles. No HCI/vendor command was sent, local address changed, controller feature report read, or wake behavior tested. A separate passive HIDClass PnP query found no present DualSense HID-class collection, so the USB-only feature-report reader has not been runtime-tested on the currently enumerated controller.

## Candidate audit: MediaTek vendor-command helper (static evidence)

Read-only static analysis of TESTPC's installed `MTKBTSVC` executable found a helper string `btmtk_send_vendor_command_wakeup`; its code builds a `BTH_VENDOR_SPECIFIC_COMMAND` with manufacturer ID `0x0046`, HCI opcode `0xFD57`, and a 2-byte parameter, then calls `DeviceIoControl` with IOCTL value `0x410050`. The two parameter bytes are copied from a caller-derived register value whose origin was not traced.[5][11][12]

The name suggests an adapter-wakeup helper, but this is static code evidence only; no command was sent, and no radio response or effect was observed. This vendor-specific command is not the project's standard HCI `Create Connection` opcode `0x0405`, and it provides no evidence of a local-address setter.[9][10]

Do not reuse or guess at this command: Microsoft warns an unknown vendor opcode can be interpreted as a destructive operation, including a firmware update.[9]

The reviewed executable's hash, file offsets, extraction method, and analysis limits are recorded in the Notion PS5Wake activity log. The vendor binary is not included here.

A bounded read-only inventory of TESTPC's running `MTKBTFilterx64` driver identified `mtkbtfilterx.sys` in DriverStore (612,288 bytes; SHA-256 `8F979FA93C3EA011743BFC397075FA2C6A1A5D9506A5DAEA9151B9AF264FB967`; Authenticode `Valid`, Microsoft Windows Hardware Compatibility Publisher). A local string scan found HCI command labels including `Read BD_ADDR` and `Create Connection`; that is not proof of a reachable user-mode command path. The installed driver's full control flow was not decompiled because the configured REA analysis providers were unavailable.

The upstream Linux MediaTek driver sends HCI opcode `0xFC1A` with a six-byte public-address payload.[16]

A MediaTek-authored patch states that a Bluetooth reset or power cycle restores the original BD_ADDR.[17][18]

The patch wires this setter as `set_bdaddr` and marks setup non-persistent.[17][18]

This is evidence for supported MediaTek Linux devices, not proof of TESTPC's exact silicon/firmware behavior or a process-crash-safe Windows restore path; reset itself disrupts adapter operation.

A maintained third-party tool's chipset notes report empirical behavior for the same opcode on named MediaTek silicon (MT7921, MT7922, MT7925; manufacturer `0x0046`): the new address is reported active immediately with no HCI Reset required, and on one tested adapter (MT7921, USB `0e8d:223c`) the new address was reported to persist across a subsequent HCI Reset rather than reverting.[30]
This is a single third-party empirical report, not a PS5Wake-run test, but it directly conflicts with the earlier mailing-list claim that a Bluetooth reset or power cycle restores the original address.[17][18]
Treat the "reset restores the original" assumption as unconfirmed and chip-revision-dependent: a failed or skipped restoration write may not have a soft-reset fallback, so any future live transaction must treat the explicit restore command plus independent read-back as the only trusted recovery path, never a reset.
A related community project reports the PS5 checks the incoming page's source address against its paired-controller list before any authentication, which matches this project's existing assumption that only a controller-matching spoofed address (not an arbitrary newly paired device identity) is expected to wake the console; it also documents an unrelated Realtek-specific config-blob spoofing method that does not apply to TESTPC's MediaTek adapter.[31]

Microsoft documents `IOCTL_BTH_HCI_VENDOR_COMMAND` for vendor-specific commands, with a `BTH_VENDOR_SPECIFIC_COMMAND` request and HCI event output.[5][11]

Microsoft documents radio-interface enumeration through `GUID_BTHPORT_DEVICE_INTERFACE` and SetupDi/CreateFile; do not assume the `BluetoothFindFirstRadio` handle is interchangeable for this IOCTL.[19][20]

`BluetoothGetRadioInfo` reports the local radio address, but its documented contract does not promise a fresh controller-level read-back after a vendor command, so it cannot yet serve as independently verified address restoration.[21][22]

The upstream Linux stack defines standard HCI Read BD_ADDR (`0x1009`).[24]

PS5Wake now has a pure command encoder, a strict Command Complete/status/address parser, and an `HciBluetoothAddressControl` adapter that composes the MediaTek `0xFC1A` setter, raw-HCI address read-back, and verified restoration transaction.[10][17][24]

Mocked integration tests check command ordering and that a mismatched temporary-address read-back triggers restoration.

These additions are offline-only: no actual transport or TESTPC command exists.

The pinned BlueCaster source further specifies WinUSB commands as class/device control request 0 with zero value/index and events on interrupt IN; PS5Wake has not implemented that transport.[13]

## Windows Bluetooth API route audit

Microsoft documents `IOCTL_BTH_HCI_VENDOR_COMMAND` as a vendor-specific command interface requiring `SE_LOAD_DRIVER_NAME`; its documented contract does not establish that standard opcodes such as Read BD_ADDR (`0x1009`) or Create Connection (`0x0405`) are accepted.[5]

The documented user-mode Bluetooth socket path uses `AF_BTH`, `SOCK_STREAM`, and `BTHPROTO_RFCOMM`; it does not expose L2CAP sockets.[1]

Microsoft's documented outgoing L2CAP path requires a client profile driver to send `BRB_L2CA_OPEN_CHANNEL`, while the in-box `HidBth` component implements the HID profile over L2CAP/SDP.[27][28]

The `Bthxddi.h` interface exposes HCI read/write IOCTLs for the Bluetooth transport driver and identifies profile-driver use; the reviewed documentation provides no supported user-mode application route for PS5Wake to call them.[28][29]

Read-only inspection of TESTPC's `bthport.sys` confirms words `0x00410050, 9, 2, 1` at file offset `0x17c920` and `0x0041105c` at `0x17c930` (SHA-256 `6750A4EA8ACEC328EC615863CC1A10B5808BE0BEACBF8F9F329FA340DED38D62`). This table data does not identify a handler; no complete dispatch or opcode-validation trace was obtained. Acceptance of standard HCI opcodes through this path remains unverified.

Conclusion: no supported user-mode alternative to raw HCI for the required HID/L2CAP connection has been identified, and the documented vendor IOCTL is not a verified raw-HCI transport. Do not use either as a substitute for a proven adapter backend.

## Microsoft Bluetooth Test Platform route (not used)

Microsoft's documented BTP setup requires Secure Boot and BitLocker disabled and may require a reboot.[25] This violates the project's security and no-disruption constraints, so PS5Wake did not install or run BTP.

Microsoft describes BTVS as a live HCI trace viewer with analyzer integrations; that documentation does not establish a supported command path to the adapter.[26]

## Candidate audit: WinUSB takeover

BlueCaster is a relevant Windows USB-HCI precedent, but its setup replaces the adapter's Windows/manufacturer driver with WinUSB and requires administrator approval.[8]
Windows then stops using that adapter; if the built-in adapter is reassigned, Windows Bluetooth peripherals stop working until the original driver is restored.[8]
The guide uses an explicit Restore action or the interactive uninstaller; updates and silent uninstall retain WinUSB.[8]
It does not document process-exit or crash-triggered restoration.[8]
That persistent device-driver binding conflicts with PS5Wake's no-leftover-modification and recovery requirements, so this is not an acceptable default backend.[8]
A separate dongle might isolate peripheral disruption, but would not solve automatic rollback.[8]

A pinned source review of BlueCaster commit `0116027072fdb612362ef50ac106a05e58d04dc6` confirms its Rust transport uses WinUSB for USB-HCI: HCI commands go over the default control pipe, events over interrupt IN, and ACL over bulk pipes.[13] Its Windows helper changes a real device's interface GUID and binds `winusb.inf`; it requires administrator rights, may disconnect Bluetooth devices and switch off Windows Bluetooth, and can restart or reset the USB port. The helper offers an explicit restore path that reinstalls and verifies the recorded prior driver, but no automatic process-exit restoration.[14][15]

This is a concrete Windows HCI transport precedent, not proof that TESTPC's installed MediaTek adapter is compatible, that local-address override is supported, or that driver rebinding would preserve gameplay. Do not use it as a default backend or while the adapter is needed for active play without explicit consent and a verified recovery plan.
No adapter was changed or tested.

## Alternative transport investigation (2026-11-30/12-01)

Five specific alternatives were investigated to find a working path around the Windows HCI blocker, prioritizing evidence over further blind reverse-engineering.

**1. `WSALookupServiceBegin` with `LUP_FLUSHCACHE`.** This API operates at the SDP/service-discovery layer on top of the existing Microsoft Bluetooth stack; it flushes cached service records and re-queries a device, but Microsoft's own Bluetooth socket documentation places this above RFCOMM, not at the raw baseband/HCI layer already found insufficient for an address-spoofed page.[1][44] Verdict: does not bypass the blocker; ruled out.

**2. Why the vendor command might be rejected, and the vendor-command IOCTL itself.** The documented `BTH_VENDOR_SPECIFIC_COMMAND` structure gates delivery on manufacturer ID and a radio LMP-version floor, not on opcode range, and `BTH_COMMAND_HEADER` imposes no opcode-range restriction of its own.[32]
Computing `IOCTL_BTH_HCI_VENDOR_COMMAND` from the documented `CTL_CODE` formula, with device type `FILE_DEVICE_BLUETOOTH = 0x41`, yields `0x00410050`.[45]
That computed value exactly matches the IOCTL this project's prior static analysis found TESTPC's installed, signed, running `MTKBTSVC.exe` using to deliver its own vendor opcode to the controller.
This is new evidence, not just documentation: it shows this standard, documented, non-driver-installing IOCTL is demonstrably used in production against TESTPC's exact installed adapter and driver stack.
That is materially stronger support for attempting MediaTek's `0xFC1A` set-BD_ADDR vendor command through the same IOCTL than anything found before, since both commands share manufacturer ID `0x0046`.
A pure, offline encoder for this exact IOCTL input buffer was added with tests, including one asserting the computed constant against the statically observed value.[32]
This does not resolve the read-back gap.
`IOCTL_BTH_HCI_VENDOR_COMMAND` is documented only for vendor-range opcodes, and standard HCI Read BD_ADDR (`0x1009`) sits outside that range, so independent post-write verification through this same IOCTL remains unproven.
Only the vendor command's own Command Complete status is available as built-in confirmation of the write itself.
Verdict: reopened as the most credible lead, but still gated on the established safety boundary (verified setter plus reliable read-back and restoration) before any live attempt.

**3. UsbDk.** UsbDk is a mature, Red-Hat-maintained, production-signed Windows driver used by SPICE/virt-viewer for USB redirection.[37]
It offers genuinely crash-safe automatic restoration: it co-exists with the original device driver, and if its user-mode client terminates unexpectedly, the system reverts to the original driver immediately.[38]
`rusb`'s vendored build compiles libusb's UsbDk backend alongside its WinUSB backend.[34][39]
libusb exposes `LIBUSB_OPTION_USE_USBDK` as a runtime backend switch since version 1.0.22.[35]
However, libusb's own maintainers explicitly discourage UsbDk for stability reasons and recommend WinUSB instead.[33]
They also have an open proposal to deprecate and remove the UsbDk backend entirely.[36]
Verdict: technically wired and crash-safe by design, but rejected as unreliable by the library that implements it, so it does not meet this project's reliability/no-leftover-state bar. Ruled out.

**4. `rusb` and `bt-hci-usb`.** Both are legitimate, already-published Rust crates and correct "reuse existing implementation" candidates for a raw-USB-HCI transport if one is ever approved.
`bt-hci-usb` already implements the Bluetooth Core Specification Part B USB transport layer: control-endpoint commands, interrupt-IN events, and bulk ACL.[42]
That endpoint usage matches BlueCaster's and BTstack's independently confirmed implementations.[13][43]
Both require binding the adapter to WinUSB via Zadig on Windows, explicitly disabling native Windows Bluetooth for that adapter while bound, with no automatic crash-safe restoration documented — the same tradeoff already found with BlueCaster.[40]
Verdict: correct crate choice if WinUSB rebinding is ever explicitly approved; does not itself remove the rebinding/restoration tradeoff, so not adopted as a default.

**5. MediaTek QA-Tool.** MediaTek's official MT7920/MT7921/MT7925 Test-Mode Software ("QA-Tool"/"Combo-Tool") communicates with the chip by rebinding its USB interface to a vendor test driver via Device Manager, then downloading a Bluetooth patch/firmware blob and entering a factory "DUT" signaling test mode over UART HCI.[41] This is a firmware-patch-adjacent production/certification procedure, not a normal-operation transport, and both the manual driver rebind and the patch download conflict directly with this project's "no permanent driver or firmware modification" requirement. Verdict: not a viable or safe route; ruled out.

## Offline tests

```sh
cargo test
```

## Sources

[1] https://learn.microsoft.com/en-us/windows/win32/bluetooth/bluetooth-and-socket — Bluetooth and socket
[2] https://learn.microsoft.com/en-us/windows/win32/bluetooth/bluetooth-functions
[3] https://learn.microsoft.com/en-us/windows/win32/api/bluetoothapis/nf-bluetoothapis-bluetoothsetlocalserviceinfo
[4] https://learn.microsoft.com/en-us/windows/win32/api/bluetoothapis/ns-bluetoothapis-bluetooth_local_service_info_struct
[5] https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/bthioctl/ni-bthioctl-ioctl_bth_hci_vendor_command — IOCTL_BTH_HCI_VENDOR_COMMAND
[6] https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/bthxddi/ni-bthxddi-ioctl_bthx_write_hci
[7] https://learn.microsoft.com/en-us/windows-hardware/drivers/bluetooth/using-the-bluetooth-driver-stack
[8] https://github.com/SeiyaFunaokaJP/BlueCaster/blob/main/docs/setup.md
[9] https://learn.microsoft.com/en-us/windows-hardware/drivers/bluetooth/microsoft-defined-bluetooth-hci-commands-and-events — Microsoft-Defined Bluetooth HCI Commands and Events
[10] https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core_v7.0/out/en/host-controller-interface/host-controller-interface--hci--functional-specification.html — Bluetooth Core Specification v7.0 Part E
[11] https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/bthioctl/ns-bthioctl-_bth_vendor_specific_command — BTH_VENDOR_SPECIFIC_COMMAND structure
[12] https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Assigned_Numbers/out/en/index-en.html — Bluetooth SIG Assigned Numbers
[13] https://github.com/SeiyaFunaokaJP/BlueCaster/blob/0116027072fdb612362ef50ac106a05e58d04dc6/app/src/crates/hci-transport/src/usb.rs — BlueCaster pinned USB HCI transport source
[14] https://github.com/SeiyaFunaokaJP/BlueCaster/blob/0116027072fdb612362ef50ac106a05e58d04dc6/app/src/crates/win-sys/src/driver.rs — BlueCaster pinned Windows driver assignment source
[15] https://github.com/SeiyaFunaokaJP/BlueCaster/blob/0116027072fdb612362ef50ac106a05e58d04dc6/app/src/driver/src/main.rs — BlueCaster pinned driver-helper command and recovery source
[16] https://raw.githubusercontent.com/torvalds/linux/master/drivers/bluetooth/btmtk.c — Linux upstream MediaTek Bluetooth driver source
[17] https://lists.infradead.org/pipermail/linux-mediatek/2021-August/029036.html
[18] https://lists.infradead.org/pipermail/linux-mediatek/2021-August/029042.html
[19] https://learn.microsoft.com/en-us/windows-hardware/drivers/install/guid-bthport-device-interface
[20] https://learn.microsoft.com/en-us/windows/win32/bluetooth/bluetooth-and-wm-devicechange-messages
[21] https://learn.microsoft.com/en-us/windows/win32/api/bluetoothapis/nf-bluetoothapis-bluetoothgetradioinfo
[22] https://learn.microsoft.com/en-us/windows/win32/api/bluetoothapis/ns-bluetoothapis-bluetooth_radio_info
[23] https://learn.microsoft.com/en-us/windows-hardware/drivers/bluetooth/accepting-l2cap-connections-in-a-bluetooth-profile-driver
[24] https://github.com/torvalds/linux/blob/master/include/net/bluetooth/hci.h
[25] https://learn.microsoft.com/en-us/windows-hardware/drivers/bluetooth/testing-btp-setup-software — Microsoft Bluetooth Test Platform setup
[26] https://learn.microsoft.com/en-us/windows-hardware/drivers/bluetooth/testing-btp-tools-btvs — Microsoft BTVS tool
[27] https://learn.microsoft.com/en-us/windows-hardware/drivers/bluetooth/creating-a-l2cap-client-connection-to-a-remote-device — Creating a L2CAP client connection
[28] https://learn.microsoft.com/en-us/windows-hardware/drivers/bluetooth/bluetooth-driver-stack — Bluetooth driver stack
[29] https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/bthxddi — Bthxddi.h header
[30] https://github.com/FreeTHX/pywakepsx-on-bt/blob/main/pywakepsx_on_bt/strategies/README.md — MediaTek chipset spoofing notes (MT7921/MT7922/MT7925, opcode 0xFC1A, reset-persistence report)
[31] https://github.com/gamahacka/ps5-wake-bluetooth-linux — PS5 paired-controller source-address check and Realtek-specific spoofing method (not applicable to MediaTek)
[32] https://github.com/tpn/winsdk-10/blob/master/Include/10.0.10240.0/shared/bthioctl.h — bthioctl.h struct definitions (BTH_VENDOR_SPECIFIC_COMMAND, BTH_COMMAND_HEADER)
[33] https://github.com/libusb/libusb/wiki/Windows — libusb Windows backend guide (usbdk discouraged)
[34] https://github.com/libusb/libusb/blob/master/libusb/os/windows_common.c — libusb Windows backend init/option source
[35] https://libusb.sourceforge.io/api-1.0/group__libusb__lib.html — libusb_set_option / LIBUSB_OPTION_USE_USBDK documentation
[36] https://github.com/libusb/libusb/issues/987 — libusb maintainers on usbdk stability and planned deprecation
[37] https://github.com/daynix/UsbDk/blob/master/ARCHITECTURE — UsbDk architecture (filter driver, crash-safe co-existence)
[38] https://spice-space.org/download/windows/usbdk/UsbDk_at_a_Glance.pdf — UsbDk at a Glance (crash-safe restoration claim)
[39] https://raw.githubusercontent.com/a1ien/rusb/f4fc94e886d55969ea13c21ab0fc2ab5fa788ffc/libusb1-sys/build.rs — rusb vendored build compiling windows_usbdk.c and windows_winusb.c
[40] https://crates.io/crates/bt-hci-usb — bt-hci-usb crate (Windows WinUSB-via-Zadig requirement)
[41] https://manuals.plus/mediated/mt7920-test-mode-software-manual — MediaTek MT7920 Test-Mode Software (QA-Tool) user guide
[42] https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core_v7.0/out/en/host-controller-interface/usbtransport-layer-hci-usb--specification.html — Bluetooth Core Spec Part B, USB Transport Layer
[43] https://github.com/bluekitchen/btstack/blob/master/platform/libusb/hci_transport_h2_libusb.c — BTstack libusb HCI transport endpoint usage
[44] https://github.com/MicrosoftDocs/win32/blob/docs/desktop-src/Bluetooth/bluetooth-and-wsalookupservicebegin.md — WSALookupServiceBegin for Bluetooth service discovery
[45] https://raw.githubusercontent.com/tpn/winsdk-7/master/v7.1A/Include/WinIoCtl.h — WinIoCtl.h (FILE_DEVICE_BLUETOOTH, CTL_CODE macro)
