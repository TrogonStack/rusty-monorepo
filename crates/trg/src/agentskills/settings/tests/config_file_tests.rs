use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::PathBuf;

use crate::agentskills::settings::config_file::ConfigFile;
use crate::agentskills::settings::error::SettingsError;
use crate::agentskills::settings::location::GlobalConfigLocation;
use crate::agentskills::settings::project_root::ProjectRoot;

struct Project {
    _dir: tempfile::TempDir,
    root: ProjectRoot,
}

fn project() -> Project {
    let dir = tempfile::tempdir().unwrap();
    let path = fs::canonicalize(dir.path()).unwrap();
    fs::create_dir_all(path.join(".config/trg")).unwrap();
    Project {
        root: ProjectRoot::new(path),
        _dir: dir,
    }
}

#[test]
fn a_missing_file_is_absent_rather_than_an_error() {
    let project = project();
    let file = ConfigFile::local(&project.root);
    assert!(!file.exists());
    assert!(file.read_text().unwrap().is_none());
    assert!(file.read_layer().unwrap().is_none());
}

#[test]
fn a_project_file_may_hold_only_the_skills_table() {
    let project = project();
    let path = project.root.config_file();
    fs::write(&path, "[skills]\nmode = \"copy\"\n\n[mcp.servers.x]\nurl = \"u\"\n").unwrap();

    let error = ConfigFile::local(&project.root).read_skills_table().unwrap_err();

    let SettingsError::ForbiddenTable { path: named, table } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(named, &path);
    assert_eq!(table, "mcp");
    assert!(error.to_string().contains(path.to_str().unwrap()));
    assert!(error.to_string().contains("[mcp]"));
}

#[test]
fn a_top_level_key_is_refused_in_a_project_file_too() {
    let project = project();
    fs::write(project.root.config_file(), "other = 1\n").unwrap();
    let error = ConfigFile::local(&project.root).read_skills_table().unwrap_err();
    assert!(
        matches!(error, SettingsError::ForbiddenTable { ref table, .. } if table == "other"),
        "{error:?}"
    );
}

#[test]
fn the_global_file_may_carry_other_tables() {
    let project = project();
    let global = project.root.path().join("global.toml");
    fs::write(&global, "[mcp.servers.x]\nurl = \"u\"\n[skills]\nmode = \"copy\"\n").unwrap();

    let table = ConfigFile::global(&GlobalConfigLocation::Default(global))
        .read_skills_table()
        .unwrap()
        .unwrap();

    assert_eq!(table["mode"].as_str(), Some("copy"));
}

#[test]
fn a_file_without_a_skills_table_reads_as_empty() {
    let project = project();
    fs::write(project.root.config_file(), "").unwrap();
    let table = ConfigFile::local(&project.root).read_skills_table().unwrap().unwrap();
    assert!(table.is_empty());
}

#[test]
fn a_skills_entry_that_is_not_a_table_is_a_parse_error() {
    let project = project();
    fs::write(project.root.config_file(), "skills = 3\n").unwrap();
    let error = ConfigFile::local(&project.root).read_skills_table().unwrap_err();
    assert!(matches!(error, SettingsError::Parse { .. }), "{error:?}");
}

#[test]
fn a_file_over_the_size_limit_is_refused() {
    let project = project();
    fs::write(project.root.config_file(), format!("# {}\n", "x".repeat(262_144))).unwrap();
    let error = ConfigFile::local(&project.root).read_text().unwrap_err();
    assert!(matches!(error, SettingsError::TooLarge(_)), "{error:?}");
    assert!(error.to_string().contains("exceeds maximum size of 262144 bytes"));
}

#[test]
fn a_project_file_that_links_outside_the_project_is_refused() {
    let project = project();
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("elsewhere.toml");
    fs::write(&target, "[skills]\nmode = \"copy\"\n").unwrap();
    symlink(&target, project.root.config_file()).unwrap();

    let error = ConfigFile::local(&project.root).read_text().unwrap_err();

    assert!(matches!(error, SettingsError::SymlinkOutside(_)), "{error:?}");
    assert!(error
        .to_string()
        .contains("local config symlink points outside the project directory"));
}

#[test]
fn a_project_file_that_links_inside_the_project_is_read() {
    let project = project();
    let target = project.root.path().join("shared.toml");
    fs::write(&target, "[skills]\nmode = \"copy\"\n").unwrap();
    symlink(&target, project.root.config_file()).unwrap();

    assert!(ConfigFile::local(&project.root).read_skills_table().unwrap().is_some());
}

#[test]
fn writing_replaces_the_file_with_owner_only_permissions() {
    let project = project();
    let file = ConfigFile::local(&project.root);

    file.write("[skills]\nmode = \"copy\"\n").unwrap();
    file.write("[skills]\nmode = \"auto\"\n").unwrap();

    assert_eq!(fs::read_to_string(file.path()).unwrap(), "[skills]\nmode = \"auto\"\n");
    assert_eq!(fs::metadata(file.path()).unwrap().permissions().mode() & 0o777, 0o600);
    let leftovers: Vec<PathBuf> = fs::read_dir(file.path().parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(leftovers, [file.path().to_path_buf()]);
}

#[test]
fn writing_creates_missing_directories() {
    let dir = tempfile::tempdir().unwrap();
    let root = ProjectRoot::new(fs::canonicalize(dir.path()).unwrap());
    let file = ConfigFile::local(&root);

    file.write("[skills]\n").unwrap();

    assert!(file.exists());
}

#[test]
fn writing_through_a_link_that_leaves_the_project_is_refused() {
    let project = project();
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("elsewhere.toml");
    fs::write(&target, "").unwrap();
    symlink(&target, project.root.config_file()).unwrap();

    let error = ConfigFile::local(&project.root).write("[skills]\n").unwrap_err();

    assert!(matches!(error, SettingsError::SymlinkOutside(_)), "{error:?}");
    assert_eq!(fs::read_to_string(&target).unwrap(), "");
}

#[test]
fn writing_through_a_link_updates_the_file_it_points_at() {
    let dir = tempfile::tempdir().unwrap();
    let real = fs::canonicalize(dir.path()).unwrap().join("real.toml");
    let link = fs::canonicalize(dir.path()).unwrap().join("link.toml");
    fs::write(&real, "").unwrap();
    symlink(&real, &link).unwrap();

    ConfigFile::global(&GlobalConfigLocation::Explicit(link.clone()))
        .write("[skills]\n")
        .unwrap();

    assert_eq!(fs::read_to_string(&real).unwrap(), "[skills]\n");
    assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
}

#[test]
fn the_lock_is_held_while_the_body_runs_and_released_after() {
    let project = project();
    let file = ConfigFile::local(&project.root);
    let lock_path = project.root.path().join(".config/trg/config.toml.lock");

    file.locked(|| {
        assert!(lock_path.exists());
        Ok(())
    })
    .unwrap();

    assert!(!lock_path.exists());
    file.locked(|| Ok(())).unwrap();
}

#[test]
fn a_stale_lock_is_taken_over() {
    let project = project();
    let file = ConfigFile::local(&project.root);
    let lock_path = project.root.path().join(".config/trg/config.toml.lock");
    fs::write(&lock_path, "").unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(&lock_path)
        .unwrap()
        .set_modified(old)
        .unwrap();

    file.locked(|| Ok(())).unwrap();

    assert!(!lock_path.exists());
}

#[test]
fn a_lock_that_cannot_be_held_is_a_busy_error() {
    let project = project();
    let file = ConfigFile::local(&project.root);
    let lock_path = project.root.path().join(".config/trg/config.toml.lock");
    fs::create_dir(&lock_path).unwrap();

    let error = file.locked(|| Ok(())).unwrap_err();

    assert!(matches!(&error, SettingsError::LockBusy(path) if path == &lock_path));
    assert_eq!(error.code(), "SKILLS_CONFIG_LOCK_BUSY");
}
