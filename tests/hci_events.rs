use ps5wake_core::{BdAddr, HciEvent, HciEventError, parse_hci_event};

#[test]
fn parses_command_status_for_create_connection() {
    let event = [0x0F, 0x04, 0x00, 0x01, 0x05, 0x04];

    assert_eq!(
        parse_hci_event(&event),
        Ok(HciEvent::CommandStatus {
            status: 0,
            num_hci_command_packets: 1,
            command_opcode: 0x0405,
        })
    );
}

#[test]
fn parses_command_complete_with_opaque_return_parameters() {
    let event = [
        0x0E, 0x0A, 0x01, 0x08, 0x04, 0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
    ];

    assert_eq!(
        parse_hci_event(&event),
        Ok(HciEvent::CommandComplete {
            num_hci_command_packets: 1,
            command_opcode: 0x0408,
            return_parameters: vec![0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11],
        })
    );
}

#[test]
fn rejects_command_complete_without_required_header_parameters() {
    assert_eq!(
        parse_hci_event(&[0x0E, 0x02, 0x01, 0x08]),
        Err(HciEventError::UnexpectedParameterLength {
            event_code: 0x0E,
            expected: 3,
            actual: 2,
        })
    );
}

#[test]
fn parses_connection_complete_with_remote_address_and_status() {
    let event = [
        0x03, 0x0B, 0x00, 0x34, 0x02, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x01, 0x00,
    ];

    assert_eq!(
        parse_hci_event(&event),
        Ok(HciEvent::ConnectionComplete {
            status: 0,
            connection_handle: 0x0234,
            remote_addr: BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]),
            link_type: 1,
            encryption_enabled: 0,
        })
    );
}

#[test]
fn rejects_event_without_complete_header() {
    assert_eq!(
        parse_hci_event(&[0x0F]),
        Err(HciEventError::TooShortHeader { actual: 1 })
    );
}

#[test]
fn rejects_declared_parameter_length_mismatch() {
    assert_eq!(
        parse_hci_event(&[0x03, 0x0B]),
        Err(HciEventError::ParameterLengthMismatch {
            declared: 11,
            actual: 0,
        })
    );
}

#[test]
fn rejects_wrong_connection_complete_parameter_length() {
    let event = [0x03, 0x0A, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    assert_eq!(
        parse_hci_event(&event),
        Err(HciEventError::UnexpectedParameterLength {
            event_code: 0x03,
            expected: 11,
            actual: 10,
        })
    );
}

#[test]
fn preserves_unknown_event_code_for_caller_to_ignore_or_handle() {
    assert_eq!(
        parse_hci_event(&[0xFF, 0x01, 0xAA]),
        Ok(HciEvent::Other { event_code: 0xFF })
    );
}
