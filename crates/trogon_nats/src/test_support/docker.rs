//! A `nats` container started through testcontainers.

use std::io;
use std::process::{Command, Stdio};

use testcontainers_modules::nats::Nats;
use testcontainers_modules::testcontainers::runners::SyncRunner;
use testcontainers_modules::testcontainers::{Container, ImageExt, TestcontainersError};

#[cfg(unix)]
use super::lifeline::Lifeline;

/// Removes the container when the stdin pipe closes. `$1` is the container id.
#[cfg(unix)]
const REMOVER: &str = r#"cat >/dev/null; docker rm -f "$1" >/dev/null 2>&1"#;

const CLIENT_PORT: u16 = 4222;

/// Why a container could not be started.
#[derive(Debug, thiserror::Error)]
pub(super) enum DockerStartError {
    #[error("the container runtime failed: {0}")]
    Container(#[source] TestcontainersError),
    #[error("failed to start the container lifeline: {0}")]
    Lifeline(#[source] io::Error),
    #[error("the container start panicked: {message}")]
    Panicked { message: String },
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|message| (*message).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic payload".to_owned())
}

pub(super) struct DockerServer {
    container: Option<Container<Nats>>,
    port: u16,
    host: String,
    #[cfg(unix)]
    _lifeline: Option<Lifeline>,
}

/// Whether a Docker daemon answers. A missing CLI counts as unavailable.
pub(super) fn is_available() -> bool {
    Command::new("docker")
        .arg("info")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

impl DockerServer {
    pub(super) fn start() -> Result<Self, DockerStartError> {
        // The blocking runner drives its own runtime, which cannot be entered from inside one.
        std::thread::spawn(Self::start_blocking)
            .join()
            .map_err(|payload| DockerStartError::Panicked {
                message: panic_message(payload.as_ref()),
            })?
    }

    fn start_blocking() -> Result<Self, DockerStartError> {
        let container = Nats::default()
            .with_cmd(["--jetstream"])
            .start()
            .map_err(DockerStartError::Container)?;
        let port = container
            .get_host_port_ipv4(CLIENT_PORT)
            .map_err(DockerStartError::Container)?;
        let host = container.get_host().map_err(DockerStartError::Container)?.to_string();
        #[cfg(unix)]
        let lifeline = Lifeline::spawn(REMOVER, [container.id()]).map_err(DockerStartError::Lifeline)?;
        Ok(Self {
            container: Some(container),
            port,
            host,
            #[cfg(unix)]
            _lifeline: Some(lifeline),
        })
    }

    pub(super) fn url(&self) -> String {
        format!("nats://{}:{}", self.host, self.port)
    }
}

impl Drop for DockerServer {
    fn drop(&mut self) {
        let Some(container) = self.container.take() else {
            return;
        };
        // Removing the container blocks on the runner's runtime, so do it off the caller's thread.
        let _ = std::thread::spawn(move || drop(container)).join();
    }
}
