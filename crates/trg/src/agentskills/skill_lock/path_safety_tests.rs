use super::*;

#[test]
fn a_child_of_the_base_is_safe() {
    assert!(
        is_path_safe(Path::new("/a/b"), Path::new("/a/b/c/d")).unwrap(),
        "descendant"
    );
    assert!(
        is_path_safe(Path::new("/a/b"), Path::new("/a/b")).unwrap(),
        "the base itself"
    );
}

#[test]
fn escapes_and_prefix_lookalikes_are_unsafe() {
    assert!(
        !is_path_safe(Path::new("/a/b"), Path::new("/a/b/../c")).unwrap(),
        "dot dot escape"
    );
    assert!(
        !is_path_safe(Path::new("/a/b"), Path::new("/a/bc")).unwrap(),
        "string prefix only"
    );
    assert!(!is_path_safe(Path::new("/a/b"), Path::new("/x")).unwrap(), "unrelated");
}

#[test]
fn dot_dot_above_the_root_is_ignored() {
    assert_eq!(
        lexical_normalize(Path::new("/../../a")),
        PathBuf::from("/a"),
        "stays at root"
    );
    assert_eq!(
        lexical_normalize(Path::new("/a/./b/../c")),
        PathBuf::from("/a/c"),
        "normalizes"
    );
}
