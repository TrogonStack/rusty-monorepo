use trogon_nats::NatsUrl;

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
