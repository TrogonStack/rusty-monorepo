use super::*;

#[test]
fn sources_inside_the_root_become_relative() {
    let root = Path::new("/work/proj");
    assert_eq!(
        portable_local_source("/work/proj/skills/a", root),
        "./skills/a",
        "nested"
    );
    assert_eq!(portable_local_source("/work/proj", root), ".", "the root itself");
}

#[test]
fn sources_outside_the_root_climb_with_dot_dot() {
    let root = Path::new("/work/proj");
    assert_eq!(portable_local_source("/work/other/a", root), "../other/a", "sibling");
}

#[test]
fn relative_sources_resolve_against_the_root() {
    let root = Path::new("/work/proj");
    assert_eq!(
        resolve_local_source("skills/a", root),
        PathBuf::from("/work/proj/skills/a"),
        "relative"
    );
    assert_eq!(
        resolve_local_source("/abs/a", root),
        PathBuf::from("/abs/a"),
        "absolute"
    );
}
