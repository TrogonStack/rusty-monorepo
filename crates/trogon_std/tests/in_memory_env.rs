#![cfg(feature = "test-support")]

use std::env::VarError;

use trogon_std::env::{InMemoryEnv, ReadEnv};

#[test]
fn in_memory_env_can_be_mutated_without_process_state() {
    let mut env = InMemoryEnv::new();
    env.set("VALUE", "present");
    assert_eq!(env.var("VALUE").expect("value"), "present");
    assert_eq!(env.remove("VALUE").as_deref(), Some("present"));
    assert!(matches!(env.var("VALUE"), Err(VarError::NotPresent)));
}
