use std::fs;

use secrecy::ExposeSecret as _;
use tempfile::tempdir;

use super::*;

const BACKEND: &str = "[secrets.backends.local]\nkind = \"keychain\"\n";

fn load(text: &str) -> Result<PendingServe, ConfigError> {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("config.toml");
    fs::write(&path, text).expect("write config");
    load_serve_at(&path)
}

#[test]
fn a_token_read_from_the_environment_resolves() {
    let pending = load("[mcp.serve]\nlisten = \"127.0.0.1:7878\"\ntoken = { env = \"TRG_SERVE_TOKEN\" }\n")
        .expect("valid section");
    assert_eq!(pending.listen(None).expect("listen").to_string(), "127.0.0.1:7878");
    let token = pending
        .finish_with_env(&FetchedSecrets::new(), &|name| {
            (name == "TRG_SERVE_TOKEN").then(|| "s3cret".to_string())
        })
        .expect("token")
        .expect("configured");
    assert_eq!(token.expose_secret(), "s3cret");
}

#[test]
fn a_token_read_from_a_backend_is_fetched_before_it_resolves() {
    let pending = load(&format!(
        "{BACKEND}[mcp.serve]\nlisten = \"127.0.0.1:7878\"\ntoken = {{ backend = \"local\", path = \"trg/serve\", key = \"token\" }}\n"
    ))
    .expect("valid section");
    assert_eq!(pending.secret_vars().len(), 1);
}

#[test]
fn a_token_written_into_the_file_is_refused() {
    let error = load("[mcp.serve]\nlisten = \"127.0.0.1:7878\"\ntoken = \"hunter2\"\n").expect_err("plaintext");
    assert!(matches!(error, ConfigError::ServeTokenLiteral), "{error}");
    assert!(!error.to_string().contains("hunter2"), "{error}");
}

#[test]
fn without_a_token_the_gateway_asks_for_none() {
    let pending = load("[mcp.serve]\nlisten = \"127.0.0.1:7878\"\n").expect("no token is valid");
    assert!(pending.secret_vars().is_empty());
    let token = pending
        .finish_with_env(&FetchedSecrets::new(), &|_| None)
        .expect("nothing to resolve");
    assert!(token.is_none());
}

#[test]
fn an_empty_token_is_refused() {
    let pending = load("[mcp.serve]\nlisten = \"127.0.0.1:7878\"\ntoken = { env = \"T\" }\n").expect("section");
    let error = pending
        .finish_with_env(&FetchedSecrets::new(), &|_| Some("  ".to_string()))
        .expect_err("blank");
    assert!(matches!(error, ConfigError::ServeTokenEmpty), "{error}");
}

#[test]
fn a_listen_address_that_is_not_loopback_is_refused_while_parsing() {
    let error = load("[mcp.serve]\nlisten = \"0.0.0.0:7878\"\ntoken = { env = \"T\" }\n").expect_err("public bind");
    assert!(matches!(error, ConfigError::Toml(_)), "{error}");
    assert!(error.to_string().contains("not a loopback address"), "{error}");
}

#[test]
fn the_flag_overrides_the_configured_address_and_one_of_them_is_required() {
    let configured = load("[mcp.serve]\nlisten = \"127.0.0.1:7878\"\ntoken = { env = \"T\" }\n").expect("section");
    let flag: LoopbackAddr = "127.0.0.1:9000".parse().expect("loopback");
    assert_eq!(configured.listen(Some(flag)).expect("flag wins"), flag);

    let neither = load("[mcp.serve]\ntoken = { env = \"T\" }\n").expect("section");
    assert!(matches!(neither.listen(None), Err(ConfigError::ServeListenMissing)));
    assert_eq!(neither.listen(Some(flag)).expect("flag alone"), flag);
}

#[test]
fn a_config_without_the_section_says_so() {
    let error = load("[mcp.servers.x]\nurl = \"https://example.com/mcp\"\n").expect_err("no section");
    assert!(matches!(error, ConfigError::NoServeSection), "{error}");
}

#[test]
fn the_serve_section_does_not_disturb_loading_a_server() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("config.toml");
    fs::write(
        &path,
        "[mcp.serve]\nlisten = \"127.0.0.1:7878\"\ntoken = { env = \"T\" }\n[mcp.servers.x]\nurl = \"https://example.com/mcp\"\n",
    )
    .expect("write config");
    crate::config::load_mcp_at(&path, "x").expect("server still loads");
}

#[test]
fn a_token_whose_env_var_has_a_default_is_refused_like_a_literal() {
    let error = load("[mcp.serve]\nlisten = \"127.0.0.1:7878\"\ntoken = { env = \"T\", default = \"hunter2\" }\n")
        .expect_err("a default is a token in the file");
    assert!(matches!(error, ConfigError::ServeTokenLiteral), "{error}");
    assert!(!error.to_string().contains("hunter2"), "{error}");
}

#[test]
fn a_token_with_surrounding_whitespace_is_refused_with_the_fix() {
    let pending = load("[mcp.serve]\nlisten = \"127.0.0.1:7878\"\ntoken = { env = \"T\" }\n").expect("section");
    let error = pending
        .finish_with_env(&FetchedSecrets::new(), &|_| Some(" s3cret\n".to_string()))
        .expect_err("whitespace");
    assert!(matches!(error, ConfigError::ServeTokenWhitespace), "{error}");
    assert!(error.to_string().contains("remove the whitespace"), "{error}");
}

/// Only the gateway reads `[mcp.serve]`, so a mistake there must not stop a
/// proxy, an auth command or a listing from loading the same file.
#[test]
fn a_malformed_serve_table_does_not_stop_commands_that_do_not_use_the_gateway() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("config.toml");
    fs::write(
        &path,
        "[mcp.serve]\nlisten = \"0.0.0.0:0\"\ntoken = 7\nsurprise = true\n[mcp.servers.x]\nurl = \"https://example.com/mcp\"\n",
    )
    .expect("write config");

    crate::config::load_mcp_at(&path, "x").expect("proxy path loads");
    crate::config::list_mcp_servers(&path).expect("list loads");
    let error = load_serve_at(&path).expect_err("the gateway itself still refuses it");
    assert!(!matches!(error, ConfigError::NoServeSection), "{error}");
}
