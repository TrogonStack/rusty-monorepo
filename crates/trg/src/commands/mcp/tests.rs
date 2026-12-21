use super::*;
use clap::Parser;

#[derive(Parser)]
struct TestCli {
    #[command(subcommand)]
    command: McpCommands,
}

fn parse(args: &[&str]) -> McpCommands {
    TestCli::try_parse_from(std::iter::once("trg").chain(args.iter().copied()))
        .expect("parse")
        .command
}

#[test]
fn proxy_and_login_reach_the_endpoint() {
    assert!(parse(&["proxy", "--server", "x"]).needs_endpoint());
    assert!(parse(&["auth", "login", "--server", "x"]).needs_endpoint());
}

/// The two commands that recover from a credential that will not load must
/// not need a var's backend to be reachable first.
#[test]
fn status_and_logout_do_not_reach_the_endpoint() {
    assert!(!parse(&["auth", "status", "--server", "x"]).needs_endpoint());
    assert!(!parse(&["auth", "logout", "--server", "x"]).needs_endpoint());
}

fn backend() -> Backend {
    Backend::Fake(crate::secrets::fake::FakeBackend::new())
}

fn path() -> SecretPath {
    SecretPath::parse("mcp/x").expect("path")
}

fn profile() -> ResolvedMcpServer {
    ResolvedMcpServer {
        secrets: None,
        url: secrecy::SecretString::from("https://example.com/mcp".to_string()),
        transport: None,
        max_disconnected_time: None,
        initial_retry_interval: None,
        override_protocol_version: None,
        http_headers: std::collections::HashMap::new(),
    }
}

#[test]
fn a_credentials_only_context_names_the_server_it_has_no_endpoint_for() {
    let ctx = McpContext::credentials_only("x".to_string(), backend(), path(), None);
    let err = ctx.endpoint().expect_err("no endpoint");
    assert!(err.to_string().contains('x'), "{err}");
}

#[test]
fn an_endpoint_context_hands_its_endpoint_back() {
    let ctx = McpContext::with_endpoint("x".to_string(), backend(), path(), None, profile());
    assert!(ctx.endpoint().is_ok());
}

/// `list` answers about every server, so it has none to wire and needs no
/// endpoint.
#[test]
fn list_names_no_server_and_needs_no_endpoint() {
    let command = parse(&["list"]);

    assert_eq!(command.server_name(), None);
    assert!(!command.needs_endpoint());
    assert_eq!(parse(&["proxy", "--server", " x "]).server_name(), Some("x"));
}

/// The gateway serves every server, so it names none and wires none at
/// startup, whatever it is asked to do.
#[test]
fn serve_names_no_server_and_needs_no_endpoint() {
    for args in [
        &["serve"][..],
        &["serve", "--listen", "127.0.0.1:7878"],
        &["serve", "install"],
        &["serve", "status", "--output-format", "json"],
        &["serve", "uninstall"],
    ] {
        let command = parse(args);
        assert_eq!(command.server_name(), None, "{args:?}");
        assert!(!command.needs_endpoint(), "{args:?}");
    }
}

#[test]
fn serve_refuses_a_listen_address_that_is_not_loopback() {
    let refused = TestCli::try_parse_from(["trg", "serve", "--listen", "0.0.0.0:7878"]);

    assert!(refused.is_err());
}
