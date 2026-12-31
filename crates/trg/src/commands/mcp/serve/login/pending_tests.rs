use super::*;
use crate::commands::mcp::serve::constants::PENDING_CAPACITY;

#[test]
fn a_value_is_taken_once() {
    let pending = Pending::lasting(Duration::from_secs(60));
    let key = pending.insert(1).expect("key");

    assert_eq!(pending.take(&key), Some(1));
    assert_eq!(pending.take(&key), None);
}

#[test]
fn an_expired_value_is_gone() {
    let pending = Pending::lasting(Duration::ZERO);
    let key = pending.insert(1).expect("key");

    assert_eq!(pending.take(&key), None);
}

#[test]
fn the_oldest_makes_room_for_the_newest() {
    let pending = Pending::lasting(Duration::from_secs(60));
    let keys: Vec<_> = (0..=PENDING_CAPACITY)
        .map(|n| pending.insert(n).expect("key"))
        .collect();

    assert_eq!(pending.take(&keys[0]), None);
    assert_eq!(pending.take(&keys[1]), Some(1));
    assert_eq!(pending.take(&keys[PENDING_CAPACITY]), Some(PENDING_CAPACITY));
}
