use std::os::unix::fs::symlink;

use super::*;

fn put(path: &Path, content: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn basic_tree(dir: &Path) {
    put(&dir.join("SKILL.md"), b"---\r\nname: a\r\n---\r\nbody\r\n");
    put(&dir.join("bin.dat"), b"\x00\r\n\xff");
    put(&dir.join("latin.txt"), b"caf\xe9\r\nx\r\r\n");
    put(&dir.join("metadata.json"), b"{}");
    put(&dir.join("nested/deep/file.txt"), b"deep");
    put(&dir.join("nested/metadata.json"), b"{}");
    put(&dir.join(".git/config"), b"cfg");
    put(&dir.join("__pycache__/x.pyc"), b"pyc");
    put(&dir.join("__pypackages__/y"), b"pkgs");
    put(&dir.join("node_modules/pkg/index.js"), b"js");
    put(&dir.join("Zeta.txt"), b"z");
    put(&dir.join("alpha.txt"), b"a");
    put(&dir.join("\u{fc}n\u{ef}.txt"), b"unicode\n");
    put(&dir.join("empty.txt"), b"");
}

fn link_tree(base: &Path) -> PathBuf {
    let dir = base.join("skill");
    put(&dir.join("SKILL.md"), b"skill");
    put(&dir.join("shared/a.txt"), b"shared-a");
    put(&dir.join(".git/config"), b"cfg");
    put(&base.join("outside.txt"), b"outside");
    symlink("shared", dir.join("link_in")).unwrap();
    symlink("SKILL.md", dir.join("link_file")).unwrap();
    symlink("../outside.txt", dir.join("link_out")).unwrap();
    symlink(".git/config", dir.join("link_git")).unwrap();
    symlink("missing", dir.join("broken")).unwrap();
    symlink("..", dir.join("shared/up")).unwrap();
    symlink("shared", dir.join("__pycache__")).unwrap();
    symlink("SKILL.md", dir.join("metadata.json")).unwrap();
    dir
}

fn clone_tree(base: &Path) -> (PathBuf, PathBuf) {
    let clone = base.join("clone");
    put(&clone.join(".git/HEAD"), b"ref");
    put(&clone.join("common/x.txt"), b"common");
    put(&clone.join("skills/s/SKILL.md"), b"s");
    let skill = clone.join("skills/s");
    symlink("../../common/x.txt", skill.join("linked.txt")).unwrap();
    symlink("../../common", skill.join("linkdir")).unwrap();
    (clone, skill)
}

fn folder_hash(dir: &Path) -> String {
    compute_skill_folder_hash(dir, &CloneRoots::default())
        .unwrap()
        .as_str()
        .to_string()
}

#[test]
fn folder_hash_matches_the_reference_for_a_mixed_tree() {
    let dir = tempfile::tempdir().unwrap();
    basic_tree(dir.path());
    assert_eq!(
        folder_hash(dir.path()),
        "ab9ffe528b0b8bfd6773225e67c1a939f099ce28220ec3e8c6ff353a09226039",
        "crlf, nul, excluded names, nesting and non-ascii paths"
    );
}

#[test]
fn skill_file_hash_matches_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    basic_tree(dir.path());
    assert_eq!(
        compute_skill_file_hash(dir.path(), "SKILL.md").unwrap().as_str(),
        "e790b738755f893054539687145cbb51f8c4f9144615fbf30323ccaf5cb3d098",
        "crlf is normalized before hashing"
    );
}

#[test]
fn symlinks_are_followed_only_inside_the_skill() {
    let dir = tempfile::tempdir().unwrap();
    let skill = link_tree(dir.path());
    assert_eq!(
        folder_hash(&skill),
        "84bb216e268e583ceefeba8b8d218b70ac9ba6dc0b075d9cd5547cc4648e56a9",
        "in-root links, outside links, .git links, broken links, cycles and excluded names"
    );
}

#[test]
fn clone_roots_widen_the_symlink_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let (clone, skill) = clone_tree(dir.path());
    assert_eq!(
        folder_hash(&skill),
        "703c79fe655e515c6ab57d1c36c0c96315d14b160bbf0e022a079d0a3fba139c",
        "links out of the skill are dropped without a clone root"
    );
    let mut clones = CloneRoots::default();
    clones.mark(&clone);
    assert_eq!(
        compute_skill_folder_hash(&skill, &clones).unwrap().as_str(),
        "105430f1e840f8ce31c5c8bc7f0c68e052f59c2b5ccce5eac389db75875f8688",
        "links within the clone are followed"
    );
}

#[test]
fn a_missing_directory_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        compute_skill_folder_hash(&dir.path().join("nope"), &CloneRoots::default()).is_err(),
        "no such dir"
    );
}

#[test]
fn exclusions_apply_to_names_and_paths() {
    assert!(is_excluded("metadata.json", false), "metadata file");
    assert!(
        is_excluded("metadata.json", true),
        "the metadata name is excluded for directories too"
    );
    assert!(is_excluded(".git", true), "git dir");
    assert!(!is_excluded(".git", false), ".git file is not excluded");
    assert!(is_excluded_path("a/__pycache__/x.pyc"), "nested cache dir");
    assert!(is_excluded_path("a/metadata.json"), "nested metadata file");
    assert!(!is_excluded_path("a/b.txt"), "ordinary file");
}

#[test]
fn line_endings_normalize_only_text_files() {
    assert_eq!(
        normalize_line_endings(b"a\r\nb\r\r\n"),
        b"a\nb\r\n".to_vec(),
        "crlf pairs only"
    );
    assert_eq!(
        normalize_line_endings(b"a\0\r\n"),
        b"a\0\r\n".to_vec(),
        "nul keeps crlf"
    );
}

#[test]
fn link_targets_must_stay_inside_and_avoid_git() {
    let root = Path::new("/r");
    assert!(is_allowed_link_target(root, Path::new("/r/a/b")), "inside");
    assert!(is_allowed_link_target(root, root), "the root itself");
    assert!(!is_allowed_link_target(root, Path::new("/x/a")), "outside");
    assert!(
        !is_allowed_link_target(root, Path::new("/r/.GIT/config")),
        "git, any case"
    );
}
