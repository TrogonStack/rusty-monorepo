use super::*;

const LEGACY_V1_HASH: &str = "c819134e9b61a52acedcbb3b8ffc7622f6c9fdbb833e613e18538c89d6f8aa68";
const LEGACY_V2_HASH: &str = "4fa5e538e52196915d63440f98d21f2fa495650d21b36d286ede8443ec63fcdd";

fn put(path: &Path, content: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn install_legacy_skill(root: &Path, name: &str) {
    let dir = root.join(".agents/skills").join(name);
    put(&dir.join("SKILL.md"), b"legacy skill\r\n");
    put(&dir.join("Zebra.txt"), b"z");
    put(&dir.join("apple.txt"), b"a");
    put(&dir.join("a-b.txt"), b"hyphen");
    put(&dir.join("a.b.txt"), b"dot");
    put(&dir.join("sub/b.txt"), b"b");
    put(&dir.join("sub_x/c.txt"), b"c");
    put(&dir.join(".git/config"), b"cfg");
    put(&dir.join("node_modules/m.js"), b"m");
}

fn v1_lock(hash: &str) -> String {
    format!(
        r#"{{"version":1,"skills":{{"legacy-skill":{{"source":"o/r","sourceType":"github","computedHash":"{hash}"}}}}}}"#
    )
}

fn parse(text: &str) -> Result<UpstreamLock, LockError> {
    UpstreamLock::parse(Path::new("skills-lock.json"), text)
}

#[test]
fn a_v1_hash_that_still_matches_migrates_to_the_v2_hash() {
    let root = tempfile::tempdir().unwrap();
    install_legacy_skill(root.path(), "legacy-skill");
    let mut lock = parse(&v1_lock(LEGACY_V1_HASH)).unwrap();
    lock.migrate(root.path(), &CloneRoots::default());
    assert_eq!(lock.version(), UpstreamLockVersion::V2, "migrated");
    assert_eq!(
        lock.skills()["legacy-skill"].computed_hash,
        LEGACY_V2_HASH,
        "rehashed with the framed hash"
    );
}

#[test]
fn a_v1_hash_that_no_longer_matches_is_dropped() {
    let root = tempfile::tempdir().unwrap();
    install_legacy_skill(root.path(), "legacy-skill");
    let mut lock = parse(&v1_lock(&"0".repeat(64))).unwrap();
    lock.migrate(root.path(), &CloneRoots::default());
    assert_eq!(
        lock.skills()["legacy-skill"].computed_hash,
        "",
        "unverifiable hash is emptied"
    );
}

#[test]
fn a_v1_skill_that_is_not_installed_ends_up_with_no_hash() {
    let root = tempfile::tempdir().unwrap();
    let mut lock = parse(&v1_lock(LEGACY_V1_HASH)).unwrap();
    lock.migrate(root.path(), &CloneRoots::default());
    assert_eq!(
        lock.skills()["legacy-skill"].computed_hash,
        "",
        "nothing to verify against"
    );
}

#[test]
fn a_v2_lock_is_read_as_it_is() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("skills-lock.json");
    let hash = "a".repeat(64);
    fs::write(&path, v1_lock(&hash).replace("\"version\":1", "\"version\":2")).unwrap();
    let lock = UpstreamLock::read(&path, root.path(), &CloneRoots::default()).unwrap();
    assert_eq!(lock.version(), UpstreamLockVersion::V2, "version");
    assert_eq!(lock.skills()["legacy-skill"].computed_hash, hash, "hash untouched");
}

#[test]
fn a_missing_file_is_an_empty_lock() {
    let root = tempfile::tempdir().unwrap();
    let lock = UpstreamLock::read(
        &root.path().join("skills-lock.json"),
        root.path(),
        &CloneRoots::default(),
    )
    .unwrap();
    assert!(lock.skills().is_empty(), "no skills");
}

#[test]
fn malformed_locks_are_rejected_with_the_upstream_reasons() {
    let cases = [
        ("[]", "expected an object with \"version\" and \"skills\""),
        (
            r#"{"version":3,"skills":{}}"#,
            "unsupported lock version 3 (expected 2)",
        ),
        (
            r#"{"version":2,"skills":{"a":null}}"#,
            "skill entry \"a\" is not an object",
        ),
        (r#"{"version":2,"skills":{"a":{"source":"s"}}}"#, "skill entry \"a\""),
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
fn conversion_normalizes_names_sources_and_hashes() {
    let root = Path::new("/work/proj");
    let hash = "b".repeat(64);
    let text = format!(
        r#"{{"version":2,"skills":{{
            "My Skill":{{"source":"/work/proj/skills/a","sourceType":"local","computedHash":"{hash}","subagents":["",""]}},
            "other":{{"source":"o/r","sourceType":"github","computedHash":"","subagents":["","x"],"ref":"main"}}
        }}}}"#
    );
    let project = parse(&text).unwrap().into_project_lock(root).unwrap();
    let local = project.get(&SkillName::parse("my-skill").unwrap()).unwrap();
    assert_eq!(local.source, "./skills/a", "local source is relative to the project");
    assert_eq!(local.computed_hash.as_ref().unwrap().as_str(), hash, "hash kept");
    assert!(local.subagents.is_empty(), "all-empty subagents dropped");
    let other = project.get(&SkillName::parse("other").unwrap()).unwrap();
    assert!(other.computed_hash.is_none(), "empty hash stays unverified");
    assert_eq!(
        other.subagents,
        vec![String::new(), "x".to_string()],
        "real subagents kept"
    );
    assert_eq!(other.git_ref.as_deref(), Some("main"), "ref kept");
}

#[test]
fn conversion_refuses_names_that_share_a_folder() {
    let text = r#"{"version":2,"skills":{
        "My Skill":{"source":"a","sourceType":"git","computedHash":""},
        "my-skill":{"source":"b","sourceType":"git","computedHash":""}
    }}"#;
    let error = parse(text).unwrap().into_project_lock(Path::new("/r")).unwrap_err();
    assert!(matches!(error, UpstreamConversionError::SameFolder { .. }), "{error}");
}

#[test]
fn conversion_refuses_unknown_source_types() {
    let text = r#"{"version":2,"skills":{"a":{"source":"a","sourceType":"carrier-pigeon","computedHash":""}}}"#;
    let error = parse(text).unwrap().into_project_lock(Path::new("/r")).unwrap_err();
    assert!(
        matches!(error, UpstreamConversionError::UnknownSourceType { .. }),
        "{error}"
    );
}
