use super::*;

#[test]
fn local_binary_search_ignores_directories_and_missing_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("nats-server")).unwrap();
    assert!(!local::is_executable(&dir.path().join("nats-server")));
    assert!(!local::is_executable(&dir.path().join("absent")));
}
