use std::sync::OnceLock;
use std::time::Duration;

use super::{local, StartError, SKIP_ENV, TEST_URL_ENV};
use crate::{connect_or_fail, ConnectError, NatsConfig, NatsTls, NatsUrl};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

enum Backend {
    External,
    Local(#[allow(dead_code)] local::LocalServer),
    #[cfg(feature = "test-support-docker")]
    Docker(#[allow(dead_code)] Box<super::docker::DockerServer>),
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
        if super::docker::is_available() {
            let server = super::docker::DockerServer::start().map_err(StartError::from_docker)?;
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
