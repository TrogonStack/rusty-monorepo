use trogon_std::env::SystemEnv;

#[test]
fn system_env_is_a_zero_sized_process_adapter() {
    assert_eq!(std::mem::size_of::<SystemEnv>(), 0);
}
