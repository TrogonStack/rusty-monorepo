#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::env::VarError;

use trogon_nats::{ReadEnv, SystemEnv};

#[test]
fn hash_map_reads_present_and_missing_names() {
    let env = HashMap::from([("A".to_owned(), "1".to_owned())]);

    assert_eq!(env.var("A").unwrap(), "1");
    assert_eq!(env.var("B"), Err(VarError::NotPresent));
}

#[test]
fn references_delegate() {
    let env = HashMap::from([("A".to_owned(), "1".to_owned())]);
    let by_ref = &env;

    assert_eq!(ReadEnv::var(&by_ref, "A").unwrap(), "1");
}

#[test]
fn system_env_reports_unset_variables() {
    assert_eq!(
        SystemEnv.var("TROGON_NATS_CONNECT_SURELY_UNSET"),
        Err(VarError::NotPresent)
    );
}
