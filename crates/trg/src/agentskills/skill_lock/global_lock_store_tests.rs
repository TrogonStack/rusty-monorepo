use std::ffi::OsString;

use chrono::TimeZone;

use super::*;
use crate::agentskills::skill_lock::source_type::SourceType;

fn entry(source: &str) -> GlobalLockEntry {
    GlobalLockEntry {
        source: source.to_string(),
        source_type: SourceType::Git,
        source_url: format!("https://example.test/{source}.git"),
        git_ref: None,
        commit: None,
        skill_path: None,
        skill_name: None,
        skill_folder_hash: String::new(),
        installed_at: String::new(),
        updated_at: String::new(),
        plugin_name: None,
        source_base_url: None,
        well_known_digest: None,
        install_mode: None,
        other: serde_json::Map::new(),
    }
}

fn at(second: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, second).unwrap() + chrono::Duration::milliseconds(678)
}

#[test]
fn the_default_path_honours_a_non_empty_xdg_state_home() {
    let home = Path::new("/home/u");
    let xdg = OsString::from("/state");
    assert_eq!(
        GlobalLockStore::at_default_path(Some(&xdg), home).path(),
        Path::new("/state/skills/.skill-lock.json"),
        "xdg"
    );
    assert_eq!(
        GlobalLockStore::at_default_path(Some(OsStr::new("")), home).path(),
        Path::new("/home/u/.agents/.skill-lock.json"),
        "empty xdg"
    );
    assert_eq!(
        GlobalLockStore::at_default_path(None, home).path(),
        Path::new("/home/u/.agents/.skill-lock.json"),
        "no xdg"
    );
}

#[test]
fn adding_a_skill_stamps_it_and_creates_the_directory() {
    let dir = tempfile::tempdir().unwrap();
    let store = GlobalLockStore::new(dir.path().join("nested/.skill-lock.json"));
    store.add_skills(vec![("a".to_string(), entry("o/a"))], at(5)).unwrap();
    let lock = store.read().unwrap();
    assert_eq!(
        lock.skills["a"].installed_at, "2026-01-02T03:04:05.678Z",
        "installed at"
    );
    assert_eq!(lock.skills["a"].updated_at, "2026-01-02T03:04:05.678Z", "updated at");
    assert!(
        fs::read_to_string(store.path()).unwrap().ends_with("}\n"),
        "trailing newline"
    );
}

#[test]
fn re_adding_a_skill_keeps_its_installed_at() {
    let dir = tempfile::tempdir().unwrap();
    let store = GlobalLockStore::new(dir.path().join(".skill-lock.json"));
    store.add_skills(vec![("a".to_string(), entry("o/a"))], at(5)).unwrap();
    store.add_skills(vec![("a".to_string(), entry("o/b"))], at(9)).unwrap();
    let lock = store.read().unwrap();
    assert_eq!(lock.skills["a"].source, "o/b", "entry replaced");
    assert_eq!(
        lock.skills["a"].installed_at, "2026-01-02T03:04:05.678Z",
        "installed at preserved"
    );
    assert_eq!(
        lock.skills["a"].updated_at, "2026-01-02T03:04:09.678Z",
        "updated at moves"
    );
}

#[test]
fn removing_reports_whether_the_skill_was_there() {
    let dir = tempfile::tempdir().unwrap();
    let store = GlobalLockStore::new(dir.path().join(".skill-lock.json"));
    store.add_skills(vec![("a".to_string(), entry("o/a"))], at(5)).unwrap();
    assert!(store.remove_skill("a").unwrap(), "removed");
    assert!(!store.remove_skill("a").unwrap(), "already gone");
}

#[test]
fn an_invalid_lock_blocks_updates_but_not_preferences() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".skill-lock.json");
    fs::write(&path, "garbage").unwrap();
    let store = GlobalLockStore::new(path.clone());
    assert!(
        matches!(store.remove_skill("a"), Err(LockError::Invalid { .. })),
        "update refuses"
    );
    let warning = store
        .update_preferences(|lock| lock.last_selected_agents = Some(vec!["x".to_string()]))
        .unwrap();
    assert!(
        matches!(warning, Some(LockError::Invalid { .. })),
        "preferences hand the error back"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "garbage", "file untouched");
}

#[test]
fn concurrent_adds_all_land() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".skill-lock.json");
    let handles: Vec<_> = (0..4)
        .map(|worker| {
            let store = GlobalLockStore::new(path.clone());
            std::thread::spawn(move || {
                for index in 0..3 {
                    let name = format!("s{worker}-{index}");
                    store.add_skills(vec![(name.clone(), entry(&name))], at(1)).unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(
        GlobalLockStore::new(path).read().unwrap().skills.len(),
        12,
        "no lost updates"
    );
}
