//! A `nats-server` binary found on `PATH`.

use std::ffi::OsString;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(unix)]
use super::lifeline::Lifeline;

const BINARY: &str = "nats-server";
const READY_TIMEOUT: Duration = Duration::from_secs(20);
const START_ATTEMPTS: usize = 3;

/// Starts the server in the background, then waits on it and stops it when the stdin pipe closes.
///
/// stdin is saved as fd 3 first, because a background command otherwise reads `/dev/null`.
#[cfg(unix)]
const SUPERVISOR: &str = r#"exec 3<&0
"$@" 3<&- &
server=$!
{ cat <&3 >/dev/null; kill "$server" 2>/dev/null; } &
wait "$server"
"#;

pub(super) struct LocalServer {
    port: u16,
    // Held for its `Drop`, which stops the server.
    #[allow(dead_code)]
    process: Process,
    // Dropped after `process`, so the store outlives the server.
    _store: tempfile::TempDir,
}

enum Process {
    #[cfg(unix)]
    Supervised(Lifeline),
    #[cfg(not(unix))]
    Direct(std::process::Child),
}

pub(super) fn find_binary() -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|dir| dir.join(BINARY))
        .chain(
            cfg!(windows)
                .then(|| std::env::split_paths(&paths).map(|dir| dir.join("nats-server.exe")))
                .into_iter()
                .flatten(),
        )
        .find(|candidate| is_executable(candidate))
}

pub(super) fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        path.metadata()
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

impl LocalServer {
    pub(super) fn start(binary: &Path) -> Result<Self, String> {
        let mut last = String::new();
        for _ in 0..START_ATTEMPTS {
            match Self::start_once(binary) {
                Ok(server) => return Ok(server),
                Err(error) => last = error,
            }
        }
        Err(last)
    }

    pub(super) fn url(&self) -> String {
        format!("nats://127.0.0.1:{}", self.port)
    }

    fn start_once(binary: &Path) -> Result<Self, String> {
        let store = tempfile::tempdir().map_err(|error| format!("creating the store directory: {error}"))?;
        let port = free_port().map_err(|error| format!("finding a free port: {error}"))?;
        let log = store.path().join("nats-server.log");
        let args: Vec<OsString> = vec![
            binary.into(),
            "-js".into(),
            "-a".into(),
            "127.0.0.1".into(),
            "-p".into(),
            port.to_string().into(),
            "-sd".into(),
            store.path().join("jetstream").into(),
            "-l".into(),
            log.clone().into(),
        ];
        let mut process = spawn(args).map_err(|error| format!("spawning {}: {error}", binary.display()))?;
        wait_ready(&mut process, port, &log)?;
        Ok(Self {
            port,
            process,
            _store: store,
        })
    }
}

fn free_port() -> std::io::Result<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?.port())
}

#[cfg(unix)]
fn spawn(args: Vec<OsString>) -> std::io::Result<Process> {
    Lifeline::spawn(SUPERVISOR, args).map(Process::Supervised)
}

#[cfg(not(unix))]
fn spawn(args: Vec<OsString>) -> std::io::Result<Process> {
    let mut args = args.into_iter();
    let binary = args.next().unwrap_or_default();
    std::process::Command::new(binary)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(Process::Direct)
}

impl Process {
    fn exited(&mut self) -> bool {
        match self {
            #[cfg(unix)]
            Self::Supervised(lifeline) => lifeline.exited(),
            #[cfg(not(unix))]
            Self::Direct(child) => !matches!(child.try_wait(), Ok(None)),
        }
    }
}

#[cfg(not(unix))]
impl Drop for Process {
    fn drop(&mut self) {
        let Self::Direct(child) = self;
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn wait_ready(process: &mut Process, port: u16, log: &Path) -> Result<(), String> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let deadline = Instant::now() + READY_TIMEOUT;
    loop {
        if process.exited() {
            return Err(format!("nats-server exited before it was ready{}", log_tail(log)));
        }
        if TcpStream::connect_timeout(&address, Duration::from_millis(200)).is_ok() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "nats-server was not ready within {READY_TIMEOUT:?}{}",
                log_tail(log)
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn log_tail(log: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(log) else {
        return String::new();
    };
    let lines: Vec<&str> = text.lines().rev().take(5).collect();
    let tail: Vec<&str> = lines.into_iter().rev().collect();
    format!("; last log lines: {}", tail.join(" | "))
}
