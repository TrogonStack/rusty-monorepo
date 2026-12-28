//! A real NATS server for integration tests.
//!
//! [`NatsTestServer`] is a JetStream-enabled server, picked from the first backend that applies:
//!
//! 1. **External**: the server at the URL in [`TEST_URL_ENV`] (`TROGON_NATS_TEST_URL`). CI that
//!    already runs a server sets it. Nothing is started, and every [`NatsTestServer::start`] returns
//!    that same server, so tests do not get an isolated instance; give them distinct subjects, streams
//!    and buckets.
//! 2. **Local binary**: a `nats-server` found on `PATH`, started on a free loopback port with
//!    `-js` and a temporary store directory. This is the fast path for development.
//! 3. **Docker**: a `nats` container through `testcontainers-modules`, only when the
//!    `test-support-docker` feature is on.
//!
//! When none applies, [`NatsTestServer::start`] fails with [`StartError::NoBackend`]. A test that
//! prefers to be skipped on a machine without a server calls [`NatsTestServer::shared_or_skip`] and
//! sets [`SKIP_ENV`] (`TROGON_NATS_TEST_SKIP=1`) there; without it the test fails loudly, so a CI
//! job that lost its server does not pass by testing nothing.
//!
//! # Cleanup
//!
//! Dropping a dedicated server stops it. A [`shared`](NatsTestServer::shared) server lives in a static,
//! which Rust never drops, and a test run can also die by SIGKILL or abort. So a started server is
//! also tied to its test process by a small `sh` supervisor that reads a pipe the test process holds
//! open. When the process ends for any reason the kernel closes the pipe, the supervisor sees
//! end-of-file, and it stops the server (or removes the container). On non-Unix targets there is no
//! supervisor and only `Drop` cleans up a local server.

mod local;
mod subscription_barrier;

#[cfg(feature = "test-support-docker")]
mod docker;
#[cfg(unix)]
mod lifeline;

use std::sync::OnceLock;
use std::time::Duration;

use crate::{connect_or_fail, ConnectError, NatsConfig, NatsTls, NatsUrl};

pub use subscription_barrier::{confirm_subscribed, ConfirmSubscribedError};

/// The variable that names an already running server to use instead of starting one.
pub const TEST_URL_ENV: &str = "TROGON_NATS_TEST_URL";
/// Set to `1` to let [`NatsTestServer::shared_or_skip`] skip a test when no backend is available.
pub const SKIP_ENV: &str = "TROGON_NATS_TEST_SKIP";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a test server could not be started.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum StartError {
    /// No backend applies. See the module documentation for what each needs.
    #[error(
        "no NATS test server available: set {TEST_URL_ENV}, put `nats-server` on PATH, or enable the \
         `test-support-docker` feature with a running Docker"
    )]
    NoBackend,
    /// A backend applied but failed to start a server.
    #[error("failed to start a NATS test server with the {backend} backend: {reason}")]
    Failed { backend: &'static str, reason: String },
}

impl StartError {
    #[cfg(feature = "test-support-docker")]
    fn from_docker(error: docker::DockerStartError) -> Self {
        Self::Failed {
            backend: "docker",
            reason: error.to_string(),
        }
    }
}

enum Backend {
    External,
    Local(#[allow(dead_code)] local::LocalServer),
    #[cfg(feature = "test-support-docker")]
    Docker(#[allow(dead_code)] Box<docker::DockerServer>),
}

/// A JetStream-enabled NATS server for a test.
pub struct NatsTestServer {
    url: NatsUrl,
    backend: Backend,
}

impl std::fmt::Debug for NatsTestServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NatsTestServer")
            .field("url", &crate::redact_server_userinfo(self.url.as_str()))
            .field("backend", &self.backend_name())
            .finish()
    }
}

static SHARED: OnceLock<Result<NatsTestServer, StartError>> = OnceLock::new();

impl NatsTestServer {
    /// Starts a server of its own, or returns the external one, and waits until it accepts connections.
    ///
    /// It blocks the calling thread while it starts, which takes a moment for a local binary and
    /// longer for a container that has to be pulled. It is safe to call from async code.
    pub fn start() -> Result<Self, StartError> {
        if let Some(url) = external_url() {
            return Self::from_url(url, Backend::External, "external");
        }
        if let Some(binary) = local::find_binary() {
            let server = local::LocalServer::start(&binary).map_err(|reason| StartError::Failed {
                backend: "local nats-server",
                reason,
            })?;
            return Self::from_url(server.url(), Backend::Local(server), "local nats-server");
        }
        #[cfg(feature = "test-support-docker")]
        if docker::is_available() {
            let server = docker::DockerServer::start().map_err(StartError::from_docker)?;
            return Self::from_url(server.url(), Backend::Docker(Box::new(server)), "docker");
        }
        Err(StartError::NoBackend)
    }

    /// The one server of this test process, started on first use and shared by every test in it.
    ///
    /// Tests that share it must not rely on a clean slate: use subjects, streams and buckets of
    /// their own. A start failure is kept and returned to every caller.
    pub fn shared() -> Result<&'static NatsTestServer, StartError> {
        SHARED.get_or_init(Self::start).as_ref().map_err(Clone::clone)
    }

    /// Like [`shared`](Self::shared), for tests that skip rather than fail when there is no server.
    ///
    /// Returns `None`, after printing why, only when no backend is available and [`SKIP_ENV`] is `1`.
    ///
    /// # Panics
    ///
    /// On any other failure to start a server, or on [`StartError::NoBackend`] without [`SKIP_ENV`].
    pub fn shared_or_skip() -> Option<&'static NatsTestServer> {
        match Self::shared() {
            Ok(server) => Some(server),
            Err(StartError::NoBackend) if skip_requested() => {
                #[cfg_attr(
                    dylint_lib = "trogon_dylint_lints",
                    allow(
                        debug_remnants,
                        reason = "The skip notice must remain visible when no tracing subscriber is installed."
                    )
                )]
                {
                    eprintln!("skipping NATS integration tests: no backend is available ({SKIP_ENV}=1)");
                }
                tracing::warn!(skip_env = SKIP_ENV, "skipping: no NATS backend is available");
                None
            }
            Err(error) => panic!("{error}"),
        }
    }

    /// The server URL, such as `nats://127.0.0.1:4222`.
    pub fn url(&self) -> &str {
        self.url.as_str()
    }

    /// Which backend serves this: `external`, `local`, or `docker`.
    pub fn backend_name(&self) -> &'static str {
        match self.backend {
            Backend::External => "external",
            Backend::Local(_) => "local",
            #[cfg(feature = "test-support-docker")]
            Backend::Docker(_) => "docker",
        }
    }

    /// Connects a new client without TLS (a `tls://` external URL keeps TLS on).
    pub async fn client(&self) -> Result<async_nats::Client, ConnectError> {
        let mut config = NatsConfig::from_url(self.url.clone());
        if self.url.scheme() != "tls" {
            config = config.with_tls(NatsTls::Disabled);
        }
        connect_or_fail(&config, CONNECT_TIMEOUT).await
    }

    fn from_url(url: String, backend: Backend, backend_name: &'static str) -> Result<Self, StartError> {
        let url = url.parse().map_err(|error| StartError::Failed {
            backend: backend_name,
            reason: format!("invalid NATS URL: {error}"),
        })?;
        Ok(Self { url, backend })
    }
}

fn external_url() -> Option<String> {
    let url = std::env::var(TEST_URL_ENV).ok()?;
    let url = url.trim();
    (!url.is_empty()).then(|| url.to_owned())
}

fn skip_requested() -> bool {
    std::env::var(SKIP_ENV).is_ok_and(|value| matches!(value.trim(), "1" | "true" | "yes"))
}

#[cfg(test)]
#[path = "test_support_tests.rs"]
mod tests;
