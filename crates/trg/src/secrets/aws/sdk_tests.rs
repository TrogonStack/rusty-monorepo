use super::credential_endpoint;

#[test]
fn only_commercial_credential_service_hosts_are_accepted() {
    for uri in [
        "https://sts.ap-south-1.amazonaws.com/",
        "https://portal.sso.eu-west-1.amazonaws.com/federation/credentials",
        "https://oidc.us-west-2.amazonaws.com/token",
    ] {
        assert!(credential_endpoint(uri), "rejecting legitimate endpoint {uri}");
    }
    for uri in [
        "http://sts.us-east-1.amazonaws.com/",
        "https://sts.us-east-1.amazonaws.com:443/",
        "https://portal.sso.eu-west-1.amazonaws.com.invalid/",
        "https://attacker@oidc.us-east-1.amazonaws.com/",
        "https://evil.sts.us-east-1.amazonaws.com/",
        "https://sts.invalid.amazonaws.com/",
        "https://s3.us-east-1.amazonaws.com/",
        "https://127.0.0.1/",
    ] {
        assert!(!credential_endpoint(uri), "unexpected endpoint {uri}");
    }
}
