# PS5winWake — technical research log

This is the historical investigation that led to PS5winWake's current
design. It predates the working implementation and is kept for sourcing
and context, not as a description of current behavior — see
[`../README.md`](../README.md) for how the project actually works today.

Everything below reflects the state of knowledge at the time it was
written. Some conclusions here were later confirmed, some were
superseded by live hardware results. In particular: the Windows
transport blocker described in "Windows Bluetooth API route audit" was
resolved — `IOCTL_BTH_HCI_VENDOR_COMMAND` does dispatch MediaTek's
`0xFC1A` vendor command successfully on tested hardware (see git
history and `src/windows_bth_ioctl.rs`), and the actual PS5 wake signal
is triggered through a standard `AF_BTH` socket `connect()` rather than
a raw HCI Create Connection, sidestepping the standard-opcode rejection
described below.

## Windows API feasibility (research only)

The reviewed Microsoft documentation does not establish a generic, supported user-mode route for sending standard HCI Create Connection while safely changing and restoring a local radio address.[1][2][5]
Windows Bluetooth sockets document RFCOMM rather than a raw BR/EDR HCI interface.[1]
The documented Win32 Bluetooth API catalog includes radio-information and service APIs, but no generic local BD_ADDR setter.[2]
`BluetoothSetLocalServiceInfo` configures a service, is documented only for profile-driver developers, requires `SE_LOAD_DRIVER_NAME`, and its `btAddr` field identifies a remote device.[3][4]
This is a bounded finding about the reviewed API surface, not proof that no vendor-specific path exists.

`IOCTL_BTH_HCI_VENDOR_COMMAND` is documented for vendor-specific commands, requires `SE_LOAD_DRIVER_NAME`, and targets radios using manufacturer/LMP-version fields; it is not evidence of a portable standard-HCI transport.[5]
Microsoft's documented HCI opcode ranges reserve `0xFC00`–`0xFFFF` for vendor-defined commands, while `Create Connection` is the standard opcode `0x0405`; therefore the vendor-command IOCTL is not documented as a route to issue this standard command.[9][10]
`IOCTL_BTHX_WRITE_HCI` and Bluetooth Request Blocks are documented for profile-driver/kernel workflows, not ordinary applications.[6][7][23]

Decision: do not guess at vendor commands or treat driver interfaces as a general-purpose application API. Any candidate adapter route must be tied to its actual chipset/driver support and separately assessed for privileges, cancellation, and address restoration. Read-only checks also queried Windows Bluetooth radio information: Bluetooth PnP listed the MediaTek adapter and DualSense Edge as present/OK, and `BluetoothFindFirstRadio`/`BluetoothGetRadioInfo` returned the radio name and manufacturer ID. The short-lived PowerShell process explicitly closed both returned handles. No HCI/vendor command was sent, local address changed, controller feature report read, or wake behavior tested at this point in the investigation.

## Candidate audit: MediaTek vendor-command helper (static evidence)

Read-only static analysis of the test machine's installed `MTKBTSVC` executable found a helper string `btmtk_send_vendor_command_wakeup`; its code builds a `BTH_VENDOR_SPECIFIC_COMMAND` with manufacturer ID `0x0046`, HCI opcode `0xFD57`, and a 2-byte parameter, then calls `DeviceIoControl` with IOCTL value `0x410050`. The two parameter bytes are copied from a caller-derived register value whose origin was not traced.[5][11][12]

The name suggests an adapter-wakeup helper, but this is static code evidence only; no command was sent, and no radio response or effect was observed. This vendor-specific command is not the project's standard HCI `Create Connection` opcode `0x0405`, and it provides no evidence of a local-address setter.[9][10]

Do not reuse or guess at this command: Microsoft warns an unknown vendor opcode can be interpreted as a destructive operation, including a firmware update.[9]

A bounded read-only inventory of the test machine's running `MTKBTFilterx64` driver identified `mtkbtfilterx.sys` in DriverStore (612,288 bytes; SHA-256 `8F979FA93C3EA011743BFC397075FA2C6A1A5D9506A5DAEA9151B9AF264FB967`; Authenticode `Valid`, Microsoft Windows Hardware Compatibility Publisher). A local string scan found HCI command labels including `Read BD_ADDR` and `Create Connection`; that is not proof of a reachable user-mode command path. The installed driver's full control flow was not decompiled because the configured REA analysis providers were unavailable.

The upstream Linux MediaTek driver sends HCI opcode `0xFC1A` with a six-byte public-address payload.[16]

A MediaTek-authored patch states that a Bluetooth reset or power cycle restores the original BD_ADDR.[17][18]

The patch wires this setter as `set_bdaddr` and marks setup non-persistent.[17][18]

This is evidence for supported MediaTek Linux devices, not proof of the test machine's exact silicon/firmware behavior or a process-crash-safe Windows restore path; reset itself disrupts adapter operation.

A maintained third-party tool's chipset notes report empirical behavior for the same opcode on named MediaTek silicon (MT7921, MT7922, MT7925; manufacturer `0x0046`): the new address is reported active immediately with no HCI Reset required, and on one tested adapter (MT7921, USB `0e8d:223c`) the new address was reported to persist across a subsequent HCI Reset rather than reverting.[30]
This is a single third-party empirical report, not a PS5winWake-run test, but it directly conflicts with the earlier mailing-list claim that a Bluetooth reset or power cycle restores the original address.[17][18]
Treat the "reset restores the original" assumption as unconfirmed and chip-revision-dependent: a failed or skipped restoration write may not have a soft-reset fallback, so any live transaction must treat the explicit restore command plus independent read-back as the only trusted recovery path, never a reset. (This project's implementation does exactly that — see the "How it works" section in the README.)
A related community project reports the PS5 checks the incoming page's source address against its paired-controller list before any authentication, which matches this project's design assumption that only a controller-matching spoofed address (not an arbitrary newly paired device identity) is expected to wake the console; it also documents an unrelated Realtek-specific config-blob spoofing method that does not apply to the MediaTek adapter this project was built against.[31]

Microsoft documents `IOCTL_BTH_HCI_VENDOR_COMMAND` for vendor-specific commands, with a `BTH_VENDOR_SPECIFIC_COMMAND` request and HCI event output.[5][11]

Microsoft documents radio-interface enumeration through `GUID_BTHPORT_DEVICE_INTERFACE` and SetupDi/CreateFile; do not assume the `BluetoothFindFirstRadio` handle is interchangeable for this IOCTL.[19][20]

`BluetoothGetRadioInfo` reports the local radio address; this project's implementation uses it as the live restore-target read, confirmed accurate against the adapter's real address across multiple runs.[21][22]

The upstream Linux stack defines standard HCI Read BD_ADDR (`0x1009`).[24] This opcode was tested directly against the real IOCTL and rejected with `ERROR_INVALID_PARAMETER` — see "Windows Bluetooth API route audit" below; `BluetoothGetRadioInfo` was used instead.

The pinned BlueCaster source further specifies WinUSB commands as class/device control request 0 with zero value/index and events on interrupt IN; this project does not implement that transport.[13]

## Windows Bluetooth API route audit

Microsoft documents `IOCTL_BTH_HCI_VENDOR_COMMAND` as a vendor-specific command interface requiring `SE_LOAD_DRIVER_NAME`; its documented contract does not establish that standard opcodes such as Read BD_ADDR (`0x1009`) or Create Connection (`0x0405`) are accepted.[5] Live testing confirmed this: sending `0x1009` through this IOCTL returned `ERROR_INVALID_PARAMETER`, consistent with the IOCTL only accepting vendor-range opcodes (`0xFC00`–`0xFFFF`). MediaTek's `0xFC1A` (vendor range) was accepted and returned a real Command Complete with `status=0x00`.

The documented user-mode Bluetooth socket path uses `AF_BTH`, `SOCK_STREAM`, and `BTHPROTO_RFCOMM`; it does not expose L2CAP sockets.[1] This project uses exactly this socket path to trigger the actual wake signal: a `connect()` attempt toward the PS5's address causes Windows' own Bluetooth stack to issue the underlying HCI page/Create Connection using the adapter's currently configured address (the spoofed controller address), without PS5winWake needing to send a raw Create Connection itself.

Microsoft's documented outgoing L2CAP path requires a client profile driver to send `BRB_L2CA_OPEN_CHANNEL`, while the in-box `HidBth` component implements the HID profile over L2CAP/SDP.[27][28]

The `Bthxddi.h` interface exposes HCI read/write IOCTLs for the Bluetooth transport driver and identifies profile-driver use; the reviewed documentation provides no supported user-mode application route to call them directly.[28][29]

Read-only inspection of the test machine's `bthport.sys` confirmed words `0x00410050, 9, 2, 1` at file offset `0x17c920` and `0x0041105c` at `0x17c930` (SHA-256 `6750A4EA8ACEC328EC615863CC1A10B5808BE0BEACBF8F9F329FA340DED38D62`). This table data does not identify a handler; no complete dispatch or opcode-validation trace was obtained.

## Microsoft Bluetooth Test Platform route (not used)

Microsoft's documented BTP setup requires Secure Boot and BitLocker disabled and may require a reboot.[25] This violates the project's security and no-disruption constraints, so this route was not used.

Microsoft describes BTVS as a live HCI trace viewer with analyzer integrations; that documentation does not establish a supported command path to the adapter.[26]

## Candidate audit: WinUSB takeover (not used)

BlueCaster is a relevant Windows USB-HCI precedent, but its setup replaces the adapter's Windows/manufacturer driver with WinUSB and requires administrator approval.[8]
Windows then stops using that adapter; if the built-in adapter is reassigned, Windows Bluetooth peripherals stop working until the original driver is restored.[8]
The guide uses an explicit Restore action or the interactive uninstaller; updates and silent uninstall retain WinUSB.[8]
It does not document process-exit or crash-triggered restoration.[8]
That persistent device-driver binding conflicts with this project's no-leftover-modification and recovery requirements, so this is not an acceptable default backend.[8]
A separate dongle might isolate peripheral disruption, but would not solve automatic rollback.[8]

A pinned source review of BlueCaster commit `0116027072fdb612362ef50ac106a05e58d04dc6` confirms its Rust transport uses WinUSB for USB-HCI: HCI commands go over the default control pipe, events over interrupt IN, and ACL over bulk pipes.[13] Its Windows helper changes a real device's interface GUID and binds `winusb.inf`; it requires administrator rights, may disconnect Bluetooth devices and switch off Windows Bluetooth, and can restart or reset the USB port. The helper offers an explicit restore path that reinstalls and verifies the recorded prior driver, but no automatic process-exit restoration.[14][15]

This is a concrete Windows HCI transport precedent, not a route this project adopted — the socket-based approach described above avoided the need for driver rebinding entirely.

## Alternative transport investigation

Five specific alternatives were investigated to find a working path around the initial Windows HCI blocker, prioritizing evidence over further blind reverse-engineering.

**1. `WSALookupServiceBegin` with `LUP_FLUSHCACHE`.** This API operates at the SDP/service-discovery layer on top of the existing Microsoft Bluetooth stack; it flushes cached service records and re-queries a device, but Microsoft's own Bluetooth socket documentation places this above RFCOMM, not at the raw baseband/HCI layer. Verdict: does not bypass the blocker; ruled out.[1][44]

**2. The vendor-command IOCTL itself.** The documented `BTH_VENDOR_SPECIFIC_COMMAND` structure gates delivery on manufacturer ID and a radio LMP-version floor, not on opcode range, and `BTH_COMMAND_HEADER` imposes no opcode-range restriction of its own.[32]
Computing `IOCTL_BTH_HCI_VENDOR_COMMAND` from the documented `CTL_CODE` formula, with device type `FILE_DEVICE_BLUETOOTH = 0x41`, yields `0x00410050`.[45]
That computed value exactly matched the IOCTL found via prior static analysis of the test machine's installed, signed, running `MTKBTSVC.exe` delivering its own vendor opcode to the controller — strong evidence this standard, documented, non-driver-installing IOCTL is used in production against that exact adapter and driver stack. This became the adopted route: **confirmed** — MediaTek's `0xFC1A` set-BD_ADDR vendor command works through this exact IOCTL on real hardware.

**3. UsbDk.** UsbDk is a mature, Red-Hat-maintained, production-signed Windows driver used by SPICE/virt-viewer for USB redirection.[37]
It offers genuinely crash-safe automatic restoration, but libusb's own maintainers explicitly discourage it for stability reasons and have an open proposal to deprecate it entirely.[33][36]
Verdict: rejected as unreliable by the library that implements it. Ruled out; not used.

**4. `rusb` and `bt-hci-usb`.** Both are legitimate Rust crates implementing raw-USB-HCI transport, but both require binding the adapter to WinUSB via Zadig, disabling native Windows Bluetooth for that adapter while bound, with no automatic crash-safe restoration.[40][42]
Verdict: not adopted; the socket-based approach made this unnecessary.

**5. MediaTek QA-Tool.** MediaTek's official Test-Mode Software ("QA-Tool"/"Combo-Tool") communicates with the chip by rebinding its USB interface to a vendor test driver, then downloading a Bluetooth patch/firmware blob and entering a factory signaling mode.[41] This conflicts directly with "no permanent driver or firmware modification." Ruled out; not used.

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
