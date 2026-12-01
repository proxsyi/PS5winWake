# Adding support for another Bluetooth chipset

PS5winWake currently works against one chipset family: MediaTek (manufacturer
ID `0x0046`, vendor opcode `0xFC1A` for setting the radio's BD_ADDR),
confirmed on real hardware (MT7961). Every other chipset (Intel, Realtek,
Broadcom, CSR, Qualcomm, and others) needs its own vendor command, and we
can't test hardware we don't own. If you have a different adapter and are
willing to find and verify its command, this is how to add it — and submit
it as a PR other people with the same chipset can use.

**Do not guess at a vendor opcode.** Every command this project sends is
sourced from a real, cited reference (the upstream Linux kernel's
`drivers/bluetooth/` driver for that chipset family, or an equivalently
concrete source) and independently verified by this project's own hardware
test before being trusted — see `docs/RESEARCH.md` for how the MediaTek
command was found and confirmed. An unverified or guessed vendor command is
explicitly called out by Microsoft's own IOCTL documentation as potentially
destructive (it can be interpreted as a firmware update). Follow the same
standard here.

## 1. Find your chipset's "set BD_ADDR" vendor command

Look in the Linux kernel's `drivers/bluetooth/` tree for your chipset
family's driver (e.g. `btintel.c` for Intel, `btrtl.c` for Realtek,
`btbcm.c` for Broadcom, `btqca.c` for Qualcomm). MediaTek's was found in
`btmtk.c` — see `src/bth_vendor_ioctl.rs`'s module doc comment and
`docs/RESEARCH.md` for exactly how that was located and cross-checked.
You need three things from it:

- The **manufacturer ID** Windows' `IOCTL_BTH_HCI_VENDOR_COMMAND` uses to
  route the command to your adapter (`BTH_VENDOR_SPECIFIC_COMMAND.ManufacturerId`
  — Microsoft documents that delivery is gated on this plus an LMP-version
  floor, not on HCI opcode range).
- The **HCI opcode** for that chipset's address-setter command (always in
  the vendor range `0xFC00`–`0xFFFF`; MediaTek's is `0xFC1A`).
- The **payload layout** — for MediaTek it's just the six address octets;
  other vendors may wrap it differently.

Cite the exact file/commit you got this from, the same way
`src/bth_vendor_ioctl.rs` and `docs/RESEARCH.md` cite theirs — your PR
should let someone else verify your sourcing without re-deriving it.

## 2. Wire it into the code

Two places currently hardcode MediaTek specifically; both need a second
case for your chipset:

- `src/bth_vendor_ioctl.rs`: add an `encode_<vendor>_set_bd_addr(address: BdAddr) -> Vec<u8>`
  function alongside `encode_mediatek_set_bd_addr`, mirroring its shape.
- `build_mediatek_set_bd_addr_vendor_command` bakes in `MEDIATEK_MANUFACTURER_ID`.
  Generalize it to take a `manufacturer_id: u32` parameter (or add a
  `build_<vendor>_set_bd_addr_vendor_command` sibling) rather than adding a
  third hardcoded constant — `BthVendorSpecificCommand` itself is already
  fully generic over manufacturer ID and opcode, only this one builder
  function narrows it.
- `HciBluetoothAddressControl::set_local_address` in `src/lib.rs` currently
  calls `encode_mediatek_set_bd_addr` unconditionally. This needs to become
  a dispatch keyed on the adapter's actual manufacturer ID (read via
  `BLUETOOTH_RADIO_INFO.manufacturer` in `BluetoothGetRadioInfo` —
  `src/windows_bluetooth_radio.rs`'s `read_local_radio_address` doesn't
  currently return that field, so extend it to) rather than a hardcoded
  single chipset. This is the actual "automatic chipset detection" piece
  the project still needs — if your PR adds the second chipset, this
  dispatch is the natural place to add it.

## 3. Test it — in this exact order, don't skip a step

This project only trusts hardware results it has verified itself, not
chipset documentation claims. Follow the same discipline for yours:

1. **Idempotent command test first.** Read the adapter's own current
   address (`BluetoothGetRadioInfo`), then send your new vendor command
   with that *same* address as the payload. Confirm a real Command
   Complete event with `status = 0x00`. This proves the manufacturer
   ID/opcode/payload format is accepted by your adapter and driver stack
   *before* risking any actual address change — it cannot break anything
   since the address doesn't change.
2. **Change-and-restore cycle with live read-back.** Use
   `run_with_temporary_local_address` (already chipset-generic in
   `src/lib.rs`) to set a test address, read it back and confirm it
   matches, then restore the original and read it back and confirm *that*
   matches too. Never trust a Command Complete status alone as proof the
   address actually changed or was actually restored — always re-read.
3. **Real PS5 wake test.** Confirm on your own hardware that the full
   `wake_ps5` flow actually wakes your PS5 from both Rest Mode and a full
   shutdown.
4. **Crash safety.** `windows_crash_guard.rs` is already chipset-generic;
   confirm it still restores your adapter's address correctly on Ctrl+C,
   console close, logoff, and shutdown — timing and driver behavior can
   differ enough between chipsets that this is worth re-checking, not
   assumed to carry over.

## 4. Submit the PR

Include:

- The chipset family, manufacturer ID, and exact adapter model(s) you
  tested against.
- The cited source for the vendor command (file + line/commit, as above).
- The actual Command Complete bytes from each test stage in step 3 — not
  just "it worked."
- Explicit confirmation that restoration was verified via live read-back,
  not just a successful-looking log line.
- Whether you tested a real PS5 wake from Rest Mode, full shutdown, or
  both.
- An update to this README's chipset support list with your new row.

Conventional commits, no AI-tool mentions in commit messages (It's okay to use ai just not advertise them in commit messages) — see this
repo's existing commit history for the expected style.
