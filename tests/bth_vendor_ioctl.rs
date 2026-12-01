use ps5wake_core::{
    BdAddr, build_mediatek_set_bd_addr_vendor_command, encode_mediatek_set_bd_addr,
};

/// Confirms the new IOCTL_BTH_HCI_VENDOR_COMMAND wrapper composes cleanly
/// with the project's existing pure MediaTek set-BD_ADDR HCI encoder. This
/// is a pure, offline composition check: it builds the exact bytes that
/// would be passed to DeviceIoControl, but performs no I/O and sends
/// nothing to any adapter.
#[test]
fn wraps_existing_mediatek_encoder_output_for_the_vendor_ioctl() {
    let address = BdAddr::from_hci_octets([0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
    let hci_command = encode_mediatek_set_bd_addr(address);

    let ioctl_buffer = build_mediatek_set_bd_addr_vendor_command(&hci_command);

    assert_eq!(
        ioctl_buffer,
        vec![
            0x46, 0x00, 0x00, 0x00, // ManufacturerId = 0x0046 (MediaTek)
            0x00, // LmpVersion = 0 (matches any real radio)
            0x00, // MatchAnySinglePattern = false
            0x1A, 0xFC, // HciHeader.OpCode = 0xFC1A (LE)
            0x06, // HciHeader.TotalParameterLength
            0x11, 0x22, 0x33, 0x44, 0x55, 0x66, // Data: address octets (HCI order)
        ]
    );
}
