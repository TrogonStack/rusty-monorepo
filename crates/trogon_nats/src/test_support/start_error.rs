use super::TEST_URL_ENV;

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
    pub(super) fn from_docker(error: super::docker::DockerStartError) -> Self {
        Self::Failed {
            backend: "docker",
            reason: error.to_string(),
        }
    }
}
