//! A `nats` container started through testcontainers.

use std::process::{Command, Stdio};

use testcontainers_modules::nats::Nats;
use testcontainers_modules::testcontainers::runners::SyncRunner;
use testcontainers_modules::testcontainers::{Container, ImageExt};

#[cfg(unix)]
use super::lifeline::Lifeline;

/// Removes the container when the stdin pipe closes. `$1` is the container id.
#[cfg(unix)]
const REMOVER: &str = r#"cat >/dev/null; docker rm -f "$1" >/dev/null 2>&1"#;

const CLIENT_PORT: u16 = 4222;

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
    pub(super) fn start() -> Result<Self, String> {
        // The blocking runner drives its own runtime, which cannot be entered from inside one.
        std::thread::spawn(Self::start_blocking)
            .join()
            .map_err(|_| "the container start panicked".to_owned())?
    }

    fn start_blocking() -> Result<Self, String> {
        let container = Nats::default()
            .with_cmd(["--jetstream"])
            .start()
            .map_err(|error| error.to_string())?;
        let port = container
            .get_host_port_ipv4(CLIENT_PORT)
            .map_err(|error| error.to_string())?;
        let host = container.get_host().map_err(|error| error.to_string())?.to_string();
        #[cfg(unix)]
        let lifeline = Lifeline::spawn(REMOVER, [container.id()]).ok();
        Ok(Self {
            container: Some(container),
            port,
            host,
            #[cfg(unix)]
            _lifeline: lifeline,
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
