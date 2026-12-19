use std::num::NonZeroUsize;

use trogon_claims_middleware::VerificationError::{Invalid, Unavailable};

use super::ReplayWindow;

#[test]
fn the_window_covers_a_full_minute_from_receipt_and_rejects_clock_rollback() {
    let mut replay = ReplayWindow::new(NonZeroUsize::MIN);
    assert_eq!(replay.admit("key", "a", 40, 100), Err(Invalid));
    assert_eq!(replay.admit("key", "a", 101, 100), Err(Invalid));
    assert_eq!(replay.admit("key", "a", 41, 100), Ok(()));
    assert_eq!(replay.admit("key", "b", 99, 99), Err(Unavailable));
    assert_eq!(replay.admit("key", "a", 159, 159), Err(Invalid));
    assert_eq!(replay.admit("key", "b", 159, 159), Err(Unavailable));
    assert_eq!(replay.admit("key", "b", 160, 160), Ok(()));
    assert_eq!(replay.admit("key", "a", 150, 150), Err(Unavailable));
}

#[test]
fn proof_ids_are_local_to_a_key() {
    let mut replay = ReplayWindow::new(NonZeroUsize::new(2).expect("capacity"));
    assert_eq!(replay.admit("key-a", "same", 100, 100), Ok(()));
    assert_eq!(replay.admit("key-b", "same", 100, 100), Ok(()));
    assert_eq!(replay.admit("key-a", "same", 101, 101), Err(Invalid));
}
