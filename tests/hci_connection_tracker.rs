use ps5wake_core::{
    BdAddr, HciCreateConnectionFailureStage, HciCreateConnectionProgress,
    HciCreateConnectionTimeoutStage, HciCreateConnectionTracker, HciEvent, parse_hci_event,
};

#[test]
fn tracks_create_connection_from_command_status_to_matching_peer() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let mut tracker = HciCreateConnectionTracker::new(target);

    assert_eq!(
        tracker.progress(),
        HciCreateConnectionProgress::AwaitingCommandStatus
    );
    assert_eq!(
        tracker.observe(parse_hci_event(&[0x0F, 0x04, 0x00, 0x01, 0x05, 0x04]).unwrap()),
        HciCreateConnectionProgress::AwaitingConnectionComplete
    );
    assert_eq!(
        tracker.observe(
            parse_hci_event(&[
                0x03, 0x0B, 0x00, 0x34, 0x02, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x01, 0x00,
            ])
            .unwrap()
        ),
        HciCreateConnectionProgress::Connected {
            connection_handle: 0x0234,
            remote_addr: target,
            link_type: 1,
            encryption_enabled: 0,
        }
    );
}

#[test]
fn reports_timeout_stage_without_ending_connection_attempt() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let mut tracker = HciCreateConnectionTracker::new(target);
    tracker.observe(HciEvent::CommandStatus {
        status: 0,
        num_hci_command_packets: 1,
        command_opcode: 0x0405,
    });

    assert_eq!(
        tracker.timeout_stage(),
        Some(HciCreateConnectionTimeoutStage::ConnectionComplete)
    );
    assert_eq!(
        tracker.progress(),
        HciCreateConnectionProgress::AwaitingConnectionComplete
    );
    assert!(matches!(
        tracker.observe(HciEvent::ConnectionComplete {
            status: 0,
            connection_handle: 0x0234,
            remote_addr: target,
            link_type: 1,
            encryption_enabled: 0,
        }),
        HciCreateConnectionProgress::Connected { .. }
    ));
}

#[test]
fn reports_command_status_timeout_without_changing_progress() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let tracker = HciCreateConnectionTracker::new(target);

    assert_eq!(
        tracker.timeout_stage(),
        Some(HciCreateConnectionTimeoutStage::CommandStatus)
    );
    assert_eq!(
        tracker.progress(),
        HciCreateConnectionProgress::AwaitingCommandStatus
    );
}

#[test]
fn reports_no_timeout_stage_after_terminal_result() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let mut tracker = HciCreateConnectionTracker::new(target);
    tracker.observe(HciEvent::CommandStatus {
        status: 0,
        num_hci_command_packets: 1,
        command_opcode: 0x0405,
    });
    tracker.observe(HciEvent::ConnectionComplete {
        status: 0,
        connection_handle: 0x0234,
        remote_addr: target,
        link_type: 1,
        encryption_enabled: 0,
    });

    assert_eq!(tracker.timeout_stage(), None);
}

#[test]
fn ignores_command_events_for_other_opcodes_and_peers() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let other = BdAddr::from_hci_octets([0x10, 0x20, 0x30, 0x40, 0x50, 0x60]);
    let mut tracker = HciCreateConnectionTracker::new(target);

    assert_eq!(
        tracker.observe(HciEvent::ConnectionComplete {
            status: 0,
            connection_handle: 0x0234,
            remote_addr: target,
            link_type: 1,
            encryption_enabled: 0,
        }),
        HciCreateConnectionProgress::AwaitingCommandStatus
    );
    assert_eq!(
        tracker.observe(HciEvent::CommandStatus {
            status: 0,
            num_hci_command_packets: 1,
            command_opcode: 0x0403,
        }),
        HciCreateConnectionProgress::AwaitingCommandStatus
    );
    assert_eq!(
        tracker.observe(HciEvent::CommandStatus {
            status: 0,
            num_hci_command_packets: 1,
            command_opcode: 0x0405,
        }),
        HciCreateConnectionProgress::AwaitingConnectionComplete
    );
    assert_eq!(
        tracker.observe(HciEvent::ConnectionComplete {
            status: 0,
            connection_handle: 0x0235,
            remote_addr: other,
            link_type: 1,
            encryption_enabled: 0,
        }),
        HciCreateConnectionProgress::AwaitingConnectionComplete
    );
}

#[test]
fn reports_create_connection_command_rejection() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let mut tracker = HciCreateConnectionTracker::new(target);

    assert_eq!(
        tracker.observe(HciEvent::CommandStatus {
            status: 0x0C,
            num_hci_command_packets: 1,
            command_opcode: 0x0405,
        }),
        HciCreateConnectionProgress::Failed {
            stage: HciCreateConnectionFailureStage::CommandStatus,
            status: 0x0C,
        }
    );
}

#[test]
fn reports_connection_failure_for_the_matching_peer() {
    let target = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    let mut tracker = HciCreateConnectionTracker::new(target);
    tracker.observe(HciEvent::CommandStatus {
        status: 0,
        num_hci_command_packets: 1,
        command_opcode: 0x0405,
    });

    assert_eq!(
        tracker.observe(HciEvent::ConnectionComplete {
            status: 0x04,
            connection_handle: 0,
            remote_addr: target,
            link_type: 1,
            encryption_enabled: 0,
        }),
        HciCreateConnectionProgress::Failed {
            stage: HciCreateConnectionFailureStage::ConnectionComplete,
            status: 0x04,
        }
    );
}
