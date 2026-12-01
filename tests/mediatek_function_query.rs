use ps5wake_core::encode_mediatek_function_query;

/// Verifies the wire bytes against the upstream Linux driver's own
/// construction (`btmtk_usb_hci_wmt_sync` + `btmtk_usb_func_query`).
#[test]
fn matches_upstream_btmtk_func_query_wire_bytes() {
    assert_eq!(
        encode_mediatek_function_query(),
        [0x6F, 0xFC, 0x06, 0x01, 0x06, 0x02, 0x00, 0x04, 0x00]
    );
}
