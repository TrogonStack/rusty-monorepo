use super::*;

#[test]
fn nats_url_rejects_non_nats_schemes() {
    assert!(NatsUrl::parse("http://host:4222").is_err());
}

#[test]
fn nats_url_debug_redacts_userinfo() {
    let url = NatsUrl::parse("nats://alice:secret@host:4222").unwrap();

    let debug = format!("{url:?}");
    assert!(debug.contains("<redacted>"));
    assert!(!debug.contains("secret"));
}

#[test]
fn split_userinfo_ends_at_the_last_at_sign_of_the_authority() {
    assert_eq!(
        split_userinfo("nats://u:p@ss@host:4222"),
        ("nats://host:4222".to_owned(), Some("u:p@ss"))
    );
}

#[test]
fn split_userinfo_ignores_at_signs_after_the_authority() {
    assert_eq!(
        split_userinfo("ws://host:80/a@b"),
        ("ws://host:80/a@b".to_owned(), None)
    );
    assert_eq!(split_userinfo("host:4222?x=a@b"), ("host:4222?x=a@b".to_owned(), None));
}

#[test]
fn decode_handles_escapes_and_stray_percent_signs() {
    assert_eq!(decode_userinfo("a%40b%2Fc"), "a@b/c");
    assert_eq!(decode_userinfo("100%"), "100%");
    assert_eq!(decode_userinfo("%zz%4"), "%zz%4");
    assert_eq!(decode_userinfo("%C3%A9"), "\u{e9}");
    assert_eq!(decode_userinfo("%ff"), "\u{fffd}");
}

#[test]
fn strip_userinfo_without_any_returns_servers_unchanged() {
    let (servers, auth) = strip_userinfo(vec!["a:1".into(), "nats://b:2".into()]);

    assert_eq!(servers, vec!["a:1", "nats://b:2"]);
    assert!(matches!(auth, Ok(None)));
}

#[test]
fn strip_userinfo_reports_conflicts() {
    let (_, auth) = strip_userinfo(vec!["x@a:1".into(), "y@b:1".into()]);

    assert!(matches!(auth, Err(ConflictingUrlCredentials)));
}

#[test]
fn strip_userinfo_accepts_equivalent_percent_encoding() {
    let (servers, auth) = strip_userinfo(vec![
        "nats://alice:p%40ss@a:4222".into(),
        "nats://alice:p@ss@b:4222".into(),
    ]);

    assert_eq!(servers, vec!["nats://a:4222", "nats://b:4222"]);
    assert_eq!(auth, Ok(Some("alice:p@ss".to_owned())));
}

#[test]
fn strip_userinfo_lets_servers_without_userinfo_share_the_others() {
    let (servers, auth) = strip_userinfo(vec!["x@a:1".into(), "b:1".into()]);

    assert_eq!(servers, vec!["a:1", "b:1"]);
    assert_eq!(auth, Ok(Some("x".to_owned())));
}
