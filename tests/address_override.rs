use ps5wake_core::{
    AddressOverrideError, AddressRestoreError, AddressVerificationError, BdAddr,
    BluetoothAddressControl, run_with_temporary_local_address,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MockError {
    Read,
    Set,
    Wake,
}

struct MockAdapter {
    local: BdAddr,
    temporary: BdAddr,
    events: Vec<&'static str>,
    fail_read: bool,
    fail_temporary: bool,
    panic_temporary: bool,
    ignore_temporary: bool,
    fail_restore: bool,
    ignore_restore: bool,
}

impl BluetoothAddressControl for MockAdapter {
    type Error = MockError;

    fn read_local_address(&mut self) -> Result<BdAddr, Self::Error> {
        self.events.push("read");
        if self.fail_read {
            Err(MockError::Read)
        } else {
            Ok(self.local)
        }
    }

    fn set_local_address(&mut self, address: BdAddr) -> Result<(), Self::Error> {
        if address == self.temporary {
            self.events.push("temporary");
            if self.panic_temporary {
                self.local = address;
                panic!("simulated temporary-set panic");
            }
            if self.fail_temporary {
                return Err(MockError::Set);
            }
            if self.ignore_temporary {
                return Ok(());
            }
        } else {
            self.events.push("restore");
            if self.fail_restore {
                return Err(MockError::Set);
            }
            if self.ignore_restore {
                return Ok(());
            }
        }
        self.local = address;
        Ok(())
    }
}

fn make_adapter() -> (MockAdapter, BdAddr, BdAddr) {
    let original = BdAddr::from_hci_octets([1, 2, 3, 4, 5, 6]);
    let temporary = BdAddr::from_hci_octets([6, 5, 4, 3, 2, 1]);
    (
        MockAdapter {
            local: original,
            temporary,
            events: Vec::new(),
            fail_read: false,
            fail_temporary: false,
            panic_temporary: false,
            ignore_temporary: false,
            fail_restore: false,
            ignore_restore: false,
        },
        original,
        temporary,
    )
}

#[test]
fn restores_original_address_after_successful_wake_operation() {
    let (mut adapter, original, temporary) = make_adapter();

    let result = run_with_temporary_local_address(&mut adapter, temporary, |adapter| {
        adapter.events.push("wake");
        Ok::<_, MockError>(42)
    });

    assert_eq!(result, Ok(42));
    assert_eq!(adapter.local, original);
    assert_eq!(
        adapter.events,
        ["read", "temporary", "read", "wake", "restore", "read"]
    );
}

#[test]
fn attempts_restore_when_temporary_address_set_fails() {
    let (mut adapter, original, temporary) = make_adapter();
    adapter.fail_temporary = true;

    let result = run_with_temporary_local_address(&mut adapter, temporary, |adapter| {
        adapter.events.push("wake");
        Err::<(), _>(MockError::Wake)
    });

    assert_eq!(
        result,
        Err(AddressOverrideError::TemporarySet {
            cause: MockError::Set,
            restore: None,
        })
    );
    assert_eq!(adapter.local, original);
    assert_eq!(adapter.events, ["read", "temporary", "restore", "read"]);
}

#[test]
fn preserves_temporary_set_and_restore_errors() {
    let (mut adapter, original, temporary) = make_adapter();
    adapter.fail_temporary = true;
    adapter.fail_restore = true;

    let result = run_with_temporary_local_address(&mut adapter, temporary, |_adapter| {
        Err::<(), _>(MockError::Wake)
    });

    assert_eq!(
        result,
        Err(AddressOverrideError::TemporarySet {
            cause: MockError::Set,
            restore: Some(AddressRestoreError::Set(MockError::Set)),
        })
    );
    assert_eq!(adapter.local, original);
    assert_eq!(adapter.events, ["read", "temporary", "restore"]);
}

#[test]
fn exposes_restore_failure_after_successful_operation() {
    let (mut adapter, _original, temporary) = make_adapter();
    adapter.fail_restore = true;

    let result = run_with_temporary_local_address(&mut adapter, temporary, |_adapter| {
        Ok::<_, MockError>(42)
    });

    assert_eq!(
        result,
        Err(AddressOverrideError::Restore(AddressRestoreError::Set(
            MockError::Set,
        )))
    );
    assert_eq!(adapter.local, temporary);
    assert_eq!(adapter.events, ["read", "temporary", "read", "restore"]);
}

#[test]
fn preserves_both_operation_and_restore_errors() {
    let (mut adapter, _original, temporary) = make_adapter();
    adapter.fail_restore = true;

    let result = run_with_temporary_local_address(&mut adapter, temporary, |_adapter| {
        Err::<(), _>(MockError::Wake)
    });

    assert_eq!(
        result,
        Err(AddressOverrideError::Operation {
            cause: MockError::Wake,
            restore: Some(AddressRestoreError::Set(MockError::Set)),
        })
    );
    assert_eq!(adapter.local, temporary);
    assert_eq!(adapter.events, ["read", "temporary", "read", "restore"]);
}

#[test]
fn does_not_mutate_when_original_address_read_fails() {
    let (mut adapter, original, temporary) = make_adapter();
    adapter.fail_read = true;

    let result = run_with_temporary_local_address(&mut adapter, temporary, |_adapter| {
        Ok::<_, MockError>(42)
    });

    assert_eq!(
        result,
        Err(AddressOverrideError::ReadOriginal(MockError::Read))
    );
    assert_eq!(adapter.local, original);
    assert_eq!(adapter.events, ["read"]);
}

#[test]
fn exposes_operation_error_after_restoring_original_address() {
    let (mut adapter, original, temporary) = make_adapter();

    let result = run_with_temporary_local_address(&mut adapter, temporary, |_adapter| {
        Err::<(), _>(MockError::Wake)
    });

    assert_eq!(
        result,
        Err(AddressOverrideError::Operation {
            cause: MockError::Wake,
            restore: None,
        })
    );
    assert_eq!(adapter.local, original);
    assert_eq!(
        adapter.events,
        ["read", "temporary", "read", "restore", "read"]
    );
}

#[test]
fn restores_original_address_when_operation_panics() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let (mut adapter, original, temporary) = make_adapter();

    let panic_result = catch_unwind(AssertUnwindSafe(|| {
        let _: Result<(), AddressOverrideError<MockError>> =
            run_with_temporary_local_address(&mut adapter, temporary, |_adapter| {
                panic!("simulated operation panic");
            });
    }));

    assert!(panic_result.is_err());
    assert_eq!(adapter.local, original);
    assert_eq!(adapter.events, ["read", "temporary", "read", "restore"]);
}

#[test]
fn restores_original_address_when_temporary_set_panics() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let (mut adapter, original, temporary) = make_adapter();
    adapter.panic_temporary = true;

    let panic_result = catch_unwind(AssertUnwindSafe(|| {
        let _: Result<(), AddressOverrideError<MockError>> =
            run_with_temporary_local_address(&mut adapter, temporary, |_adapter| Ok(()));
    }));

    assert!(panic_result.is_err());
    assert_eq!(adapter.local, original);
    assert_eq!(adapter.events, ["read", "temporary", "restore"]);
}

#[test]
fn does_not_run_operation_when_temporary_address_readback_mismatches() {
    let (mut adapter, original, temporary) = make_adapter();
    adapter.ignore_temporary = true;

    let result = run_with_temporary_local_address(&mut adapter, temporary, |adapter| {
        adapter.events.push("wake");
        Ok::<_, MockError>(42)
    });

    assert_eq!(
        result,
        Err(AddressOverrideError::TemporaryVerification {
            cause: AddressVerificationError::Mismatch {
                expected: temporary,
                actual: original,
            },
            restore: None,
        })
    );
    assert!(!adapter.events.contains(&"wake"));
    assert_eq!(adapter.local, original);
    assert_eq!(
        adapter.events,
        ["read", "temporary", "read", "restore", "read"]
    );
}

#[test]
fn reports_successful_restore_that_did_not_change_the_address() {
    let (mut adapter, original, temporary) = make_adapter();
    adapter.ignore_restore = true;

    let result = run_with_temporary_local_address(&mut adapter, temporary, |_adapter| {
        Ok::<_, MockError>(42)
    });

    assert_eq!(
        result,
        Err(AddressOverrideError::Restore(
            AddressRestoreError::Verification(AddressVerificationError::Mismatch {
                expected: original,
                actual: temporary,
            })
        ))
    );
    assert_eq!(adapter.local, temporary);
    assert_eq!(
        adapter.events,
        ["read", "temporary", "read", "restore", "read"]
    );
}
