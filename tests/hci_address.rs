use ps5wake_core::{BdAddr, encode_read_bd_addr_command, parse_read_bd_addr_response};

#[test]
fn serializes_read_bd_addr_as_hci_command() {
    assert_eq!(encode_read_bd_addr_command(), [0x09, 0x10, 0x00]);
}

#[test]
fn parses_read_bd_addr_command_complete_as_hci_octets() {
    assert_eq!(
        parse_read_bd_addr_response(&[
            0x0E, 0x0A, 0x01, 0x09, 0x10, 0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
        ]),
        Ok(BdAddr::from_hci_octets([
            0x66, 0x55, 0x44, 0x33, 0x22, 0x11
        ]))
    );
}

#[test]
fn rejects_read_bd_addr_responses_with_controller_errors() {
    use ps5wake_core::ReadBdAddrResponseError;

    assert_eq!(
        parse_read_bd_addr_response(&[
            0x0E, 0x0A, 0x01, 0x09, 0x10, 0x0C, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
        ]),
        Err(ReadBdAddrResponseError::ControllerStatus(0x0C))
    );
}

#[test]
fn rejects_unexpected_opcode_and_return_length() {
    use ps5wake_core::ReadBdAddrResponseError;

    assert_eq!(
        parse_read_bd_addr_response(&[
            0x0E, 0x0A, 0x01, 0x1A, 0xFC, 0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
        ]),
        Err(ReadBdAddrResponseError::WrongCommandOpcode { actual: 0xFC1A })
    );
    assert_eq!(
        parse_read_bd_addr_response(&[
            0x0E, 0x09, 0x01, 0x09, 0x10, 0x00, 0x66, 0x55, 0x44, 0x33, 0x22,
        ]),
        Err(ReadBdAddrResponseError::UnexpectedReturnParameterLength { actual: 6 })
    );
}
