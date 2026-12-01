use ps5wake_core::{
    BdAddr, HciCreateConnectionCancelFailureStage, HciCreateConnectionCancelProgress,
    HciCreateConnectionCancelTracker, HciEvent, parse_hci_event,
};

#[test]
fn confirms_cancel_only_after_command_complete_and_matching_connection_complete() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let mut tracker = HciCreateConnectionCancelTracker::new(target);

    assert_eq!(
        tracker.progress(),
        HciCreateConnectionCancelProgress::AwaitingCommandComplete
    );
    assert_eq!(
        tracker.observe(
            parse_hci_event(&[
                0x0E, 0x0A, 0x01, 0x08, 0x04, 0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
            ])
            .unwrap()
        ),
        HciCreateConnectionCancelProgress::AwaitingConnectionComplete
    );
    assert_eq!(
        tracker.observe(
            parse_hci_event(&[
                0x03, 0x0B, 0x02, 0x00, 0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x01, 0x00,
            ])
            .unwrap()
        ),
        HciCreateConnectionCancelProgress::Cancelled
    );
}

#[test]
fn ignores_unrelated_command_responses_and_connection_peers() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let other = BdAddr::from_hci_octets([0x10, 0x20, 0x30, 0x40, 0x50, 0x60]);
    let mut tracker = HciCreateConnectionCancelTracker::new(target);

    assert_eq!(
        tracker.observe(
            parse_hci_event(&[
                0x0E, 0x0A, 0x01, 0x05, 0x04, 0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
            ])
            .unwrap()
        ),
        HciCreateConnectionCancelProgress::AwaitingCommandComplete
    );
    assert_eq!(
        tracker.observe(HciEvent::CommandComplete {
            num_hci_command_packets: 1,
            command_opcode: 0x0408,
            return_parameters: vec![0x00, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60],
        }),
        HciCreateConnectionCancelProgress::AwaitingCommandComplete
    );
    assert_eq!(
        tracker.observe(HciEvent::CommandComplete {
            num_hci_command_packets: 1,
            command_opcode: 0x0408,
            return_parameters: vec![0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11],
        }),
        HciCreateConnectionCancelProgress::AwaitingConnectionComplete
    );
    assert_eq!(
        tracker.observe(HciEvent::ConnectionComplete {
            status: 0x02,
            connection_handle: 0,
            remote_addr: other,
            link_type: 1,
            encryption_enabled: 0,
        }),
        HciCreateConnectionCancelProgress::AwaitingConnectionComplete
    );
}

#[test]
fn reports_nonzero_cancel_command_status_as_unconfirmed() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let mut tracker = HciCreateConnectionCancelTracker::new(target);

    assert_eq!(
        tracker.observe(HciEvent::CommandComplete {
            num_hci_command_packets: 1,
            command_opcode: 0x0408,
            return_parameters: vec![0x0C, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11],
        }),
        HciCreateConnectionCancelProgress::NotConfirmed {
            stage: HciCreateConnectionCancelFailureStage::CommandComplete,
            status: Some(0x0C),
        }
    );
}

#[test]
fn does_not_confirm_cancel_when_connection_complete_status_differs() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let mut tracker = HciCreateConnectionCancelTracker::new(target);
    tracker.observe(HciEvent::CommandComplete {
        num_hci_command_packets: 1,
        command_opcode: 0x0408,
        return_parameters: vec![0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11],
    });

    assert_eq!(
        tracker.observe(HciEvent::ConnectionComplete {
            status: 0,
            connection_handle: 0x0234,
            remote_addr: target,
            link_type: 1,
            encryption_enabled: 0,
        }),
        HciCreateConnectionCancelProgress::NotConfirmed {
            stage: HciCreateConnectionCancelFailureStage::ConnectionComplete,
            status: Some(0),
        }
    );
}

#[test]
fn treats_malformed_cancel_return_parameters_as_unconfirmed() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let mut tracker = HciCreateConnectionCancelTracker::new(target);

    assert_eq!(
        tracker.observe(HciEvent::CommandComplete {
            num_hci_command_packets: 1,
            command_opcode: 0x0408,
            return_parameters: vec![0x00],
        }),
        HciCreateConnectionCancelProgress::NotConfirmed {
            stage: HciCreateConnectionCancelFailureStage::CommandComplete,
            status: None,
        }
    );
}
