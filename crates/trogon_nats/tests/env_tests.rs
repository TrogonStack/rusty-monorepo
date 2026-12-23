#![allow(clippy::unwrap_used)]

use std::env::VarError;

use trogon_nats::SystemEnv;
use trogon_std::env::{InMemoryEnv, ReadEnv};

#[test]
fn in_memory_env_reads_present_and_missing_names() {
    let mut env = InMemoryEnv::new();
    env.set("A", "1");

    assert_eq!(env.var("A").unwrap(), "1");
    assert_eq!(env.var("B"), Err(VarError::NotPresent));
}

#[test]
fn system_env_reports_unset_variables() {
    assert_eq!(
        SystemEnv.var("TROGON_NATS_CONNECT_SURELY_UNSET"),
        Err(VarError::NotPresent)
    );
}
