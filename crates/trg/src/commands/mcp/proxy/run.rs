mod constants;
use constants::WORKER_SHUTDOWN_GRACE;
use std::collections::HashMap;
use std::fmt::Display;
use std::io::IsTerminal;
use std::time::Duration;

use http::HeaderValue;
use rmcp::model::{ClientRequest, ErrorCode, ErrorData, JsonRpcMessage, JsonRpcRequest};
use rmcp::service::{RxJsonRpcMessage, TxJsonRpcMessage};
use rmcp::transport::async_rw::AsyncRwTransport;
use rmcp::transport::auth::AuthClient;
use rmcp::transport::streamable_http_client::{
    StreamableHttpClient, StreamableHttpClientTransport, StreamableHttpClientTransportConfig,
};
use rmcp::transport::{stdio_pipes, Transport};
use rmcp::{RoleClient, RoleServer};
use secrecy::ExposeSecret;
use tracing::{debug, error, info, warn, Instrument, Span};

use super::telemetry::{
    operation_duration, Connection, Endpoint, ExitReason, ObservedHttpClient, RequestSpan, Session, SessionEnd,
};
use crate::commands::mcp::McpContext;
use crate::config::ResolvedMcpServer;
use crate::oauth::telemetry::{auth_error_type, record_error, OAuthHttp, OAuthStep};
use crate::oauth::{ensure_credentials_for, EnsureError, EnsureOutcome, Reuse};
use crate::telemetry::ContentCapture;

#[derive(Debug, thiserror::Error)]
pub enum TransportBuildError {
    #[error("invalid header `{name}`: {cause}")]
    Header {
        name: String,
        #[source]
        cause: http::header::InvalidHeaderValue,
    },

    #[error("HTTP client: {0}")]
    Client(#[source] reqwest::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum ProxyError {
    #[error("remote MCP transport configuration: {0}")]
    TransportCfg(#[from] TransportBuildError),

    #[error("remote MCP transport closed: {0}")]
    RemoteClosed(String),

    #[error("local stdio MCP transport closed: {0}")]
    LocalClosed(String),

    #[error("{0}")]
    Ensure(#[from] EnsureError),
}

impl ProxyError {
    fn error_type(&self) -> &'static str {
        match self {
            Self::TransportCfg(_) => "transport_config",
            Self::RemoteClosed(_) => "remote_closed",
            Self::LocalClosed(_) => "local_closed",
            Self::Ensure(error) => error.error_type(),
        }
    }
}

/// How a bridge stopped, before it is reported as a [`ProxyError`].
enum BridgeExit {
    HostEof,
    RemoteClosed(String),
    LocalClosed(String),
}

impl BridgeExit {
    fn reason(&self) -> ExitReason {
        match self {
            Self::HostEof => ExitReason::HostEof,
            Self::RemoteClosed(_) => ExitReason::RemoteClosed,
            Self::LocalClosed(_) => ExitReason::LocalClosed,
        }
    }

    fn into_result(self) -> Result<(), ProxyError> {
        match self {
            Self::HostEof => Ok(()),
            Self::RemoteClosed(cause) => Err(ProxyError::RemoteClosed(cause)),
            Self::LocalClosed(cause) => Err(ProxyError::LocalClosed(cause)),
        }
    }
}

pub async fn run_mcp_daemon(ctx: &McpContext) -> Result<(), ProxyError> {
    let resolved = ctx.endpoint()?;
    let mut session = Session::start(
        ctx.server_name.as_str(),
        Endpoint::parse(resolved.url.expose_secret()),
        ContentCapture::from_env(),
    );
    let span = session.span().clone();
    let result = serve(ctx, resolved, &mut session).instrument(span).await;
    match &result {
        Ok(exit) => session.finish(SessionEnd::Exited(exit.reason())),
        Err(error) => session.finish(SessionEnd::Failed(error.error_type())),
    }
    result.and_then(BridgeExit::into_result)
}

async fn serve(
    ctx: &McpContext,
    resolved: &ResolvedMcpServer,
    session: &mut Session,
) -> Result<BridgeExit, ProxyError> {
    let server_name = ctx.server_name.as_str();
    info!(
        server = server_name,
        pid = std::process::id(),
        headers = resolved.http_headers.len(),
        "startup"
    );

    let http_conf = streamable_http_config(resolved)?;

    let prepare = async {
        let outcome = credentials(ctx, Reuse::Accept).await?;
        session.record_auth(outcome.auth_outcome());
        authorized_client(server_name, outcome).await
    };
    let auth_client = match prepare.await {
        Ok(ready) => ready,
        Err(error) => {
            error!(server = server_name, error = %error, "authentication failed");
            refuse_over_stdio(server_name, &error).await;
            return Err(error.into());
        }
    };

    let exit = match auth_client {
        None => {
            info!(server = server_name, "auth: none required, using plain client");
            let client = ObservedHttpClient::new(default_http_client()?, session);
            let remote = StreamableHttpClientTransport::with_client(client, http_conf);
            bridge_stdio_to_remote(remote, session).await
        }
        Some(auth_client) => {
            info!(server = server_name, "auth: using AuthClient with stored credentials");
            let client = ObservedHttpClient::new(auth_client, session);
            let remote = StreamableHttpClientTransport::with_client(client, http_conf);
            bridge_stdio_to_remote(remote, session).await
        }
    };

    match &exit {
        BridgeExit::HostEof => info!(server = server_name, "bridge exited cleanly"),
        BridgeExit::RemoteClosed(cause) | BridgeExit::LocalClosed(cause) => {
            warn!(server = server_name, error = %cause, "bridge exited with error")
        }
    }
    Ok(exit)
}

pub(in crate::commands::mcp) async fn credentials(
    ctx: &McpContext,
    reuse: Reuse,
) -> Result<EnsureOutcome, EnsureError> {
    ensure_credentials_for(
        ctx.endpoint()?,
        &ctx.server_name,
        &ctx.backend,
        &ctx.cred_path,
        ctx.fallback.as_ref(),
        reuse,
        &OAuthHttp::traced()?,
    )
    .await
}

pub(in crate::commands::mcp) async fn authorized_client(
    server_name: &str,
    outcome: EnsureOutcome,
) -> Result<Option<AuthClient<reqwest::Client>>, EnsureError> {
    let client = match outcome {
        EnsureOutcome::NoAuthRequired => None,
        EnsureOutcome::AlreadyAuthorized(manager)
        | EnsureOutcome::Authorized(manager)
        | EnsureOutcome::Reauthorized(manager) => {
            let client = AuthClient::new(reqwest::Client::new(), manager);
            refresh_access_token(&client, server_name).await?;
            Some(client)
        }
    };
    Ok(client)
}

/// Fetches the access token once up front, refreshing it if it has expired,
/// so the refresh shows in the trace as its own step rather than inside
/// whichever request happened to need it first.
///
/// A failure ends the proxy instead of being left for the first request to
/// meet: that request would be refused with a 401, the bridge would die, and
/// the host would report only that the connection closed. The error names the
/// command that fixes it when the credential is what failed, and [`refuse_over_stdio`] carries it to the host.
async fn refresh_access_token(client: &AuthClient<reqwest::Client>, server_name: &str) -> Result<(), EnsureError> {
    let span = OAuthStep::RefreshAccessToken.span(server_name);
    match client.get_access_token().instrument(span.clone()).await {
        Ok(_) => Ok(()),
        Err(e) => {
            record_error(&span, auth_error_type(&e));
            Err(EnsureError::for_failed_token(server_name, e))
        }
    }
}

/// The client rmcp's `from_config` would build, which it does not expose.
pub(in crate::commands::mcp) fn default_http_client() -> Result<reqwest::Client, TransportBuildError> {
    reqwest::Client::builder()
        .pool_max_idle_per_host(0)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(TransportBuildError::Client)
}

/// Answer the host over the protocol instead of dying before one exists.
///
/// A proxy can fail before its bridge is built: while reading config, while
/// picking a backend, or while ensuring credentials. All three used to leave
/// stdout empty and the reason on a stderr an editor discards, so the host
/// could report only that its MCP server had exited. Every request gets the
/// reason back instead, starting with `initialize`, which is the one an editor
/// puts in front of the person who has to act on it.
///
/// Skipped when stdin is a terminal, where there is no host to answer and
/// waiting for a request that will never be typed would hang a `trg mcp proxy`
/// run by hand.
pub async fn refuse_over_stdio(server_name: &str, reason: &dyn Display) {
    if std::io::stdin().is_terminal() {
        return;
    }

    let reason = reason.to_string();

    let (stdin, stdout) = stdio_pipes();
    let mut local = AsyncRwTransport::<RoleServer, _, _>::new_server(stdin, stdout);

    while let Some(msg) = local.receive().await {
        // A notification expects no answer, and replying to one with an id it
        // never carried is worse than staying quiet.
        let JsonRpcMessage::Request(request) = msg else {
            continue;
        };

        if let Err(e) = local.send(refusal(server_name, &request, &reason)).await {
            warn!(error = %e, "refusal: local send failed");
            break;
        }
    }

    let _ = local.close().await;
}

/// The error answering `request`, recorded as a failed request span under
/// whatever span is current.
fn refusal(server_name: &str, request: &JsonRpcRequest<ClientRequest>, reason: &str) -> TxJsonRpcMessage<RoleServer> {
    let error = ErrorData::new(ErrorCode::INTERNAL_ERROR, reason.to_string(), None);
    let connection = Connection::new(server_name, None);
    RequestSpan::open(
        &request.request,
        &request.id,
        &Span::current(),
        &connection,
        ContentCapture::from_env(),
    )
    .refuse(
        &error,
        &connection,
        &operation_duration(&opentelemetry::global::meter("trg")),
    );
    JsonRpcMessage::error(error, Some(request.id.clone()))
}

async fn bridge_stdio_to_remote<C>(mut remote: StreamableHttpClientTransport<C>, session: &mut Session) -> BridgeExit
where
    C: StreamableHttpClient + Send + Sync + 'static,
{
    let (stdin, stdout) = stdio_pipes();
    let mut local = AsyncRwTransport::<RoleServer, _, _>::new_server(stdin, stdout);
    debug!("bridge: entering loop");

    let exit = loop {
        tokio::select! {
            host_msg = local.receive() => {
                let Some(msg) = host_msg else {
                    debug!("bridge: host stdin closed (EOF)");
                    close_remote(&mut remote, WORKER_SHUTDOWN_GRACE).await;
                    let _ = local.close().await;
                    return BridgeExit::HostEof;
                };

                debug!("bridge: host -> remote");
                let mut msg = msg;
                session.on_host_message(&mut msg);
                let forward: TxJsonRpcMessage<RoleClient> = host_receive_to_remote_send(msg);

                if let Err(e) = remote.send(forward).await {
                    warn!(error = %e, "bridge: remote send failed");
                    break BridgeExit::RemoteClosed(e.to_string());
                }
            }

            srv_msg = remote.receive() => {
                let Some(msg) = srv_msg else {
                    warn!("bridge: remote disconnected");
                    break BridgeExit::RemoteClosed("remote disconnected".into());
                };
                let msg: RxJsonRpcMessage<RoleClient> = msg;
                session.on_remote_message(&msg);

                debug!("bridge: remote -> host");
                let back: TxJsonRpcMessage<RoleServer> = remote_receive_to_host_send(msg);

                if let Err(e) = local.send(back).await {
                    warn!(error = %e, "bridge: local send failed");
                    break BridgeExit::LocalClosed(e.to_string());
                }
            }
        }
    };

    // The transport worker holds the session span through its client, and a
    // worker merely dropped can outlive the telemetry flush at exit.
    close_remote(&mut remote, WORKER_SHUTDOWN_GRACE).await;
    exit
}

/// Closes the remote transport, giving up after `grace`.
///
/// rmcp's worker only watches for cancellation between messages, so one that
/// is still waiting on its first request or on the `initialized` notification
/// never ends, and awaiting its close without a bound kept the proxy alive
/// after the host had gone. Giving up drops the transport, which closes the
/// channels the worker waits on.
async fn close_remote<T: Transport<RoleClient>>(remote: &mut T, grace: Duration) {
    let _ = tokio::time::timeout(grace, remote.close()).await;
}

fn host_receive_to_remote_send(msg: RxJsonRpcMessage<RoleServer>) -> TxJsonRpcMessage<RoleClient> {
    msg
}

fn remote_receive_to_host_send(msg: RxJsonRpcMessage<RoleClient>) -> TxJsonRpcMessage<RoleServer> {
    msg
}

pub(in crate::commands::mcp) fn streamable_http_config(
    cfg: &ResolvedMcpServer,
) -> Result<StreamableHttpClientTransportConfig, TransportBuildError> {
    let mut custom_headers = HashMap::new();

    for (name, secret) in &cfg.http_headers {
        let value = secret.expose_secret();
        custom_headers.insert(
            name.clone(),
            HeaderValue::try_from(value).map_err(|e| TransportBuildError::Header {
                name: name.to_string(),
                cause: e,
            })?,
        );
    }

    let mut cfg_out = StreamableHttpClientTransportConfig::with_uri(cfg.url.expose_secret());
    cfg_out.custom_headers = custom_headers;
    cfg_out.allow_stateless = true;
    Ok(cfg_out)
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
