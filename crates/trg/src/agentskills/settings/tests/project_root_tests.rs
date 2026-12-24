use std::fs;

use crate::agentskills::settings::project_root::ProjectRoot;

fn canonical(path: &std::path::Path) -> std::path::PathBuf {
    fs::canonicalize(path).unwrap()
}

#[test]
fn the_nearest_ancestor_with_a_project_config_dir_wins() {
    let dir = tempfile::tempdir().unwrap();
    let outer = canonical(dir.path());
    let inner = outer.join("a/b");
    fs::create_dir_all(inner.join("c/d")).unwrap();
    fs::create_dir_all(outer.join(".config/trg")).unwrap();
    fs::create_dir_all(inner.join(".config/trg")).unwrap();
    fs::create_dir_all(outer.join(".git")).unwrap();

    let root = ProjectRoot::discover(&inner.join("c/d"), &outer.join("elsewhere/trg/config.toml"));

    assert_eq!(root.path(), inner);
    assert_eq!(root.config_file(), inner.join(".config/trg/config.toml"));
}

#[test]
fn without_a_config_dir_the_git_top_level_is_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let top = canonical(dir.path());
    fs::create_dir_all(top.join("src/deep")).unwrap();
    fs::create_dir_all(top.join(".git")).unwrap();

    let root = ProjectRoot::discover(&top.join("src/deep"), &top.join("nowhere/config.toml"));

    assert_eq!(root.path(), top);
}

#[test]
fn a_git_worktree_marker_file_counts_too() {
    let dir = tempfile::tempdir().unwrap();
    let top = canonical(dir.path());
    fs::create_dir_all(top.join("sub")).unwrap();
    fs::write(top.join(".git"), "gitdir: /elsewhere\n").unwrap();

    assert_eq!(
        ProjectRoot::discover(&top.join("sub"), &top.join("x/config.toml")).path(),
        top
    );
}

#[test]
fn with_neither_the_working_directory_is_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = canonical(dir.path()).join("plain");
    fs::create_dir_all(&cwd).unwrap();

    let root = ProjectRoot::discover(&cwd, &cwd.join("nowhere/config.toml"));

    assert_eq!(root.path(), cwd);
}

#[test]
fn the_global_config_directory_is_not_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let home = canonical(dir.path());
    fs::create_dir_all(home.join(".config/trg")).unwrap();
    fs::create_dir_all(home.join("work/app")).unwrap();
    fs::create_dir_all(home.join("work/.git")).unwrap();

    let root = ProjectRoot::discover(&home.join("work/app"), &home.join(".config/trg/config.toml"));

    assert_eq!(root.path(), home.join("work"));
}

#[test]
fn a_project_with_its_own_config_dir_under_a_global_one_is_still_found() {
    let dir = tempfile::tempdir().unwrap();
    let home = canonical(dir.path());
    fs::create_dir_all(home.join(".config/trg")).unwrap();
    fs::create_dir_all(home.join("app/.config/trg")).unwrap();

    let root = ProjectRoot::discover(&home.join("app"), &home.join(".config/trg/config.toml"));

    assert_eq!(root.path(), home.join("app"));
}
