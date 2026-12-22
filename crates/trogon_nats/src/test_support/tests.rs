use super::*;

#[test]
fn start_error_names_every_way_out() {
    let message = StartError::NoBackend.to_string();
    assert!(message.contains(TEST_URL_ENV));
    assert!(message.contains("nats-server"));
    assert!(message.contains("test-support-docker"));
}

#[test]
fn local_binary_search_ignores_directories_and_missing_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("nats-server")).unwrap();
    assert!(!local::is_executable(&dir.path().join("nats-server")));
    assert!(!local::is_executable(&dir.path().join("absent")));
}
