//! Pure, offline encoder for the Windows `IOCTL_BTH_HCI_VENDOR_COMMAND`
//! input buffer (`BTH_VENDOR_SPECIFIC_COMMAND`), as documented by Microsoft
//! in `bthioctl.h`. This module performs no I/O: it only builds the exact
//! byte buffer an application would pass as `lpInBuffer` to `DeviceIoControl`.
//!
//! `IOCTL_BTH_HCI_VENDOR_COMMAND` is computed here from the public
//! `CTL_CODE` macro rather than taken from a binding, because this legacy
//! `bthioctl.h` surface is not present in the `windows-sys` crate's
//! Win32-metadata-generated `Ioctl` module (only `FILE_DEVICE_BLUETOOTH`
//! is). The computed value is independently verified by a test against the
//! IOCTL value `0x00410050` found during this project's prior static
//! analysis of the test machine's installed `MTKBTSVC.exe` vendor-wakeup helper: that
//! helper issues this exact IOCTL to deliver its own vendor opcode, which
//! means the same IOCTL is demonstrably used, in production, against
//! the test machine's exact installed adapter and driver stack.

/// `FILE_DEVICE_BLUETOOTH` from `winioctl.h` (also present in `windows-sys`).
const FILE_DEVICE_BLUETOOTH: u32 = 0x41;
/// `METHOD_BUFFERED` from `winioctl.h`.
const METHOD_BUFFERED: u32 = 0;
/// `FILE_ANY_ACCESS` from `winioctl.h`.
const FILE_ANY_ACCESS: u32 = 0;
/// The vendor-command IOCTL's function code: `BTH_IOCTL_BASE + 0x14`, with
/// `BTH_IOCTL_BASE == 0` per `bthioctl.h`.
const BTH_HCI_VENDOR_COMMAND_FUNCTION: u32 = 0x14;

const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}

/// `IOCTL_BTH_HCI_VENDOR_COMMAND`, computed from the documented `CTL_CODE`
/// macro. See the module doc comment for how this was cross-checked.
pub const IOCTL_BTH_HCI_VENDOR_COMMAND: u32 = ctl_code(
    FILE_DEVICE_BLUETOOTH,
    BTH_HCI_VENDOR_COMMAND_FUNCTION,
    METHOD_BUFFERED,
    FILE_ANY_ACCESS,
);

/// Mirrors `BTH_COMMAND_HEADER` (`bthioctl.h`): a 2-byte little-endian HCI
/// opcode followed by a 1-byte total parameter length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BthCommandHeader {
    pub op_code: u16,
    pub total_parameter_length: u8,
}

impl BthCommandHeader {
    fn write_into(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.op_code.to_le_bytes());
        out.push(self.total_parameter_length);
    }
}

/// Mirrors `BTH_VENDOR_SPECIFIC_COMMAND` (`bthioctl.h`): the exact buffer
/// `IOCTL_BTH_HCI_VENDOR_COMMAND` expects as its input. Field order and
/// widths follow the documented structure:
/// `ManufacturerId: ULONG`, `LmpVersion: UCHAR`,
/// `MatchAnySinglePattern: BOOLEAN`, `HciHeader: BTH_COMMAND_HEADER`,
/// `Data: UCHAR[]`.
///
/// `LmpVersion` gates delivery: Microsoft documents that the command is
/// sent to the radio only if the radio's LMP version is greater than this
/// value, so `0` matches every real radio (LMP version is always >= 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BthVendorSpecificCommand {
    pub manufacturer_id: u32,
    pub lmp_version: u8,
    pub match_any_single_pattern: bool,
    pub hci_header: BthCommandHeader,
    pub data: Vec<u8>,
}

impl BthVendorSpecificCommand {
    /// Serializes this command into the exact byte layout
    /// `IOCTL_BTH_HCI_VENDOR_COMMAND` expects as its input buffer.
    ///
    /// `BTH_VENDOR_SPECIFIC_COMMAND` ends in `Data: UCHAR[1]` (a C
    /// flexible-array-member placeholder), so its documented minimum size
    /// includes one data byte even when `TotalParameterLength` is 0. A
    /// buffer shorter than that minimum is a buffer-size defect, not a
    /// vendor-opcode rejection; pad with a single trailing zero byte in
    /// that case so a genuinely zero-parameter HCI command (e.g. Read
    /// BD_ADDR) still meets the struct's minimum size. The driver uses
    /// `TotalParameterLength`, not the buffer length, to know how many
    /// bytes to forward, so this trailing pad byte does not change what is
    /// sent over HCI.
    pub fn to_ioctl_input_buffer(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + 1 + 1 + 3 + self.data.len().max(1));
        out.extend_from_slice(&self.manufacturer_id.to_le_bytes());
        out.push(self.lmp_version);
        out.push(u8::from(self.match_any_single_pattern));
        self.hci_header.write_into(&mut out);
        out.extend_from_slice(&self.data);
        if self.data.is_empty() {
            out.push(0); // satisfy BTH_VENDOR_SPECIFIC_COMMAND's Data[1] minimum
        }
        out
    }
}

/// MediaTek's Bluetooth manufacturer ID, as used by the upstream Linux
/// `btmtk` driver and by the test machine's installed `MTKBTSVC.exe` helper.
pub const MEDIATEK_MANUFACTURER_ID: u32 = 0x0046;

/// Builds the `IOCTL_BTH_HCI_VENDOR_COMMAND` input buffer that carries
/// MediaTek's `0xFC1A` set-BD_ADDR vendor HCI command as its payload.
/// `hci_command_bytes` must be the already-encoded HCI command (opcode +
/// length + six address octets), e.g. from `encode_mediatek_set_bd_addr`.
/// This performs no I/O; it only serializes the vendor-command wrapper.
pub fn build_mediatek_set_bd_addr_vendor_command(hci_command_bytes: &[u8]) -> Vec<u8> {
    debug_assert!(
        hci_command_bytes.len() >= 3,
        "HCI command must include at least opcode and length"
    );
    let op_code = u16::from_le_bytes([hci_command_bytes[0], hci_command_bytes[1]]);
    let total_parameter_length = hci_command_bytes[2];
    let data = hci_command_bytes[3..].to_vec();
    BthVendorSpecificCommand {
        manufacturer_id: MEDIATEK_MANUFACTURER_ID,
        lmp_version: 0,
        match_any_single_pattern: false,
        hci_header: BthCommandHeader {
            op_code,
            total_parameter_length,
        },
        data,
    }
    .to_ioctl_input_buffer()
}

/// Error parsing a `BTH_VENDOR_EVENT_INFO` output buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VendorEventInfoTooShort {
    pub got: usize,
    pub need: usize,
}

/// Parses `BTH_VENDOR_EVENT_INFO` (`BthAddress: BTH_ADDR` + `EventSize:
/// ULONG` + `EventInfo: UCHAR[]`) and returns just the HCI event bytes
/// (`EventInfo`, trimmed to the declared `EventSize`). This is what a
/// Windows `HciCommandTransport::execute_command` implementation must
/// return from `IOCTL_BTH_HCI_VENDOR_COMMAND`'s output buffer. Kept
/// platform-independent (pure byte parsing, no I/O) so it is exercised by
/// tests on every host, not only when cross-compiled for Windows.
pub fn parse_vendor_event_info(buffer: &[u8]) -> Result<Vec<u8>, VendorEventInfoTooShort> {
    const HEADER_LEN: usize = 8 + 4; // BthAddress (u64) + EventSize (u32)
    if buffer.len() < HEADER_LEN {
        return Err(VendorEventInfoTooShort {
            got: buffer.len(),
            need: HEADER_LEN,
        });
    }
    let event_size = u32::from_le_bytes([buffer[8], buffer[9], buffer[10], buffer[11]]) as usize;
    let available = buffer.len() - HEADER_LEN;
    let take = event_size.min(available);
    Ok(buffer[HEADER_LEN..HEADER_LEN + take].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_a_zero_parameter_command_to_the_struct_minimum_size() {
        // Read BD_ADDR (0x1009) has zero HCI parameters. Without padding
        // this buffer would be 9 bytes, one short of
        // BTH_VENDOR_SPECIFIC_COMMAND's documented Data[1] minimum of 10.
        let buffer = build_mediatek_set_bd_addr_vendor_command(&[0x09, 0x10, 0x00]);
        assert_eq!(
            buffer,
            vec![
                0x46, 0x00, 0x00, 0x00, // ManufacturerId
                0x00, // LmpVersion
                0x00, // MatchAnySinglePattern
                0x09, 0x10, // HciHeader.OpCode = 0x1009 (LE)
                0x00, // HciHeader.TotalParameterLength = 0
                0x00, // padding to satisfy Data[1] minimum
            ]
        );
        assert_eq!(buffer.len(), 10);
    }

    #[test]
    fn parses_event_info_header_and_trims_to_declared_event_size() {
        let mut buffer = vec![0u8; 12];
        buffer[0..8].copy_from_slice(&0xAABB_CCDD_EEFF_0011u64.to_le_bytes()); // BthAddress
        buffer[8..12].copy_from_slice(&6u32.to_le_bytes()); // EventSize
        buffer.extend_from_slice(&[0x0E, 0x04, 0x01, 0x1A, 0xFC, 0x00]);
        buffer.extend_from_slice(&[0xFF, 0xFF]); // trailing garbage beyond EventSize

        let event = parse_vendor_event_info(&buffer).unwrap();

        assert_eq!(event, vec![0x0E, 0x04, 0x01, 0x1A, 0xFC, 0x00]);
    }

    #[test]
    fn rejects_a_buffer_shorter_than_the_fixed_header() {
        let buffer = vec![0u8; 4];
        assert_eq!(
            parse_vendor_event_info(&buffer),
            Err(VendorEventInfoTooShort { got: 4, need: 12 })
        );
    }

    #[test]
    fn ioctl_constant_matches_statically_observed_mtkbtsvc_value() {
        // 0x00410050 was found in the test machine's installed MTKBTSVC.exe during
        // prior static analysis of its vendor-wakeup helper; this is an
        // independent, documented-formula derivation of the same value.
        assert_eq!(IOCTL_BTH_HCI_VENDOR_COMMAND, 0x0041_0050);
    }

    #[test]
    fn serializes_vendor_specific_command_in_documented_field_order() {
        let command = BthVendorSpecificCommand {
            manufacturer_id: MEDIATEK_MANUFACTURER_ID,
            lmp_version: 0,
            match_any_single_pattern: false,
            hci_header: BthCommandHeader {
                op_code: 0xFC1A,
                total_parameter_length: 0x06,
            },
            data: vec![0x66, 0x55, 0x44, 0x33, 0x22, 0x11],
        };
        assert_eq!(
            command.to_ioctl_input_buffer(),
            vec![
                0x46, 0x00, 0x00, 0x00, // ManufacturerId (LE u32)
                0x00, // LmpVersion
                0x00, // MatchAnySinglePattern
                0x1A, 0xFC, // HciHeader.OpCode (LE u16)
                0x06, // HciHeader.TotalParameterLength
                0x66, 0x55, 0x44, 0x33, 0x22, 0x11, // Data (address octets)
            ]
        );
    }

    #[test]
    fn builds_mediatek_wrapper_from_already_encoded_hci_command() {
        let hci_command = vec![0x1A, 0xFC, 0x06, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11];
        let buffer = build_mediatek_set_bd_addr_vendor_command(&hci_command);
        assert_eq!(
            buffer,
            vec![
                0x46, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1A, 0xFC, 0x06, 0x66, 0x55, 0x44, 0x33, 0x22,
                0x11,
            ]
        );
    }
}
