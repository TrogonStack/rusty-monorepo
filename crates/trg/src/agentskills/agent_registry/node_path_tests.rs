use super::*;

#[test]
fn join_normalizes_like_node() {
    assert_eq!(join(Path::new("/h"), ".config"), Path::new("/h/.config"));
    assert_eq!(
        join(Path::new("./work"), ".agents/skills"),
        Path::new("work/.agents/skills")
    );
    assert_eq!(join(Path::new("/h"), "a/../b"), Path::new("/h/b"));
    assert_eq!(join(Path::new("$UNSET/work"), "x"), Path::new("$UNSET/work/x"));
    assert_eq!(join(Path::new("/h/"), "x//y"), Path::new("/h/x/y"));
    assert_eq!(join(Path::new("rel"), "../.."), Path::new(".."));
    assert_eq!(join(Path::new("/"), "../x"), Path::new("/x"));
}

#[test]
fn resolve_absolutizes_against_the_working_dir() {
    assert_eq!(resolve(Path::new("/w"), Path::new("a/b")), Path::new("/w/a/b"));
    assert_eq!(resolve(Path::new("/w"), Path::new("/abs/../x")), Path::new("/x"));
}

#[test]
fn only_standalone_home_prefixes_expand() {
    let home = Path::new("/home/u");
    assert_eq!(expand_home_prefix("~", home), Path::new("/home/u"));
    assert_eq!(expand_home_prefix("~/a//b", home), Path::new("/home/u/a/b"));
    assert_eq!(expand_home_prefix("~\\a\\b", home), Path::new("/home/u/a/b"));
    assert_eq!(expand_home_prefix("~bob/a", home), Path::new("~bob/a"));
    assert_eq!(expand_home_prefix("/x/~", home), Path::new("/x/~"));
}
