use std::cmp::Ordering;

use super::*;

fn put(path: &Path, content: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn legacy_tree(dir: &Path) {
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

#[test]
fn legacy_hash_matches_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    legacy_tree(dir.path());
    assert_eq!(
        compute_legacy_skill_folder_hash(dir.path()).unwrap().as_str(),
        "c819134e9b61a52acedcbb3b8ffc7622f6c9fdbb833e613e18538c89d6f8aa68",
        "unframed hash with collation order, skipping .git and node_modules"
    );
}

#[test]
fn collation_orders_punctuation_digits_then_letters_ignoring_case() {
    assert_eq!(collate("a-b", "a.b"), Ordering::Less, "hyphen before dot");
    assert_eq!(collate("a.b", "a0"), Ordering::Less, "punctuation before digits");
    assert_eq!(collate("a9", "ab"), Ordering::Less, "digits before letters");
    assert_eq!(collate("apple", "Zebra"), Ordering::Less, "case is ignored first");
    assert_eq!(collate("a", "A"), Ordering::Less, "lowercase wins a tie");
    assert_eq!(
        collate("sub/b", "sub_x/c"),
        Ordering::Greater,
        "underscore sorts before slash"
    );
}
