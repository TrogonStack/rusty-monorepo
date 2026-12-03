//! `trg mcp list`: every configured MCP server and whether it is signed in.
//!
//! Reads the stored credentials and nothing else: no request reaches an
//! OAuth provider or an MCP server, so a token that has expired is reported as
//! expired rather than refreshed. `trg mcp auth login` is what finds out
//! whether an expired one can still be refreshed.

mod constants;
use constants::UNRESOLVED_URL;

use std::time::{SystemTime, UNIX_EPOCH};

use clap::Args;
use oauth2::TokenResponse;
use rmcp::transport::auth::{CredentialStore, StoredCredentials};
use serde::Serialize;

use super::auth::format_duration;
use crate::config::{self, ListedMcpServer};
use crate::exit_code::ExitCode;
use crate::oauth::store::OAuthCredentialStore;
use crate::output::{print_json, OutputFormat};
use crate::secrets::{Backend, Registry};

#[derive(Args, Debug, Clone)]
pub struct ListArgs {
    /// Output format. Neither format emits a token or the part of a URL that
    /// could hold one.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub output_format: OutputFormat,
}

/// What is stored for one server, as far as the store alone can say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum AuthState {
    /// A static `Authorization` header is configured, so OAuth is never used.
    NoAuth,
    LoggedOut,
    Valid {
        /// `None` when the provider never advertised a lifetime.
        expires_in: Option<u64>,
    },
    Expired {
        refresh_token: bool,
    },
    /// Reading the credential failed. Kept to the one row.
    Unreadable(String),
}

impl AuthState {
    fn code(&self) -> &'static str {
        match self {
            Self::NoAuth => "no_auth",
            Self::LoggedOut => "logged_out",
            Self::Valid { .. } => "valid",
            Self::Expired { .. } => "expired",
            Self::Unreadable(_) => "error",
        }
    }

    fn describe(&self) -> String {
        match self {
            Self::NoAuth => "no auth".to_string(),
            Self::LoggedOut => "logged out".to_string(),
            Self::Valid { expires_in: Some(secs) } => format!("valid (expires in {})", format_duration(*secs)),
            Self::Valid { expires_in: None } => "valid".to_string(),
            Self::Expired { refresh_token: true } => "expired (refresh token present)".to_string(),
            Self::Expired { refresh_token: false } => "expired".to_string(),
            Self::Unreadable(error) => format!("error: {error}"),
        }
    }
}

/// Classifies a loaded credential against `now` (seconds since the epoch).
pub(super) fn classify(stored: Option<&StoredCredentials>, now: u64) -> AuthState {
    let Some(token) = stored.and_then(|stored| stored.token_response.as_ref().map(|token| (stored, token))) else {
        return AuthState::LoggedOut;
    };
    let (stored, token) = token;

    let remaining = match (token.expires_in(), stored.token_received_at) {
        (Some(lifetime), Some(received_at)) => Some(lifetime.as_secs().saturating_sub(now.saturating_sub(received_at))),
        _ => None,
    };
    match remaining {
        Some(0) => AuthState::Expired {
            refresh_token: token.refresh_token().is_some(),
        },
        expires_in => AuthState::Valid { expires_in },
    }
}

async fn auth_state(server: &ListedMcpServer, registry: &Registry, now: u64) -> AuthState {
    if server.static_authorization {
        return AuthState::NoAuth;
    }
    match registry.for_server(&server.name, server.secrets.as_deref()) {
        Ok(backend) => stored_state(backend, &server.name, now).await,
        Err(e) => AuthState::Unreadable(e.to_string()),
    }
}

pub(super) async fn stored_state(backend: Backend, name: &str, now: u64) -> AuthState {
    let paths = backend
        .credential_path(name)
        .and_then(|primary| backend.shared_credential_path(name).map(|shared| (primary, shared)));
    let (cred_path, fallback) = match paths {
        Ok(paths) => paths,
        Err(e) => return AuthState::Unreadable(e.to_string()),
    };

    let store = OAuthCredentialStore::new(backend, cred_path, name, fallback);
    let failure = store.failure();
    match store.load().await {
        Ok(stored) => classify(stored.as_ref(), now),
        Err(e) => AuthState::Unreadable(failure.take().unwrap_or_else(|| e.to_string())),
    }
}

struct Row {
    name: String,
    url: Option<String>,
    state: AuthState,
}

pub async fn list(config_path: &std::path::Path, args: &ListArgs) -> ExitCode {
    let (servers, secrets) = match config::list_mcp_servers(config_path) {
        Ok(listed) => listed,
        Err(e) => return report_failure(&e.to_string(), args.output_format),
    };
    let registry = Registry::new(secrets);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut rows = Vec::with_capacity(servers.len());
    for server in servers {
        let state = auth_state(&server, &registry, now).await;
        rows.push(Row {
            name: server.name,
            url: server.url,
            state,
        });
    }
    report(&rows, args.output_format)
}

#[derive(Serialize)]
struct ServerDocument<'a> {
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<&'a str>,
    auth: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_in_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    refresh_token_present: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'a str>,
}

#[derive(Serialize)]
struct ListDocument<'a> {
    servers: Vec<ServerDocument<'a>>,
}

fn document(rows: &[Row]) -> ListDocument<'_> {
    let servers = rows
        .iter()
        .map(|row| ServerDocument {
            name: &row.name,
            url: row.url.as_deref(),
            auth: row.state.code(),
            expires_in_seconds: match row.state {
                AuthState::Valid { expires_in } => expires_in,
                _ => None,
            },
            refresh_token_present: match row.state {
                AuthState::Expired { refresh_token } => Some(refresh_token),
                _ => None,
            },
            error: match &row.state {
                AuthState::Unreadable(error) => Some(error),
                _ => None,
            },
        })
        .collect();
    ListDocument { servers }
}

/// Left-aligned columns, each as wide as its widest cell, and no trailing
/// spaces on the last one.
fn table(rows: &[Row]) -> String {
    let cells: Vec<[String; 3]> = std::iter::once(["NAME".to_string(), "URL".to_string(), "AUTH".to_string()])
        .chain(rows.iter().map(|row| {
            [
                row.name.clone(),
                row.url.clone().unwrap_or_else(|| UNRESOLVED_URL.to_string()),
                row.state.describe(),
            ]
        }))
        .collect();
    let width = |column: usize| cells.iter().map(|row| row[column].chars().count()).max().unwrap_or(0);
    let (name_width, url_width) = (width(0), width(1));

    cells
        .iter()
        .map(|[name, url, auth]| format!("{name:<name_width$}  {url:<url_width$}  {auth}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
fn report(rows: &[Row], format: OutputFormat) -> ExitCode {
    if format.is_json() {
        return print_json(&document(rows), ExitCode::Success);
    }
    if rows.is_empty() {
        eprintln!("no [mcp.servers] configured");
        return ExitCode::Success;
    }
    println!("{}", table(rows));
    ExitCode::Success
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
fn report_failure(message: &str, format: OutputFormat) -> ExitCode {
    if format.is_json() {
        #[derive(Serialize)]
        struct FailureDocument<'a> {
            error: &'a str,
        }
        return print_json(&FailureDocument { error: message }, ExitCode::Failed);
    }
    eprintln!("{message}");
    ExitCode::Failed
}

#[cfg(test)]
#[path = "list_tests.rs"]
mod tests;
