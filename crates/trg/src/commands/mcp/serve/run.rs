use std::future::Future;
use std::path::Path;
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::signal::unix::{signal, SignalKind};
use tracing::{info, warn};

use super::constants::{CONNECT_TIMEOUT, SHUTDOWN_GRACE};
use super::gateway::{router, Gateway};
use super::guard::LocalToken;
use super::readiness::Readiness;
use super::upstreams::Upstreams;
use crate::config::{self, LoopbackAddr};
use crate::secrets::{vars, Registry, VarFetchError};

#[derive(Debug, thiserror::Error)]
pub(super) enum RunError {
    #[error("{0}")]
    Config(#[from] config::ConfigError),

    #[error("{0}")]
    Token(#[from] VarFetchError),

    #[error("could not bind {addr}: {cause}")]
    Bind {
        addr: LoopbackAddr,
        #[source]
        cause: std::io::Error,
    },

    #[error("HTTP client: {0}")]
    Client(#[source] reqwest::Error),

    #[error("gateway stopped: {0}")]
    Serve(#[source] std::io::Error),
}

pub(super) async fn run(config_path: &Path, flag: Option<LoopbackAddr>) -> Result<(), RunError> {
    let pending = config::load_serve(config_path)?;
    let listen = pending.listen(flag)?;
    let registry = Registry::new(pending.secrets.clone());
    let fetched = vars::fetch(&registry, &pending.secret_vars()).await?;
    let token = pending.finish(&fetched)?;

    let (servers, _) = config::list_mcp_servers(config_path)?;
    let names = servers.into_iter().map(|server| server.name).collect::<Vec<_>>();

    // Pooled and long-lived, unlike the proxy's: one process serves every host.
    // No overall timeout, because a response may be an event stream.
    let client = reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(RunError::Client)?;
    let readiness = Readiness::new();
    let gateway = Arc::new(Gateway::new(
        token.as_ref().map(LocalToken::new),
        Upstreams::new(config_path.to_path_buf(), client, names.clone()),
        readiness.clone(),
    ));

    let listener = TcpListener::bind(listen.socket_addr())
        .await
        .map_err(|cause| RunError::Bind { addr: listen, cause })?;
    info!(
        listen = %listen,
        servers = names.len(),
        token_required = token.is_some(),
        "mcp gateway listening"
    );
    serve(listener, router(gateway), readiness, termination()).await
}

/// Serves HTTP/1.1 and HTTP/2 prior-knowledge (h2c) on the one port until
/// `shutdown` resolves. Readiness then fails and new relayed requests are
/// refused, while the listener keeps answering probes and open streams get
/// [`SHUTDOWN_GRACE`] to finish before the gateway gives up on them.
pub(super) async fn serve(
    listener: TcpListener,
    app: axum::Router,
    readiness: Readiness,
    shutdown: impl Future<Output = ()>,
) -> Result<(), RunError> {
    let server = axum::serve(listener, app);
    let draining = async {
        shutdown.await;
        readiness.begin_shutdown();
        info!("mcp gateway shutting down");
        if tokio::time::timeout(SHUTDOWN_GRACE, readiness.drained()).await.is_err() {
            warn!("mcp gateway stopped with requests still open");
        }
    };
    tokio::select! {
        result = server => result.map_err(RunError::Serve),
        () = draining => Ok(()),
    }
}

async fn termination() {
    let Ok(mut terminate) = signal(SignalKind::terminate()) else {
        let _ = tokio::signal::ctrl_c().await;
        return;
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
