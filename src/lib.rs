//! Hardware-independent Bluetooth HCI command encoding and report parsing.
//!
//! This crate does not access a Bluetooth adapter or claim that a PS5 will wake.

mod bth_vendor_ioctl;
pub use bth_vendor_ioctl::{
    BthCommandHeader, BthVendorSpecificCommand, IOCTL_BTH_HCI_VENDOR_COMMAND,
    MEDIATEK_MANUFACTURER_ID, VendorEventInfoTooShort, build_mediatek_set_bd_addr_vendor_command,
    parse_vendor_event_info,
};

#[cfg(windows)]
mod windows_hid;
#[cfg(windows)]
pub use windows_hid::{
    DualSenseUsbDevice, WindowsHidError, enumerate_dualsense_usb_devices,
    read_dualsense_pairing_addresses,
};

#[cfg(windows)]
pub mod windows_bth_ioctl;

#[cfg(windows)]
pub mod windows_crash_guard;

#[cfg(windows)]
pub mod windows_bluetooth_radio;

#[cfg(windows)]
pub mod windows_radio_power;

#[cfg(windows)]
pub mod windows_wake_config;

#[cfg(windows)]
pub mod windows_gui;

#[cfg(windows)]
pub mod windows_shortcuts;

#[cfg(windows)]
pub mod windows_privileges;

#[cfg(windows)]
pub mod windows_notifications;

pub mod wake_config;

/// A Bluetooth device address in the exact octet order used by an HCI command.
///
/// Conversion from a human-readable address or a controller USB report is
/// intentionally left to a separately verified boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BdAddr([u8; 6]);

impl BdAddr {
    /// Stores six address octets exactly as they should appear in an HCI field.
    pub const fn from_hci_octets(octets: [u8; 6]) -> Self {
        Self(octets)
    }

    /// Returns the six octets exactly as they appear in an HCI field.
    pub const fn hci_octets(self) -> [u8; 6] {
        self.0
    }

    /// Parses human-readable, MSB-first notation such as
    /// `AA:BB:CC:DD:EE:FF` or `AA-BB-CC-DD-EE-FF`. The result is stored in
    /// HCI octet order (reversed relative to the input), matching
    /// [`BdAddr::from_hci_octets`].
    pub fn parse_human_notation(text: &str) -> Result<Self, ParseBdAddrError> {
        let parts: Vec<&str> = text.split([':', '-']).collect();
        if parts.len() != 6 {
            return Err(ParseBdAddrError::WrongPartCount(parts.len()));
        }
        let mut human_order = [0u8; 6];
        for (i, part) in parts.iter().enumerate() {
            human_order[i] = u8::from_str_radix(part, 16)
                .map_err(|_| ParseBdAddrError::InvalidOctet(part.to_string()))?;
        }
        let mut hci_order = human_order;
        hci_order.reverse();
        Ok(Self(hci_order))
    }

    /// Formats as human-readable, MSB-first notation, e.g. `AA:BB:CC:DD:EE:FF`.
    pub fn to_human_string(self) -> String {
        let mut human_order = self.0;
        human_order.reverse();
        human_order
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":")
    }

    /// The numeric value expected by Windows' `SOCKADDR_BTH.btAddr` /
    /// `BLUETOOTH_ADDRESS.ullLong`: the six octets read as one big-endian
    /// (human-notation-order) integer, verified against a live
    /// `BluetoothGetRadioInfo` capture.
    pub const fn to_bth_addr_value(self) -> u64 {
        let o = self.0;
        ((o[5] as u64) << 40)
            | ((o[4] as u64) << 32)
            | ((o[3] as u64) << 24)
            | ((o[2] as u64) << 16)
            | ((o[1] as u64) << 8)
            | (o[0] as u64)
    }
}

impl std::fmt::Display for BdAddr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_human_string())
    }
}

/// A malformed human-readable Bluetooth address string.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ParseBdAddrError {
    WrongPartCount(usize),
    InvalidOctet(String),
}

impl std::fmt::Display for ParseBdAddrError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WrongPartCount(count) => {
                write!(
                    f,
                    "expected 6 colon- or hyphen-separated octets, got {count}"
                )
            }
            Self::InvalidOctet(part) => write!(f, "invalid hex octet: {part:?}"),
        }
    }
}

impl std::error::Error for ParseBdAddrError {}

/// Minimal adapter surface needed by the temporary-address transaction.
pub trait BluetoothAddressControl {
    type Error;

    fn read_local_address(&mut self) -> Result<BdAddr, Self::Error>;
    fn set_local_address(&mut self, address: BdAddr) -> Result<(), Self::Error>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AddressVerificationError<E> {
    Read(E),
    Mismatch { expected: BdAddr, actual: BdAddr },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AddressRestoreError<E> {
    Set(E),
    Verification(AddressVerificationError<E>),
}

/// Errors from a temporary Bluetooth-address operation and its restoration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AddressOverrideError<E> {
    ReadOriginal(E),
    TemporarySet {
        cause: E,
        restore: Option<AddressRestoreError<E>>,
    },
    TemporaryVerification {
        cause: AddressVerificationError<E>,
        restore: Option<AddressRestoreError<E>>,
    },
    Operation {
        cause: E,
        restore: Option<AddressRestoreError<E>>,
    },
    Restore(AddressRestoreError<E>),
}

fn verify_local_address<A: BluetoothAddressControl>(
    adapter: &mut A,
    expected: BdAddr,
) -> Result<(), AddressVerificationError<A::Error>> {
    let actual = adapter
        .read_local_address()
        .map_err(AddressVerificationError::Read)?;
    if actual == expected {
        Ok(())
    } else {
        Err(AddressVerificationError::Mismatch { expected, actual })
    }
}

struct AddressRestoreGuard<'a, A: BluetoothAddressControl> {
    adapter: &'a mut A,
    original: BdAddr,
    armed: bool,
}

impl<A: BluetoothAddressControl> AddressRestoreGuard<'_, A> {
    fn restore(&mut self) -> Result<(), AddressRestoreError<A::Error>> {
        let result = self
            .adapter
            .set_local_address(self.original)
            .map_err(AddressRestoreError::Set)
            .and_then(|()| {
                verify_local_address(self.adapter, self.original)
                    .map_err(AddressRestoreError::Verification)
            });
        self.armed = false;
        result
    }
}

impl<A: BluetoothAddressControl> Drop for AddressRestoreGuard<'_, A> {
    fn drop(&mut self) {
        if self.armed {
            self.armed = false;
            let adapter = &mut *self.adapter;
            let original = self.original;
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = adapter.set_local_address(original);
            }));
        }
    }
}

/// Run an operation with a temporary local address and attempt restoration on
/// every ordinary `Result` path, including a failed temporary-address change.
///
/// During panic unwinding, a best-effort restoration is attempted. An error from
/// that fallback cannot be returned. Process termination and aborts cannot be
/// recovered by this synchronous transaction.
pub fn run_with_temporary_local_address<A, F, T>(
    adapter: &mut A,
    temporary: BdAddr,
    operation: F,
) -> Result<T, AddressOverrideError<A::Error>>
where
    A: BluetoothAddressControl,
    F: FnOnce(&mut A) -> Result<T, A::Error>,
{
    let original = adapter
        .read_local_address()
        .map_err(AddressOverrideError::ReadOriginal)?;
    let mut restore_guard = AddressRestoreGuard {
        adapter,
        original,
        armed: true,
    };

    if let Err(cause) = restore_guard.adapter.set_local_address(temporary) {
        let restore = restore_guard.restore().err();
        return Err(AddressOverrideError::TemporarySet { cause, restore });
    }
    if let Err(cause) = verify_local_address(restore_guard.adapter, temporary) {
        let restore = restore_guard.restore().err();
        return Err(AddressOverrideError::TemporaryVerification { cause, restore });
    }

    let operation_result = operation(&mut *restore_guard.adapter);
    let restore_result = restore_guard.restore();
    match (operation_result, restore_result) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(cause), Ok(())) => Err(AddressOverrideError::Operation {
            cause,
            restore: None,
        }),
        (Ok(_), Err(restore)) => Err(AddressOverrideError::Restore(restore)),
        (Err(cause), Err(restore)) => Err(AddressOverrideError::Operation {
            cause,
            restore: Some(restore),
        }),
    }
}

/// HCI page-scan repetition mode values.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum PageScanRepetition {
    R0 = 0x00,
    R1 = 0x01,
    R2 = 0x02,
}

/// Parameters for the classic Bluetooth HCI Create Connection command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CreateConnectionParams {
    pub remote_addr: BdAddr,
    pub packet_type: u16,
    pub page_scan_repetition: PageScanRepetition,
    pub clock_offset: u16,
    pub allow_role_switch: bool,
}

/// Encodes the HCI command header and 13-byte parameter list.
///
/// The returned bytes do not include a transport-specific packet marker such
/// as the H4 command packet type.
pub fn encode_create_connection(params: &CreateConnectionParams) -> [u8; 16] {
    const OPCODE_CREATE_CONNECTION: u16 = 0x0405;
    const PARAMETER_LENGTH: u8 = 13;

    let mut command = [0; 16];
    command[0..2].copy_from_slice(&OPCODE_CREATE_CONNECTION.to_le_bytes());
    command[2] = PARAMETER_LENGTH;
    command[3..9].copy_from_slice(&params.remote_addr.hci_octets());
    command[9..11].copy_from_slice(&params.packet_type.to_le_bytes());
    command[11] = params.page_scan_repetition as u8;
    command[12] = 0; // Reserved.
    command[13..15].copy_from_slice(&params.clock_offset.to_le_bytes());
    command[15] = u8::from(params.allow_role_switch);
    command
}

/// Encodes the HCI Create Connection Cancel command for one remote address.
///
/// The returned bytes do not include a transport-specific packet marker such
/// as the H4 command packet type.
pub fn encode_create_connection_cancel(remote_addr: BdAddr) -> [u8; 9] {
    const OPCODE_CREATE_CONNECTION_CANCEL: u16 = 0x0408;
    const PARAMETER_LENGTH: u8 = 6;

    let mut command = [0; 9];
    command[0..2].copy_from_slice(&OPCODE_CREATE_CONNECTION_CANCEL.to_le_bytes());
    command[2] = PARAMETER_LENGTH;
    command[3..9].copy_from_slice(&remote_addr.hci_octets());
    command
}

/// Encodes the MediaTek vendor command used by the upstream Linux driver to set
/// the controller's six-octet public address.
///
/// The returned bytes are the HCI command header and parameters; they are not a
/// transport-specific packet marker and must not be sent without a verified,
/// reversible adapter transaction.
pub fn encode_mediatek_set_bd_addr(address: BdAddr) -> [u8; 9] {
    const OPCODE_MEDIATEK_SET_BD_ADDR: u16 = 0xFC1A;
    const PARAMETER_LENGTH: u8 = 6;

    let mut command = [0; 9];
    command[0..2].copy_from_slice(&OPCODE_MEDIATEK_SET_BD_ADDR.to_le_bytes());
    command[2] = PARAMETER_LENGTH;
    command[3..9].copy_from_slice(&address.hci_octets());
    command
}

/// Encodes MediaTek's WMT function-status query as a vendor HCI command.
///
/// This reproduces `btmtk_usb_func_query()` from the upstream Linux driver
/// (`drivers/bluetooth/btmtk.c`/`.h`): it asks the controller whether the
/// Bluetooth function is currently enabled and changes no state. The wire
/// format is opcode `0xFC6F` (`BTMTK_WMT_FUNC_CTRL` framed in a WMT
/// command: `dir=1, op=0x6, dlen=2 (LE), flag=4 (query), data=[0]`), not a
/// bare standard-range opcode, so it stays inside the vendor opcode space
/// (`0xFC00`-`0xFFFF`) that `IOCTL_BTH_HCI_VENDOR_COMMAND` is documented
/// for.
pub fn encode_mediatek_function_query() -> [u8; 9] {
    const OPCODE_MEDIATEK_WMT: u16 = 0xFC6F;
    const PARAMETER_LENGTH: u8 = 6;
    const WMT_DIR_COMMAND: u8 = 1;
    const WMT_OP_FUNC_CTRL: u8 = 0x6;
    const WMT_FLAG_QUERY: u8 = 4;
    const WMT_PARAM: u8 = 0;
    const WMT_DLEN: u16 = 2; // sizeof(param) + 1, per btmtk_usb_hci_wmt_sync

    let mut command = [0; 9];
    command[0..2].copy_from_slice(&OPCODE_MEDIATEK_WMT.to_le_bytes());
    command[2] = PARAMETER_LENGTH;
    command[3] = WMT_DIR_COMMAND;
    command[4] = WMT_OP_FUNC_CTRL;
    command[5..7].copy_from_slice(&WMT_DLEN.to_le_bytes());
    command[7] = WMT_FLAG_QUERY;
    command[8] = WMT_PARAM;
    command
}

/// Encodes the standard HCI Read BD_ADDR command.
pub const fn encode_read_bd_addr_command() -> [u8; 3] {
    const OPCODE_READ_BD_ADDR: u16 = 0x1009;
    [
        OPCODE_READ_BD_ADDR as u8,
        (OPCODE_READ_BD_ADDR >> 8) as u8,
        0,
    ]
}

/// HCI event facts needed to track an asynchronous BR/EDR connection attempt.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HciEvent {
    CommandStatus {
        status: u8,
        num_hci_command_packets: u8,
        command_opcode: u16,
    },
    CommandComplete {
        num_hci_command_packets: u8,
        command_opcode: u16,
        return_parameters: Vec<u8>,
    },
    ConnectionComplete {
        status: u8,
        connection_handle: u16,
        remote_addr: BdAddr,
        link_type: u8,
        encryption_enabled: u8,
    },
    Other {
        event_code: u8,
    },
}

/// Malformed HCI event packet errors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HciEventError {
    TooShortHeader {
        actual: usize,
    },
    ParameterLengthMismatch {
        declared: usize,
        actual: usize,
    },
    UnexpectedParameterLength {
        event_code: u8,
        expected: usize,
        actual: usize,
    },
}

/// Parse one HCI event packet, excluding any transport-specific packet marker.
pub fn parse_hci_event(packet: &[u8]) -> Result<HciEvent, HciEventError> {
    if packet.len() < 2 {
        return Err(HciEventError::TooShortHeader {
            actual: packet.len(),
        });
    }

    let event_code = packet[0];
    let declared_length = usize::from(packet[1]);
    let actual_length = packet.len() - 2;
    if declared_length != actual_length {
        return Err(HciEventError::ParameterLengthMismatch {
            declared: declared_length,
            actual: actual_length,
        });
    }

    let parameters = &packet[2..];
    match event_code {
        0x0E => {
            if parameters.len() < 3 {
                return Err(HciEventError::UnexpectedParameterLength {
                    event_code,
                    expected: 3,
                    actual: parameters.len(),
                });
            }
            Ok(HciEvent::CommandComplete {
                num_hci_command_packets: parameters[0],
                command_opcode: u16::from_le_bytes([parameters[1], parameters[2]]),
                return_parameters: parameters[3..].to_vec(),
            })
        }
        0x03 => {
            if parameters.len() != 11 {
                return Err(HciEventError::UnexpectedParameterLength {
                    event_code,
                    expected: 11,
                    actual: parameters.len(),
                });
            }
            let mut remote_addr = [0; 6];
            remote_addr.copy_from_slice(&parameters[3..9]);
            Ok(HciEvent::ConnectionComplete {
                status: parameters[0],
                connection_handle: u16::from_le_bytes([parameters[1], parameters[2]]),
                remote_addr: BdAddr::from_hci_octets(remote_addr),
                link_type: parameters[9],
                encryption_enabled: parameters[10],
            })
        }
        0x0F => {
            if parameters.len() != 4 {
                return Err(HciEventError::UnexpectedParameterLength {
                    event_code,
                    expected: 4,
                    actual: parameters.len(),
                });
            }
            Ok(HciEvent::CommandStatus {
                status: parameters[0],
                num_hci_command_packets: parameters[1],
                command_opcode: u16::from_le_bytes([parameters[2], parameters[3]]),
            })
        }
        _ => Ok(HciEvent::Other { event_code }),
    }
}

/// Errors in a standard HCI Read BD_ADDR Command Complete response.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReadBdAddrResponseError {
    Malformed(HciEventError),
    UnexpectedEvent,
    WrongCommandOpcode { actual: u16 },
    UnexpectedReturnParameterLength { actual: usize },
    ControllerStatus(u8),
}

/// Parse the controller's BD_ADDR from a successful HCI Read BD_ADDR response.
///
/// This is suitable as controller-level read-back only when the transport is
/// known to deliver the controller's actual HCI event, not an OS cache.
pub fn parse_read_bd_addr_response(packet: &[u8]) -> Result<BdAddr, ReadBdAddrResponseError> {
    const OPCODE_READ_BD_ADDR: u16 = 0x1009;

    match parse_hci_event(packet).map_err(ReadBdAddrResponseError::Malformed)? {
        HciEvent::CommandComplete { command_opcode, .. }
            if command_opcode != OPCODE_READ_BD_ADDR =>
        {
            Err(ReadBdAddrResponseError::WrongCommandOpcode {
                actual: command_opcode,
            })
        }
        HciEvent::CommandComplete {
            return_parameters, ..
        } => {
            if return_parameters.len() != 7 {
                return Err(ReadBdAddrResponseError::UnexpectedReturnParameterLength {
                    actual: return_parameters.len(),
                });
            }
            if return_parameters[0] != 0 {
                return Err(ReadBdAddrResponseError::ControllerStatus(
                    return_parameters[0],
                ));
            }
            let mut address = [0; 6];
            address.copy_from_slice(&return_parameters[1..]);
            Ok(BdAddr::from_hci_octets(address))
        }
        _ => Err(ReadBdAddrResponseError::UnexpectedEvent),
    }
}

/// Errors in a MediaTek Set BD_ADDR Command Complete response.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MediaTekAddressSetResponseError {
    Malformed(HciEventError),
    UnexpectedEvent,
    WrongCommandOpcode { actual: u16 },
    MissingStatus,
    ControllerStatus(u8),
}

/// Accept a successful HCI Command Complete for MediaTek opcode 0xFC1A.
///
/// A successful command response is only acknowledgment; the caller must still
/// read back the local address and verify restoration independently.
pub fn verify_mediatek_set_bd_addr_response(
    packet: &[u8],
) -> Result<(), MediaTekAddressSetResponseError> {
    const OPCODE_MEDIATEK_SET_BD_ADDR: u16 = 0xFC1A;

    match parse_hci_event(packet).map_err(MediaTekAddressSetResponseError::Malformed)? {
        HciEvent::CommandComplete { command_opcode, .. }
            if command_opcode != OPCODE_MEDIATEK_SET_BD_ADDR =>
        {
            Err(MediaTekAddressSetResponseError::WrongCommandOpcode {
                actual: command_opcode,
            })
        }
        HciEvent::CommandComplete {
            return_parameters, ..
        } => match return_parameters.first() {
            Some(0) => Ok(()),
            Some(status) => Err(MediaTekAddressSetResponseError::ControllerStatus(*status)),
            None => Err(MediaTekAddressSetResponseError::MissingStatus),
        },
        _ => Err(MediaTekAddressSetResponseError::UnexpectedEvent),
    }
}

/// Synchronous transport contract for one serialized HCI command.
///
/// Implementations must return the Command Complete event for that exact
/// command, not an unrelated event or an OS-cached value.
pub trait HciCommandTransport {
    type Error;

    fn execute_command(&mut self, command: &[u8]) -> Result<Vec<u8>, Self::Error>;
}

/// Errors from the HCI-backed address-control adapter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HciAddressControlError<E> {
    Transport(E),
    ReadResponse(ReadBdAddrResponseError),
    SetResponse(MediaTekAddressSetResponseError),
}

/// Connects standard HCI read-back and MediaTek's address setter to the
/// reversible transaction interface. It performs no I/O until called.
pub struct HciBluetoothAddressControl<T> {
    transport: T,
}

impl<T> HciBluetoothAddressControl<T> {
    pub const fn new(transport: T) -> Self {
        Self { transport }
    }

    pub fn into_inner(self) -> T {
        self.transport
    }
}

impl<T: HciCommandTransport> BluetoothAddressControl for HciBluetoothAddressControl<T> {
    type Error = HciAddressControlError<T::Error>;

    fn read_local_address(&mut self) -> Result<BdAddr, Self::Error> {
        let command = encode_read_bd_addr_command();
        let response = self
            .transport
            .execute_command(&command)
            .map_err(HciAddressControlError::Transport)?;
        parse_read_bd_addr_response(&response).map_err(HciAddressControlError::ReadResponse)
    }

    fn set_local_address(&mut self, address: BdAddr) -> Result<(), Self::Error> {
        let command = encode_mediatek_set_bd_addr(address);
        let response = self
            .transport
            .execute_command(&command)
            .map_err(HciAddressControlError::Transport)?;
        verify_mediatek_set_bd_addr_response(&response).map_err(HciAddressControlError::SetResponse)
    }
}

/// Result of following one HCI Create Connection command through its events.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HciCreateConnectionProgress {
    AwaitingCommandStatus,
    AwaitingConnectionComplete,
    Connected {
        connection_handle: u16,
        remote_addr: BdAddr,
        link_type: u8,
        encryption_enabled: u8,
    },
    Failed {
        stage: HciCreateConnectionFailureStage,
        status: u8,
    },
}

/// The phase whose external event-wait deadline has expired.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HciCreateConnectionTimeoutStage {
    CommandStatus,
    ConnectionComplete,
}

/// Which event reported that the Create Connection attempt failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HciCreateConnectionFailureStage {
    CommandStatus,
    ConnectionComplete,
}

/// Correlates HCI events with a single Create Connection target address.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HciCreateConnectionTracker {
    remote_addr: BdAddr,
    progress: HciCreateConnectionProgress,
}

impl HciCreateConnectionTracker {
    /// Start tracking an HCI Create Connection command for `remote_addr`.
    pub const fn new(remote_addr: BdAddr) -> Self {
        Self {
            remote_addr,
            progress: HciCreateConnectionProgress::AwaitingCommandStatus,
        }
    }

    /// Return the current state without consuming an event.
    pub const fn progress(&self) -> HciCreateConnectionProgress {
        self.progress
    }

    /// Identify the currently pending phase when the caller's external wait expires.
    /// Returns `None` after a terminal result.
    ///
    /// This is observational: it does not measure time, end tracking, or cancel
    /// controller I/O. Continue observing late events; resolve/cancel any
    /// in-flight procedure before restoring a temporary adapter address.
    pub const fn timeout_stage(&self) -> Option<HciCreateConnectionTimeoutStage> {
        match self.progress {
            HciCreateConnectionProgress::AwaitingCommandStatus => {
                Some(HciCreateConnectionTimeoutStage::CommandStatus)
            }
            HciCreateConnectionProgress::AwaitingConnectionComplete => {
                Some(HciCreateConnectionTimeoutStage::ConnectionComplete)
            }
            HciCreateConnectionProgress::Connected { .. }
            | HciCreateConnectionProgress::Failed { .. } => None,
        }
    }

    /// Apply an event if it belongs to this attempt; unrelated events are ignored.
    pub fn observe(&mut self, event: HciEvent) -> HciCreateConnectionProgress {
        const HCI_CREATE_CONNECTION_OPCODE: u16 = 0x0405;

        self.progress = match (self.progress, event) {
            (
                HciCreateConnectionProgress::AwaitingCommandStatus,
                HciEvent::CommandStatus {
                    status: 0,
                    command_opcode: HCI_CREATE_CONNECTION_OPCODE,
                    ..
                },
            ) => HciCreateConnectionProgress::AwaitingConnectionComplete,
            (
                HciCreateConnectionProgress::AwaitingCommandStatus,
                HciEvent::CommandStatus {
                    status,
                    command_opcode: HCI_CREATE_CONNECTION_OPCODE,
                    ..
                },
            ) => HciCreateConnectionProgress::Failed {
                stage: HciCreateConnectionFailureStage::CommandStatus,
                status,
            },
            (
                HciCreateConnectionProgress::AwaitingConnectionComplete,
                HciEvent::ConnectionComplete {
                    status: 0,
                    connection_handle,
                    remote_addr,
                    link_type,
                    encryption_enabled,
                },
            ) if remote_addr == self.remote_addr => HciCreateConnectionProgress::Connected {
                connection_handle,
                remote_addr,
                link_type,
                encryption_enabled,
            },
            (
                HciCreateConnectionProgress::AwaitingConnectionComplete,
                HciEvent::ConnectionComplete {
                    status,
                    remote_addr,
                    ..
                },
            ) if remote_addr == self.remote_addr => HciCreateConnectionProgress::Failed {
                stage: HciCreateConnectionFailureStage::ConnectionComplete,
                status,
            },
            (progress, _) => progress,
        };
        self.progress
    }
}

/// Progress of an HCI Create Connection Cancel procedure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HciCreateConnectionCancelProgress {
    AwaitingCommandComplete,
    AwaitingConnectionComplete,
    /// The cancel was accepted and the target reported Unknown Connection Identifier.
    Cancelled,
    /// Cancellation was not proven; this does not authorize address restoration.
    NotConfirmed {
        stage: HciCreateConnectionCancelFailureStage,
        status: Option<u8>,
    },
}

/// Event stage where cancellation could not be confirmed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HciCreateConnectionCancelFailureStage {
    CommandComplete,
    ConnectionComplete,
}

/// Correlates Create Connection Cancel response events with one target address.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HciCreateConnectionCancelTracker {
    remote_addr: BdAddr,
    progress: HciCreateConnectionCancelProgress,
}

impl HciCreateConnectionCancelTracker {
    /// Begin tracking after sending HCI Create Connection Cancel for this peer.
    pub const fn new(remote_addr: BdAddr) -> Self {
        Self {
            remote_addr,
            progress: HciCreateConnectionCancelProgress::AwaitingCommandComplete,
        }
    }

    /// Return the current cancellation outcome.
    pub const fn progress(&self) -> HciCreateConnectionCancelProgress {
        self.progress
    }

    /// Apply a response event; unrelated commands and peers are ignored.
    pub fn observe(&mut self, event: HciEvent) -> HciCreateConnectionCancelProgress {
        const HCI_CREATE_CONNECTION_CANCEL_OPCODE: u16 = 0x0408;
        const UNKNOWN_CONNECTION_IDENTIFIER: u8 = 0x02;

        self.progress = match (self.progress, event) {
            (
                HciCreateConnectionCancelProgress::AwaitingCommandComplete,
                HciEvent::CommandComplete {
                    command_opcode: HCI_CREATE_CONNECTION_CANCEL_OPCODE,
                    return_parameters,
                    ..
                },
            ) if return_parameters.len() != 7 => HciCreateConnectionCancelProgress::NotConfirmed {
                stage: HciCreateConnectionCancelFailureStage::CommandComplete,
                status: None,
            },
            (
                HciCreateConnectionCancelProgress::AwaitingCommandComplete,
                HciEvent::CommandComplete {
                    command_opcode: HCI_CREATE_CONNECTION_CANCEL_OPCODE,
                    return_parameters,
                    ..
                },
            ) if return_parameters[1..] == self.remote_addr.hci_octets() => {
                if return_parameters[0] == 0 {
                    HciCreateConnectionCancelProgress::AwaitingConnectionComplete
                } else {
                    HciCreateConnectionCancelProgress::NotConfirmed {
                        stage: HciCreateConnectionCancelFailureStage::CommandComplete,
                        status: Some(return_parameters[0]),
                    }
                }
            }
            (
                HciCreateConnectionCancelProgress::AwaitingConnectionComplete,
                HciEvent::ConnectionComplete {
                    status: UNKNOWN_CONNECTION_IDENTIFIER,
                    remote_addr,
                    ..
                },
            ) if remote_addr == self.remote_addr => HciCreateConnectionCancelProgress::Cancelled,
            (
                HciCreateConnectionCancelProgress::AwaitingConnectionComplete,
                HciEvent::ConnectionComplete {
                    status,
                    remote_addr,
                    ..
                },
            ) if remote_addr == self.remote_addr => {
                HciCreateConnectionCancelProgress::NotConfirmed {
                    stage: HciCreateConnectionCancelFailureStage::ConnectionComplete,
                    status: Some(status),
                }
            }
            (progress, _) => progress,
        };
        self.progress
    }
}

/// Progress of a Create Connection attempt, including timeout cancellation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HciCreateConnectionAttemptProgress {
    AwaitingCommandStatus,
    AwaitingConnectionComplete,
    /// Both the original connection and cancellation procedures remain visible.
    Cancelling {
        connection: HciCreateConnectionProgress,
        cancellation: HciCreateConnectionCancelProgress,
    },
    Connected {
        connection_handle: u16,
        remote_addr: BdAddr,
        link_type: u8,
        encryption_enabled: u8,
    },
    Failed {
        stage: HciCreateConnectionFailureStage,
        status: u8,
    },
    /// The matching target event confirmed the cancellation sequence.
    Cancelled,
}

/// Coordinates one Create Connection attempt and its optional timeout cancel.
///
/// This is protocol state only: callers supply externally timed events and send
/// returned command bytes through their chosen transport.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HciCreateConnectionAttempt {
    connection: HciCreateConnectionTracker,
    cancel: Option<HciCreateConnectionCancelTracker>,
}

impl HciCreateConnectionAttempt {
    /// Begin tracking a Create Connection command for `remote_addr`.
    pub const fn new(remote_addr: BdAddr) -> Self {
        Self {
            connection: HciCreateConnectionTracker::new(remote_addr),
            cancel: None,
        }
    }

    /// Return the current attempt state.
    pub fn progress(&self) -> HciCreateConnectionAttemptProgress {
        if let Some(cancel) = self.cancel {
            let connection = self.connection.progress();
            let cancellation = cancel.progress();
            if cancellation == HciCreateConnectionCancelProgress::Cancelled
                && connection
                    == (HciCreateConnectionProgress::Failed {
                        stage: HciCreateConnectionFailureStage::ConnectionComplete,
                        status: 0x02,
                    })
            {
                return HciCreateConnectionAttemptProgress::Cancelled;
            }
            return HciCreateConnectionAttemptProgress::Cancelling {
                connection,
                cancellation,
            };
        }

        match self.connection.progress() {
            HciCreateConnectionProgress::AwaitingCommandStatus => {
                HciCreateConnectionAttemptProgress::AwaitingCommandStatus
            }
            HciCreateConnectionProgress::AwaitingConnectionComplete => {
                HciCreateConnectionAttemptProgress::AwaitingConnectionComplete
            }
            HciCreateConnectionProgress::Connected {
                connection_handle,
                remote_addr,
                link_type,
                encryption_enabled,
            } => HciCreateConnectionAttemptProgress::Connected {
                connection_handle,
                remote_addr,
                link_type,
                encryption_enabled,
            },
            HciCreateConnectionProgress::Failed { stage, status } => {
                HciCreateConnectionAttemptProgress::Failed { stage, status }
            }
        }
    }

    /// Build a cancel command after the caller's connection-complete wait expires.
    ///
    /// Cancellation is offered only after Create Connection received successful
    /// Command Status. A timeout while awaiting Command Status leaves command
    /// flow uncertain, so this method returns `None` in that phase. The method
    /// does not measure time or send the returned bytes.
    pub fn begin_cancel_after_timeout(&mut self) -> Option<[u8; 9]> {
        if self.cancel.is_some()
            || self.connection.progress() != HciCreateConnectionProgress::AwaitingConnectionComplete
        {
            return None;
        }

        let remote_addr = self.connection.remote_addr;
        self.cancel = Some(HciCreateConnectionCancelTracker::new(remote_addr));
        Some(encode_create_connection_cancel(remote_addr))
    }

    /// Apply one decoded event to the active trackers.
    pub fn observe(&mut self, event: HciEvent) -> HciCreateConnectionAttemptProgress {
        self.connection.observe(event.clone());
        if let Some(cancel) = self.cancel.as_mut() {
            cancel.observe(event);
        }
        self.progress()
    }

    /// Parse and apply one HCI event packet, excluding any transport marker.
    pub fn observe_packet(
        &mut self,
        packet: &[u8],
    ) -> Result<HciCreateConnectionAttemptProgress, HciEventError> {
        let event = parse_hci_event(packet)?;
        Ok(self.observe(event))
    }
}

/// The two addresses read from a DualSense-family pairing information report.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PairingAddresses {
    /// Address of the controller, represented in HCI octet order.
    pub controller: BdAddr,
    /// Address of the console paired with the controller, in HCI octet order.
    pub console: BdAddr,
}

/// A malformed or unsupported DualSense pairing information report.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PairingReportError {
    TooShort { expected: usize, actual: usize },
    UnexpectedReportId { expected: u8, actual: u8 },
}

/// The report ID used by the audited DualSense-family USB feature report.
pub const DUALSENSE_PAIRING_REPORT_ID: u8 = 0x09;
/// The report size used by the audited DualSense-family USB feature report.
pub const DUALSENSE_PAIRING_REPORT_LEN: usize = 20;

/// Supported Sony controller models identified by USB vendor and product IDs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DualSenseModel {
    DualSense,
    DualSenseEdge,
}

/// Classify a Sony DualSense-family USB HID interface from its VID and PID.
pub const fn classify_dualsense_usb_device(
    vendor_id: u16,
    product_id: u16,
) -> Option<DualSenseModel> {
    if vendor_id != 0x054C {
        return None;
    }

    match product_id {
        0x0CE6 => Some(DualSenseModel::DualSense),
        0x0DF2 => Some(DualSenseModel::DualSenseEdge),
        _ => None,
    }
}

/// Classify only USB interfaces; the audited report layout is USB-specific.
pub const fn classify_dualsense_usb_interface(
    is_usb: bool,
    vendor_id: u16,
    product_id: u16,
) -> Option<DualSenseModel> {
    if !is_usb {
        return None;
    }
    classify_dualsense_usb_device(vendor_id, product_id)
}

/// Failure to read or parse the DualSense pairing feature report.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeatureReportReadError {
    IoFailure,
    ShortReport { expected: usize, actual: usize },
    InvalidReport(PairingReportError),
}

/// Prepare, read, and parse the pairing report through a caller-supplied reader.
///
/// The reader models the native HID feature-report call so request construction
/// and error handling can be tested without opening a device.
pub fn fetch_dualsense_pairing_addresses(
    mut get_feature: impl FnMut(&mut [u8; DUALSENSE_PAIRING_REPORT_LEN]) -> Option<usize>,
) -> Result<PairingAddresses, FeatureReportReadError> {
    let mut report = [0; DUALSENSE_PAIRING_REPORT_LEN];
    report[0] = DUALSENSE_PAIRING_REPORT_ID;
    let bytes_read = get_feature(&mut report).ok_or(FeatureReportReadError::IoFailure)?;
    if bytes_read < DUALSENSE_PAIRING_REPORT_LEN {
        return Err(FeatureReportReadError::ShortReport {
            expected: DUALSENSE_PAIRING_REPORT_LEN,
            actual: bytes_read,
        });
    }
    parse_dualsense_pairing_report(&report).map_err(FeatureReportReadError::InvalidReport)
}

/// Parse the 20-byte HID feature report used by the audited Linux reference.
///
/// This is a pure parser for supplied bytes. It does not query or modify a
/// controller, its pairing, or a Bluetooth adapter. Extra trailing bytes are
/// tolerated for forward-compatible callers.
pub fn parse_dualsense_pairing_report(
    report: &[u8],
) -> Result<PairingAddresses, PairingReportError> {
    let minimum_report_length = DUALSENSE_PAIRING_REPORT_LEN;
    let report_id = DUALSENSE_PAIRING_REPORT_ID;

    if report.len() < minimum_report_length {
        return Err(PairingReportError::TooShort {
            expected: minimum_report_length,
            actual: report.len(),
        });
    }
    if report[0] != report_id {
        return Err(PairingReportError::UnexpectedReportId {
            expected: report_id,
            actual: report[0],
        });
    }

    let mut controller = [0; 6];
    controller.copy_from_slice(&report[1..7]);
    let mut console = [0; 6];
    console.copy_from_slice(&report[10..16]);

    Ok(PairingAddresses {
        controller: BdAddr::from_hci_octets(controller),
        console: BdAddr::from_hci_octets(console),
    })
}
