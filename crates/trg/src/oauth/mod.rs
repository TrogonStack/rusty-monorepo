//! OAuth 2.1 support for `trg mcp proxy`.
//!
//! Storage lives in [`store`]; the interactive browser/loopback dance lives in [`flow`].

pub mod flow;
pub mod store;
pub mod telemetry;

use http::header::AUTHORIZATION;
use oauth2::TokenResponse;
use opentelemetry_semantic_conventions::attribute::ERROR_TYPE;
use rmcp::transport::auth::{AuthError, AuthorizationManager, CredentialStore};
use secrecy::{ExposeSecret, SecretString};
use tracing::field::Empty;
use tracing::Instrument;

use crate::config::ResolvedMcpServer;
use crate::oauth::flow::{run_authorization, FlowConfig, FlowError};
use crate::oauth::store::{OAuthCredentialStore, StorageFailure};
use crate::oauth::telemetry::{auth_error_type, record_error, AuthOutcome, OAuthHttp, OAuthStep};
use crate::secrets::{Backend, SecretPath};
use crate::shell::quote_for_shell;
use crate::telemetry::semconv::trg::{MCP_AUTH_OUTCOME, MCP_SERVER_NAME};

pub enum EnsureOutcome {
    NoAuthRequired,
    AlreadyAuthorized(AuthorizationManager),
    Authorized(AuthorizationManager),
    /// A stored credential was found, could not be used or refreshed, and was
    /// replaced by running the flow again.
    Reauthorized(AuthorizationManager),
}

/// What to do with a credential that is already stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reuse {
    /// Trust it. Whether it still works is for the first request to find out.
    Accept,
    /// Use existing grants only. A shell tool request must never open a browser.
    ExistingOnly,
    /// Use it only if it yields an access token, refreshing if it has expired,
    /// and otherwise replace it by running the flow.
    Verify,
    /// Discard it and run the flow.
    Discard,
    /// Run the flow whether or not it still works, leaving it in place until
    /// the flow overwrites it.
    Replace,
}

/// Whether a stored credential can still produce an access token.
#[derive(Debug, PartialEq, Eq)]
enum StoredState {
    Usable,
    /// Expired and not refreshable: re-authorizing is the only way forward.
    Stale,
}

impl EnsureOutcome {
    pub fn auth_outcome(&self) -> AuthOutcome {
        match self {
            Self::NoAuthRequired => AuthOutcome::None,
            Self::AlreadyAuthorized(_) => AuthOutcome::AlreadyAuthorized,
            Self::Authorized(_) => AuthOutcome::Authorized,
            Self::Reauthorized(_) => AuthOutcome::Reauthorized,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EnsureError {
    /// Reported bare, and separately from [`EnsureError::Auth`], because the
    /// backend refusing a token is not an OAuth problem and naming it one sends
    /// the reader to re-authorize the wrong service.
    #[error("{0}")]
    Storage(String),

    #[error("OAuth: {0}")]
    Auth(#[from] AuthError),

    #[error("OAuth: {0}")]
    Flow(#[from] FlowError),

    /// The credential is stored but cannot produce an access token, so the
    /// first request would be refused and the host would only see the
    /// connection close. Names the command that fixes it.
    #[error(
        "OAuth credentials for `{server}` could not be refreshed ({cause}). \
         Run `trg mcp auth login --server {quoted}` to re-authorize"
    )]
    Unusable {
        server: String,
        quoted: String,
        #[source]
        cause: Box<AuthError>,
    },

    /// An access token could not be had for a reason that says nothing about
    /// the credential, such as the network being down. Re-authorizing would not
    /// help, so no command is suggested.
    #[error("could not refresh access token for `{server}`: {cause}")]
    TokenUnavailable {
        server: String,
        #[source]
        cause: Box<AuthError>,
    },

    #[error("OAuth completed but credentials are missing from the secrets backend, refusing to start")]
    MissingAfterFlow,

    #[error("OAuth login required; run `trg mcp auth login --server {quoted}`")]
    LoginRequired { quoted: String },

    /// The commands that only read or delete stored credentials never reach the
    /// endpoint, so no endpoint is resolved for them. Reaching this means a
    /// command that does reach one was wired as though it did not.
    #[error("no endpoint was resolved for `{0}`")]
    NoEndpoint(String),
}

impl EnsureError {
    pub fn error_type(&self) -> &'static str {
        match self {
            Self::Storage(_) => "storage_error",
            Self::Auth(error) => auth_error_type(error),
            Self::Flow(error) => error.error_type(),
            Self::Unusable { .. } => "credentials_unusable",
            Self::TokenUnavailable { .. } => "token_unavailable",
            Self::MissingAfterFlow => "missing_after_flow",
            Self::LoginRequired { .. } => "login_required",
            Self::NoEndpoint(_) => "no_endpoint",
        }
    }
}

/// Prefer what the credential store recorded over what rmcp made of it.
fn storage_or(failure: &StorageFailure, err: AuthError) -> EnsureError {
    match failure.take() {
        Some(message) => EnsureError::Storage(message),
        None => EnsureError::Auth(err),
    }
}

impl EnsureError {
    pub fn unusable(server: &str, cause: AuthError) -> Self {
        Self::Unusable {
            server: server.to_string(),
            quoted: quote_for_shell(server),
            cause: Box::new(cause),
        }
    }
}

/// Whether `error` means the provider will no longer honor the credential, so
/// that re-authorizing is the only way forward.
fn credential_is_rejected(error: &AuthError) -> bool {
    matches!(
        error,
        AuthError::AuthorizationRequired | AuthError::TokenRefreshRejected(_) | AuthError::TokenExpired
    )
}

impl EnsureError {
    /// What failing to get an access token for `server` means: a rejected
    /// credential is [`EnsureError::Unusable`] and says to log in again, anything
    /// else is [`EnsureError::TokenUnavailable`] and does not.
    pub fn for_failed_token(server: &str, cause: AuthError) -> Self {
        if credential_is_rejected(&cause) {
            Self::unusable(server, cause)
        } else {
            Self::TokenUnavailable {
                server: server.to_string(),
                cause: Box::new(cause),
            }
        }
    }
}

/// Asks the manager for an access token, which refreshes one that has expired.
/// Only a credential the provider will no longer honor is `Stale`: any other
/// failure, such as the network being down, says nothing about the credential
/// and must not cost the operator a working one.
async fn stored_state(manager: &AuthorizationManager) -> Result<StoredState, AuthError> {
    match manager.get_access_token().await {
        Ok(_) => Ok(StoredState::Usable),
        Err(error) if credential_is_rejected(&error) => Ok(StoredState::Stale),
        Err(error) => Err(error),
    }
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
fn announce_stale(server_name: &str) {
    eprintln!("Stored credentials for `{server_name}` are expired and could not be refreshed; starting login.");
}

/// Return a ready-to-use `AuthorizationManager` (running the interactive flow
/// if needed) or signal that no OAuth is required.
///
/// The backend and the path it stores under are injected: this function neither
/// reads config nor decides where credentials live. See `main`.
///
/// `fallback` decides whether a credential still sitting at the
/// pre-`machine_id` shared path counts as already being authorized. An
/// explicit `trg mcp auth login` is the act of re-authorizing this machine,
/// so it must pass `None`: seeing only the machine-scoped path is what
/// forces the flow to run and actually write `cred_path`, rather than
/// reading the shared credential and reporting `AlreadyAuthorized` without
/// writing anything. Callers that merely need a working credential, such as
/// the proxy, pass the real fallback so a machine that has not logged in yet
/// keeps working off the shared path without a forced re-login.
///
/// `reuse` decides what a stored credential is worth. The proxy accepts it as
/// found and checks it afterward, where it can answer the host. `trg mcp auth
/// login` verifies it, because "already authorized" is only true if it still
/// yields an access token, and replaces a stale one by running the flow.
/// `--force` clears `cred_path` alone before the flow runs.
///
/// The fallback is a read-time courtesy for a grant that already exists, and
/// it applies to exactly one read: the initial `initialize_from_store` above.
/// Once that has failed to find an already-authorized credential, every store
/// built past that point, for the authorization flow and for confirming it
/// persisted, is scoped to `cred_path` alone. The `AlreadyAuthorized` path is
/// untouched, so a machine still on the shared path keeps reading and
/// refreshing it in place.
#[allow(clippy::too_many_arguments)]
pub async fn ensure_credentials_for(
    profile: &ResolvedMcpServer,
    server_name: &str,
    backend: &Backend,
    cred_path: &SecretPath,
    fallback: Option<&SecretPath>,
    reuse: Reuse,
    http: &OAuthHttp,
) -> Result<EnsureOutcome, EnsureError> {
    let span = tracing::info_span!(
        "ensure credentials",
        "otel.status_code" = Empty,
        { MCP_SERVER_NAME } = server_name,
        { MCP_AUTH_OUTCOME } = Empty,
        { ERROR_TYPE } = Empty,
    );
    let result = ensure(profile, server_name, backend, cred_path, fallback, reuse, http)
        .instrument(span.clone())
        .await;
    match &result {
        Ok(outcome) => {
            span.record(MCP_AUTH_OUTCOME, outcome.auth_outcome().as_str());
        }
        Err(error) => record_error(&span, error.error_type()),
    }
    result
}

async fn clear_primary(backend: &Backend, cred_path: &SecretPath, server_name: &str) -> Result<(), EnsureError> {
    let store = OAuthCredentialStore::new(backend.clone(), cred_path.clone(), server_name, None);
    let failure = store.failure();
    store.clear().await.map_err(|e| storage_or(&failure, e))
}

/// The access token stored at `cred_path` alone, ignoring any fallback.
async fn primary_access_token(
    backend: &Backend,
    cred_path: &SecretPath,
    server_name: &str,
) -> Result<Option<SecretString>, EnsureError> {
    let store = OAuthCredentialStore::new(backend.clone(), cred_path.clone(), server_name, None);
    let failure = store.failure();
    let stored = store.load().await.map_err(|e| storage_or(&failure, e))?;
    Ok(stored
        .and_then(|credentials| credentials.token_response)
        .map(|token| SecretString::from(token.access_token().secret().clone())))
}

fn same_token(a: Option<&SecretString>, b: Option<&SecretString>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.expose_secret() == b.expose_secret(),
        _ => false,
    }
}

async fn ensure(
    profile: &ResolvedMcpServer,
    server_name: &str,
    backend: &Backend,
    cred_path: &SecretPath,
    fallback: Option<&SecretPath>,
    reuse: Reuse,
    http: &OAuthHttp,
) -> Result<EnsureOutcome, EnsureError> {
    match prepare_credentials_for(profile, server_name, backend, cred_path, fallback, reuse, http).await? {
        Prepared::Ready(outcome) => Ok(*outcome),
        Prepared::Login { manager, confirmation } => {
            let _ = run_authorization(*manager, server_name, &[], FlowConfig::default()).await?;
            confirmation.confirm().await
        }
    }
}

/// What [`prepare_credentials_for`] found.
pub enum Prepared {
    /// Nothing to sign in to.
    Ready(Box<EnsureOutcome>),
    /// The authorization flow has to run with `manager`, and `confirmation`
    /// then checks that it stored a grant.
    Login {
        manager: Box<AuthorizationManager>,
        confirmation: Box<Confirmation>,
    },
}

/// The half of [`ensure_credentials_for`] that comes before the browser, for a
/// caller that drives the authorization flow itself.
pub async fn prepare_credentials_for(
    profile: &ResolvedMcpServer,
    server_name: &str,
    backend: &Backend,
    cred_path: &SecretPath,
    fallback: Option<&SecretPath>,
    reuse: Reuse,
    http: &OAuthHttp,
) -> Result<Prepared, EnsureError> {
    if profile.http_headers.contains_key(&AUTHORIZATION) {
        return Ok(Prepared::Ready(Box::new(EnsureOutcome::NoAuthRequired)));
    }

    let url = profile.url.expose_secret();

    let mut manager = AuthorizationManager::new_with_oauth_http_client(url, http.client()).await?;
    let resolution = {
        let discovery = OAuthStep::DiscoverMetadata.span(server_name);
        let resolution = manager.resolve_metadata().instrument(discovery.clone()).await;
        if let Err(error) = &resolution {
            if !matches!(error, AuthError::NoAuthorizationSupport) {
                record_error(&discovery, auth_error_type(error));
            }
        }
        resolution
    };
    let resolution = match resolution {
        Ok(resolution) => resolution,
        Err(AuthError::NoAuthorizationSupport) => return Ok(Prepared::Ready(Box::new(EnsureOutcome::NoAuthRequired))),
        Err(e) => return Err(e.into()),
    };

    // rmcp 3 synthesizes legacy `/authorize` and `/token` endpoints rather than
    // reporting that discovery found nothing, so a server with no OAuth at all
    // would otherwise be taken through the browser flow against URLs it never
    // published.
    if !resolution.source.is_discovered() {
        return Ok(Prepared::Ready(Box::new(EnsureOutcome::NoAuthRequired)));
    }

    manager.set_metadata(resolution.metadata);
    let store = OAuthCredentialStore::new(backend.clone(), cred_path.clone(), server_name, fallback.cloned());
    let failure = store.failure();
    manager.set_credential_store(store);

    // A forced login must not depend on the stored credential being readable:
    // a malformed one is exactly what `--force` is for. Only `cred_path` is
    // cleared, through a store with no fallback, because a credential at the
    // shared path belongs to every machine reading it and this machine
    // re-authorizing must not sign them out.
    if reuse == Reuse::Discard {
        clear_primary(backend, cred_path, server_name).await?;
    }
    let stored = reuse != Reuse::Discard
        && manager
            .initialize_from_store()
            .await
            .map_err(|e| storage_or(&failure, e))?;
    let stale = match (stored, reuse) {
        (true, Reuse::Verify) => match stored_state(&manager).await.map_err(|e| storage_or(&failure, e))? {
            StoredState::Usable => return Ok(Prepared::Ready(Box::new(EnsureOutcome::AlreadyAuthorized(manager)))),
            StoredState::Stale => {
                announce_stale(server_name);
                true
            }
        },
        (true, Reuse::Replace) => false,
        (true, _) => return Ok(Prepared::Ready(Box::new(EnsureOutcome::AlreadyAuthorized(manager)))),
        (false, Reuse::ExistingOnly) => {
            return Err(EnsureError::LoginRequired {
                quoted: quote_for_shell(server_name),
            })
        }
        (false, _) => false,
    };
    // A stale credential is left where it is rather than erased: the flow
    // overwrites it on success, and erasing it here could also erase a
    // replacement another process saved meanwhile. It is remembered only so
    // the check after the flow can tell it apart from a fresh grant.
    let rejected = if stale {
        primary_access_token(backend, cred_path, server_name).await?
    } else {
        None
    };

    // Past this point we are minting a brand new grant, not reading an
    // existing one: swap in a store with no fallback so it can only ever be
    // written to `cred_path`. `fallback` is only `Some` when `machine_id` is
    // set, in which case `cred_path` is the machine-scoped path and a fresh
    // grant belongs there and nowhere else. Carrying the fallback past this
    // point would let a fresh grant land on the shared path the moment
    // `initialize_from_store` loads a credential and declines it (expired,
    // wrong scopes, or a future rmcp reporting that differently), which is
    // the exact replay `machine_id` exists to prevent, arrived at from the
    // other direction.
    manager.set_credential_store(OAuthCredentialStore::new(
        backend.clone(),
        cred_path.clone(),
        server_name,
        None,
    ));

    Ok(Prepared::Login {
        manager: Box::new(manager),
        confirmation: Box::new(Confirmation {
            url: SecretString::from(url.to_string()),
            server_name: server_name.to_string(),
            backend: backend.clone(),
            cred_path: cred_path.clone(),
            http: http.clone(),
            stale,
            rejected,
        }),
    })
}

/// Checks, once the flow has run, that a new grant reached the backend.
pub struct Confirmation {
    url: SecretString,
    server_name: String,
    backend: Backend,
    cred_path: SecretPath,
    http: OAuthHttp,
    stale: bool,
    rejected: Option<SecretString>,
}

impl Confirmation {
    pub async fn confirm(self) -> Result<EnsureOutcome, EnsureError> {
        // Same reasoning: this only has to confirm the flow persisted to
        // `cred_path`. A fallback-capable store could answer `MissingAfterFlow`
        // from the shared path even when the flow wrote nothing, and would hand
        // back a manager still pointed at the shared path for refreshes on a
        // machine that just logged in and should own its own credential.
        let mut manager =
            AuthorizationManager::new_with_oauth_http_client(self.url.expose_secret(), self.http.client()).await?;
        let store = OAuthCredentialStore::new(self.backend.clone(), self.cred_path.clone(), &self.server_name, None);
        let failure = store.failure();
        manager.set_credential_store(store);
        let persisted = manager
            .initialize_from_store()
            .await
            .map_err(|e| storage_or(&failure, e))?;
        if !persisted
            || same_token(
                self.rejected.as_ref(),
                primary_access_token(&self.backend, &self.cred_path, &self.server_name)
                    .await?
                    .as_ref(),
            )
        {
            return Err(EnsureError::MissingAfterFlow);
        }
        Ok(if self.stale {
            EnsureOutcome::Reauthorized(manager)
        } else {
            EnsureOutcome::Authorized(manager)
        })
    }
}

#[cfg(test)]
mod tests;
