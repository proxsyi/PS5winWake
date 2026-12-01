use ps5wake_core::{
    BdAddr, HciCreateConnectionAttempt, HciCreateConnectionAttemptProgress,
    HciCreateConnectionCancelFailureStage, HciCreateConnectionCancelProgress,
    HciCreateConnectionFailureStage, HciCreateConnectionProgress,
};

const TARGET: BdAddr = BdAddr::from_hci_octets([0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
const CREATE_ACCEPTED: &[u8] = &[0x0F, 0x04, 0x00, 0x01, 0x05, 0x04];
const CANCEL_ACCEPTED: &[u8] = &[
    0x0E, 0x0A, 0x01, 0x08, 0x04, 0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
];
const CANCEL_REJECTED: &[u8] = &[
    0x0E, 0x0A, 0x01, 0x08, 0x04, 0x0C, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
];
const CANCELLED_CONNECTION: &[u8] = &[
    0x03, 0x0B, 0x02, 0x00, 0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x01, 0x00,
];
const FAILED_CONNECTION: &[u8] = &[
    0x03, 0x0B, 0x04, 0x00, 0x00, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x01, 0x00,
];
const SUCCESSFUL_CONNECTION: &[u8] = &[
    0x03, 0x0B, 0x00, 0x34, 0x02, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x01, 0x00,
];

#[test]
fn successful_connection_report_during_cancel_is_not_misreported_as_cancelled() {
    let mut attempt = HciCreateConnectionAttempt::new(TARGET);

    assert_eq!(
        attempt.observe_packet(CREATE_ACCEPTED).unwrap(),
        HciCreateConnectionAttemptProgress::AwaitingConnectionComplete
    );
    assert_eq!(
        attempt.begin_cancel_after_timeout(),
        Some([0x08, 0x04, 0x06, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11])
    );
    assert_eq!(
        attempt.observe_packet(CANCEL_ACCEPTED).unwrap(),
        HciCreateConnectionAttemptProgress::Cancelling {
            connection: HciCreateConnectionProgress::AwaitingConnectionComplete,
            cancellation: HciCreateConnectionCancelProgress::AwaitingConnectionComplete,
        }
    );
    assert_eq!(
        attempt.observe_packet(SUCCESSFUL_CONNECTION).unwrap(),
        HciCreateConnectionAttemptProgress::Cancelling {
            connection: HciCreateConnectionProgress::Connected {
                connection_handle: 0x0234,
                remote_addr: TARGET,
                link_type: 1,
                encryption_enabled: 0,
            },
            cancellation: HciCreateConnectionCancelProgress::NotConfirmed {
                stage: HciCreateConnectionCancelFailureStage::ConnectionComplete,
                status: Some(0),
            },
        }
    );
}

#[test]
fn create_completion_before_cancel_response_does_not_hide_late_cancel_response() {
    let mut attempt = HciCreateConnectionAttempt::new(TARGET);
    attempt.observe_packet(CREATE_ACCEPTED).unwrap();
    attempt.begin_cancel_after_timeout();

    assert_eq!(
        attempt.observe_packet(SUCCESSFUL_CONNECTION).unwrap(),
        HciCreateConnectionAttemptProgress::Cancelling {
            connection: HciCreateConnectionProgress::Connected {
                connection_handle: 0x0234,
                remote_addr: TARGET,
                link_type: 1,
                encryption_enabled: 0,
            },
            cancellation: HciCreateConnectionCancelProgress::AwaitingCommandComplete,
        }
    );
    assert_eq!(
        attempt.observe_packet(CANCEL_REJECTED).unwrap(),
        HciCreateConnectionAttemptProgress::Cancelling {
            connection: HciCreateConnectionProgress::Connected {
                connection_handle: 0x0234,
                remote_addr: TARGET,
                link_type: 1,
                encryption_enabled: 0,
            },
            cancellation: HciCreateConnectionCancelProgress::NotConfirmed {
                stage: HciCreateConnectionCancelFailureStage::CommandComplete,
                status: Some(0x0C),
            },
        }
    );
}

#[test]
fn matching_unknown_connection_after_cancel_acceptance_confirms_cancellation() {
    let mut attempt = HciCreateConnectionAttempt::new(TARGET);
    attempt.observe_packet(CREATE_ACCEPTED).unwrap();
    attempt.begin_cancel_after_timeout();
    attempt.observe_packet(CANCEL_ACCEPTED).unwrap();

    assert_eq!(
        attempt.observe_packet(CANCELLED_CONNECTION).unwrap(),
        HciCreateConnectionAttemptProgress::Cancelled
    );
    assert_eq!(
        attempt.progress(),
        HciCreateConnectionAttemptProgress::Cancelled
    );
}

#[test]
fn rejected_cancel_keeps_tracking_the_original_connection_attempt() {
    let mut attempt = HciCreateConnectionAttempt::new(TARGET);
    attempt.observe_packet(CREATE_ACCEPTED).unwrap();
    attempt.begin_cancel_after_timeout();

    assert_eq!(
        attempt.observe_packet(CANCEL_REJECTED).unwrap(),
        HciCreateConnectionAttemptProgress::Cancelling {
            connection: HciCreateConnectionProgress::AwaitingConnectionComplete,
            cancellation: HciCreateConnectionCancelProgress::NotConfirmed {
                stage: HciCreateConnectionCancelFailureStage::CommandComplete,
                status: Some(0x0C),
            },
        }
    );
    assert_eq!(
        attempt.observe_packet(FAILED_CONNECTION).unwrap(),
        HciCreateConnectionAttemptProgress::Cancelling {
            connection: HciCreateConnectionProgress::Failed {
                stage: HciCreateConnectionFailureStage::ConnectionComplete,
                status: 0x04,
            },
            cancellation: HciCreateConnectionCancelProgress::NotConfirmed {
                stage: HciCreateConnectionCancelFailureStage::CommandComplete,
                status: Some(0x0C),
            },
        }
    );
}

#[test]
fn timeout_cancellation_is_not_started_until_create_command_is_accepted() {
    let mut attempt = HciCreateConnectionAttempt::new(TARGET);

    assert_eq!(attempt.begin_cancel_after_timeout(), None);
    assert_eq!(
        attempt.observe_packet(CREATE_ACCEPTED).unwrap(),
        HciCreateConnectionAttemptProgress::AwaitingConnectionComplete
    );
    assert!(attempt.begin_cancel_after_timeout().is_some());
    assert_eq!(attempt.begin_cancel_after_timeout(), None);
}
