use axum::http::HeaderValue;

use super::*;

fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        map.insert(*name, HeaderValue::from_str(value).expect("header value"));
    }
    map
}

fn token() -> LocalToken {
    LocalToken::new(&SecretString::from("right".to_string()))
}

#[test]
fn loopback_hosts_and_origins_pass() {
    for host in ["127.0.0.1:7878", "localhost:7878", "[::1]:7878", "LOCALHOST"] {
        assert_eq!(check_origin(&headers(&[("host", host)])), Ok(()), "{host}");
    }
    let local_origin = headers(&[("host", "127.0.0.1:7878"), ("origin", "http://localhost:3000")]);
    assert_eq!(check_origin(&local_origin), Ok(()));
}

#[test]
fn a_rebound_host_is_refused() {
    let rebound = headers(&[("host", "evil.example.com:7878")]);
    assert!(matches!(check_origin(&rebound), Err(Rejection::Forbidden(_))));
    assert!(matches!(check_origin(&HeaderMap::new()), Err(Rejection::Forbidden(_))));
}

#[test]
fn a_foreign_or_opaque_origin_is_refused() {
    for origin in ["https://evil.example.com", "null", "http://127.0.0.1.evil.example.com"] {
        let request = headers(&[("host", "127.0.0.1:7878"), ("origin", origin)]);
        assert!(
            matches!(check_origin(&request), Err(Rejection::Forbidden(_))),
            "{origin}"
        );
    }
}

#[test]
fn only_the_exact_token_passes() {
    let token = token();
    assert_eq!(
        check_bearer(&headers(&[("authorization", "Bearer right")]), &token),
        Ok(())
    );
    assert_eq!(
        check_bearer(&headers(&[("authorization", "bearer right")]), &token),
        Ok(())
    );
    for bad in ["Bearer wrong", "Bearer right2", "Bearer ", "right", "Basic right"] {
        assert_eq!(
            check_bearer(&headers(&[("authorization", bad)]), &token),
            Err(Rejection::Unauthorized),
            "{bad}"
        );
    }
    assert_eq!(check_bearer(&HeaderMap::new(), &token), Err(Rejection::Unauthorized));
}
