use std::collections::VecDeque;

use ps5wake_core::{
    BdAddr, HciBluetoothAddressControl, HciCommandTransport, run_with_temporary_local_address,
};

struct FakeTransport {
    commands: Vec<Vec<u8>>,
    responses: VecDeque<Vec<u8>>,
}

impl HciCommandTransport for FakeTransport {
    type Error = &'static str;

    fn execute_command(&mut self, command: &[u8]) -> Result<Vec<u8>, Self::Error> {
        self.commands.push(command.to_vec());
        self.responses.pop_front().ok_or("no response fixture")
    }
}

fn read_address_response(address: [u8; 6]) -> Vec<u8> {
    let mut event = vec![0x0E, 0x0A, 0x01, 0x09, 0x10, 0x00];
    event.extend_from_slice(&address);
    event
}

fn mediatek_set_response() -> Vec<u8> {
    vec![0x0E, 0x04, 0x01, 0x1A, 0xFC, 0x00]
}

#[test]
fn failed_temporary_address_readback_triggers_verified_rollback() {
    use ps5wake_core::{AddressOverrideError, AddressVerificationError};

    let temporary = BdAddr::from_hci_octets([6, 5, 4, 3, 2, 1]);
    let unexpected = BdAddr::from_hci_octets([9, 9, 9, 9, 9, 9]);
    let fake = FakeTransport {
        commands: Vec::new(),
        responses: VecDeque::from([
            read_address_response([1, 2, 3, 4, 5, 6]),
            mediatek_set_response(),
            read_address_response([9, 9, 9, 9, 9, 9]),
            mediatek_set_response(),
            read_address_response([1, 2, 3, 4, 5, 6]),
        ]),
    };
    let mut control = HciBluetoothAddressControl::new(fake);

    let result = run_with_temporary_local_address(&mut control, temporary, |_| Ok::<_, _>(()));

    assert_eq!(
        result,
        Err(AddressOverrideError::TemporaryVerification {
            cause: AddressVerificationError::Mismatch {
                expected: temporary,
                actual: unexpected,
            },
            restore: None,
        })
    );
    let fake = control.into_inner();
    assert_eq!(fake.responses.len(), 0);
    assert_eq!(
        fake.commands,
        [
            vec![0x09, 0x10, 0x00],
            vec![0x1A, 0xFC, 0x06, 6, 5, 4, 3, 2, 1],
            vec![0x09, 0x10, 0x00],
            vec![0x1A, 0xFC, 0x06, 1, 2, 3, 4, 5, 6],
            vec![0x09, 0x10, 0x00],
        ]
    );
}

#[test]
fn hci_address_control_is_verified_and_restored_through_the_transaction() {
    let temporary = BdAddr::from_hci_octets([6, 5, 4, 3, 2, 1]);
    let fake = FakeTransport {
        commands: Vec::new(),
        responses: VecDeque::from([
            read_address_response([1, 2, 3, 4, 5, 6]),
            mediatek_set_response(),
            read_address_response([6, 5, 4, 3, 2, 1]),
            mediatek_set_response(),
            read_address_response([1, 2, 3, 4, 5, 6]),
        ]),
    };
    let mut control = HciBluetoothAddressControl::new(fake);

    let result = run_with_temporary_local_address(&mut control, temporary, |_| Ok::<_, _>(42));

    assert_eq!(result, Ok(42));
    let fake = control.into_inner();
    assert_eq!(
        fake.commands,
        [
            vec![0x09, 0x10, 0x00],
            vec![0x1A, 0xFC, 0x06, 6, 5, 4, 3, 2, 1],
            vec![0x09, 0x10, 0x00],
            vec![0x1A, 0xFC, 0x06, 1, 2, 3, 4, 5, 6],
            vec![0x09, 0x10, 0x00],
        ]
    );
}

#[test]
fn setter_error_still_attempts_and_verifies_original_address_restore() {
    use ps5wake_core::{
        AddressOverrideError, HciAddressControlError, MediaTekAddressSetResponseError,
    };

    let temporary = BdAddr::from_hci_octets([6, 5, 4, 3, 2, 1]);
    let fake = FakeTransport {
        commands: Vec::new(),
        responses: VecDeque::from([
            read_address_response([1, 2, 3, 4, 5, 6]),
            vec![0x0E, 0x04, 0x01, 0x1A, 0xFC, 0x0C],
            mediatek_set_response(),
            read_address_response([1, 2, 3, 4, 5, 6]),
        ]),
    };
    let mut control = HciBluetoothAddressControl::new(fake);

    let result = run_with_temporary_local_address(&mut control, temporary, |_| Ok::<_, _>(()));

    assert_eq!(
        result,
        Err(AddressOverrideError::TemporarySet {
            cause: HciAddressControlError::SetResponse(
                MediaTekAddressSetResponseError::ControllerStatus(0x0C)
            ),
            restore: None,
        })
    );
    let fake = control.into_inner();
    assert_eq!(fake.responses.len(), 0);
    assert_eq!(
        fake.commands,
        [
            vec![0x09, 0x10, 0x00],
            vec![0x1A, 0xFC, 0x06, 6, 5, 4, 3, 2, 1],
            vec![0x1A, 0xFC, 0x06, 1, 2, 3, 4, 5, 6],
            vec![0x09, 0x10, 0x00],
        ]
    );
}
