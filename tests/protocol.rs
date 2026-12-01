use ps5wake_core::{
    BdAddr, CreateConnectionParams, PageScanRepetition, encode_create_connection,
    encode_create_connection_cancel, encode_mediatek_set_bd_addr,
};

#[test]
fn serializes_create_connection_fields_in_hci_command_order() {
    let params = CreateConnectionParams {
        remote_addr: BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]),
        packet_type: 0xCC18,
        page_scan_repetition: PageScanRepetition::R2,
        clock_offset: 0,
        allow_role_switch: true,
    };

    assert_eq!(
        encode_create_connection(&params),
        [
            0x05, 0x04, 0x0D, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x18, 0xCC, 0x02, 0x00, 0x00,
            0x00, 0x01,
        ]
    );
}

#[test]
fn serializes_create_connection_cancel_for_the_target_address() {
    let remote_addr = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);

    assert_eq!(
        encode_create_connection_cancel(remote_addr),
        [0x08, 0x04, 0x06, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11]
    );
}

#[test]
fn serializes_mediatek_bd_addr_set_as_vendor_hci_command() {
    let address = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);

    assert_eq!(
        encode_mediatek_set_bd_addr(address),
        [0x1A, 0xFC, 0x06, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11]
    );
}
