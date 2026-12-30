use trogon_nats::NatsUrl;

#[test]
fn nats_url_rejects_non_nats_schemes() {
    assert!(NatsUrl::try_from("http://host:4222").is_err());
}

#[test]
fn nats_url_debug_redacts_userinfo() {
    let url = NatsUrl::try_from("nats://alice:secret@host:4222").unwrap();

    let debug = format!("{url:?}");
    assert!(debug.contains("<redacted>"));
    assert!(!debug.contains("secret"));
}

#[test]
fn nats_url_supports_standard_conversion_traits() {
    let url = NatsUrl::try_from("nats://host:4222").unwrap();

    assert_eq!(url.as_ref(), "nats://host:4222");
    assert_eq!("nats://host:4222".parse::<NatsUrl>().unwrap(), url);
}
