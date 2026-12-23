use std::os::unix::fs::{symlink, PermissionsExt};

use super::*;

#[test]
fn writes_a_new_file_and_leaves_no_temp_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lock.json");
    write_file_atomic(&path, "one\n").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\n", "content");
    let names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1, "only the target remains: {names:?}");
}

#[test]
fn replaces_existing_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lock.json");
    write_file_atomic(&path, "one").unwrap();
    write_file_atomic(&path, "two").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "two", "second write wins");
}

#[test]
fn a_symlinked_target_stays_a_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real.json");
    let link = dir.path().join("link.json");
    fs::write(&real, "old").unwrap();
    symlink(&real, &link).unwrap();
    write_file_atomic(&link, "new").unwrap();
    assert!(
        fs::symlink_metadata(&link).unwrap().file_type().is_symlink(),
        "link survives"
    );
    assert_eq!(
        fs::read_to_string(&real).unwrap(),
        "new",
        "content lands on the real file"
    );
}

#[test]
fn a_read_only_target_is_refused_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lock.json");
    fs::write(&path, "keep").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    if fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    let error = write_file_atomic(&path, "new").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "permission error");
    assert_eq!(fs::read_to_string(&path).unwrap(), "keep", "content untouched");
}

#[test]
fn a_missing_parent_directory_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        write_file_atomic(&dir.path().join("missing/lock.json"), "x").is_err(),
        "no parent"
    );
}

#[test]
fn random_hex_is_the_requested_length() {
    assert_eq!(random_hex(6).unwrap().len(), 12, "two hex digits per byte");
}
