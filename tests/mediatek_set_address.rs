use ps5wake_core::verify_mediatek_set_bd_addr_response;

#[test]
fn accepts_successful_set_address_command_complete() {
    assert_eq!(
        verify_mediatek_set_bd_addr_response(&[0x0E, 0x04, 0x01, 0x1A, 0xFC, 0x00]),
        Ok(())
    );
}
