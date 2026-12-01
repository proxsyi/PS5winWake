use ps5wake_core::{
    DualSenseModel, classify_dualsense_usb_device, classify_dualsense_usb_interface,
};

#[test]
fn recognizes_dualsense_and_dualsense_edge_usb_ids() {
    assert_eq!(
        classify_dualsense_usb_device(0x054C, 0x0CE6),
        Some(DualSenseModel::DualSense)
    );
    assert_eq!(
        classify_dualsense_usb_device(0x054C, 0x0DF2),
        Some(DualSenseModel::DualSenseEdge)
    );
}

#[test]
fn rejects_unknown_or_non_sony_hid_ids() {
    assert_eq!(classify_dualsense_usb_device(0x0000, 0x0CE6), None);
    assert_eq!(classify_dualsense_usb_device(0x054C, 0xFFFF), None);
}

#[test]
fn excludes_bluetooth_interfaces_from_usb_pairing_report_path() {
    assert_eq!(
        classify_dualsense_usb_interface(false, 0x054C, 0x0CE6),
        None
    );
    assert_eq!(
        classify_dualsense_usb_interface(true, 0x054C, 0x0CE6),
        Some(DualSenseModel::DualSense)
    );
}
