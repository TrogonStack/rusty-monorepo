use super::*;

const V2_LOCK: &str = "{\"version\": 2, \"skills\": {\"b\": {\"source\": \"o/r\", \"sourceType\": \"github\", \"sourceUrl\": \"u\", \"contentHash\": \"abc\", \"installedAt\": \"t\", \"updatedAt\": \"t2\", \"ref\": \"main\"}, \"2\": {\"source\": \"x\", \"sourceType\": \"local\", \"sourceUrl\": \"\", \"skillFolderHash\": 5, \"installedAt\": \"t\", \"updatedAt\": \"t\", \"futureField\": {\"z\": [1, 2]}}, \"10\": {\"source\": \"x\", \"sourceType\": \"git\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"deadbeef\", \"installedAt\": \"t\", \"updatedAt\": \"t\"}}, \"lastSelectedScope\": \"project\", \"future\": {\"b\": 1, \"a\": 2}}";
const V2_MIGRATED: &str = "{\n  \"future\": {\n    \"a\": 2,\n    \"b\": 1\n  },\n  \"lastSelectedScope\": \"project\",\n  \"skills\": {\n    \"2\": {\n      \"futureField\": {\n        \"z\": [\n          1,\n          2\n        ]\n      },\n      \"installedAt\": \"t\",\n      \"skillFolderHash\": \"\",\n      \"source\": \"x\",\n      \"sourceType\": \"local\",\n      \"sourceUrl\": \"\",\n      \"updatedAt\": \"t\"\n    },\n    \"10\": {\n      \"installedAt\": \"t\",\n      \"skillFolderHash\": \"deadbeef\",\n      \"source\": \"x\",\n      \"sourceType\": \"git\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"t\"\n    },\n    \"b\": {\n      \"installedAt\": \"t\",\n      \"ref\": \"main\",\n      \"skillFolderHash\": \"\",\n      \"source\": \"o/r\",\n      \"sourceType\": \"github\",\n      \"sourceUrl\": \"u\",\n      \"updatedAt\": \"t2\"\n    }\n  },\n  \"version\": 3\n}\n";

fn parse(text: &str) -> Result<GlobalLock, LockError> {
    GlobalLock::parse(Path::new("lock.json"), text)
}

#[test]
fn an_older_lock_is_repaired_in_memory_and_written_as_version_3() {
    let lock = parse(V2_LOCK).unwrap();
    assert_eq!(lock.version(), 3, "version is raised");
    assert_eq!(lock.to_json(), V2_MIGRATED, "bytes match the reference serializer");
}

#[test]
fn a_current_lock_is_not_repaired() {
    let text = r#"{"version":3,"skills":{"a":{"source":"s","sourceType":"git","sourceUrl":"u","installedAt":"t","updatedAt":"t","contentHash":"keep"}}}"#;
    let lock = parse(text).unwrap();
    assert!(
        lock.to_json().contains("\"contentHash\": \"keep\""),
        "version 3 keeps unknown fields untouched"
    );
}

#[test]
fn a_newer_version_is_kept() {
    let lock = parse(r#"{"version":4,"skills":{}}"#).unwrap();
    assert_eq!(lock.version(), 4, "never downgraded");
}

#[test]
fn the_default_lock_is_an_empty_version_3_with_dismissed_prompts() {
    assert_eq!(
        GlobalLock::default().to_json(),
        "{\n  \"dismissed\": {},\n  \"skills\": {},\n  \"version\": 3\n}\n",
        "fresh lock"
    );
}

#[test]
fn malformed_locks_are_rejected_with_the_upstream_reasons() {
    let cases = [
        ("[]", "expected an object with \"version\" and \"skills\""),
        (
            r#"{"version":"3","skills":{}}"#,
            "expected an object with \"version\" and \"skills\"",
        ),
        (r#"{"version":3}"#, "expected an object with \"version\" and \"skills\""),
        (
            r#"{"version":3,"skills":{"a":1}}"#,
            "skill entry \"a\" is not an object",
        ),
        ("{", "EOF"),
    ];
    for (text, reason) in cases {
        let error = parse(text).unwrap_err();
        assert!(
            matches!(&error, LockError::Invalid { .. }) && error.to_string().contains(reason),
            "{text}: {error}"
        );
    }
}

#[test]
fn a_missing_file_is_an_empty_lock_but_a_broken_file_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".skill-lock.json");
    assert_eq!(GlobalLock::read(&path).unwrap(), GlobalLock::default(), "missing file");
    fs::write(&path, "not json").unwrap();
    assert!(
        matches!(GlobalLock::read(&path), Err(LockError::Invalid { .. })),
        "broken file"
    );
}
