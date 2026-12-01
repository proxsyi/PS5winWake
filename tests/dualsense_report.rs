use ps5wake_core::{
    BdAddr, FeatureReportReadError, PairingReportError, fetch_dualsense_pairing_addresses,
    parse_dualsense_pairing_report,
};

#[test]
fn parses_both_addresses_from_a_dualsense_pairing_feature_report() {
    let mut report = [0_u8; 20];
    report[0] = 0x09;
    report[1..7].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
    report[10..16].copy_from_slice(&[0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5]);

    let addresses = parse_dualsense_pairing_report(&report).unwrap();

    assert_eq!(
        addresses.controller,
        BdAddr::from_hci_octets([1, 2, 3, 4, 5, 6])
    );
    assert_eq!(
        addresses.console,
        BdAddr::from_hci_octets([0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5])
    );
}

#[test]
fn rejects_short_report_before_reading_address_fields() {
    assert_eq!(
        parse_dualsense_pairing_report(&[0x09]),
        Err(PairingReportError::TooShort {
            expected: 20,
            actual: 1,
        })
    );
}

#[test]
fn rejects_unexpected_feature_report_id() {
    let mut report = [0_u8; 20];
    report[0] = 0x08;

    assert_eq!(
        parse_dualsense_pairing_report(&report),
        Err(PairingReportError::UnexpectedReportId {
            expected: 0x09,
            actual: 0x08,
        })
    );
}

#[test]
fn prepares_report_id_and_parses_addresses_from_get_feature_callback() {
    let addresses = fetch_dualsense_pairing_addresses(|report| {
        assert_eq!(report[0], 0x09);
        assert!(report[1..].iter().all(|byte| *byte == 0));
        report[1..7].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
        report[10..16].copy_from_slice(&[0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5]);
        Some(20)
    })
    .unwrap();

    assert_eq!(
        addresses.controller,
        BdAddr::from_hci_octets([1, 2, 3, 4, 5, 6])
    );
    assert_eq!(
        addresses.console,
        BdAddr::from_hci_octets([0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5])
    );
}

#[test]
fn reports_failure_when_get_feature_returns_false() {
    let result = fetch_dualsense_pairing_addresses(|_report| None);

    assert_eq!(result, Err(FeatureReportReadError::IoFailure));
}

#[test]
fn rejects_a_successful_but_incomplete_feature_report() {
    let result = fetch_dualsense_pairing_addresses(|_report| Some(19));

    assert_eq!(
        result,
        Err(FeatureReportReadError::ShortReport {
            expected: 20,
            actual: 19,
        })
    );
}
