//! `trg mcp serve install` and `uninstall`: the macOS LaunchAgent that keeps
//! the gateway up.
//!
//! launchd starts the binary by absolute path with an environment of its own,
//! so the plist carries the path of the running `trg` (a version manager's
//! shim would not resolve there), the config file by absolute path, and the
//! `OTEL_*` variables of the shell that installed it, so the daemon exports
//! telemetry the way a command run by hand does.

use std::io::Write as _;
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::constants::LAUNCHD_LABEL;
use crate::config::LoopbackAddr;

#[derive(Debug, thiserror::Error)]
pub(super) enum LaunchdError {
    #[error("HOME is not set, so there is no LaunchAgents directory to write to")]
    NoHome,

    #[error("could not find the running `trg` binary: {0}")]
    Executable(#[source] std::io::Error),

    #[error("{path}: {cause}")]
    Io {
        path: PathBuf,
        #[source]
        cause: std::io::Error,
    },

    #[error("could not run `{program} {action}`: {cause}")]
    Spawn {
        program: &'static str,
        action: &'static str,
        #[source]
        cause: std::io::Error,
    },

    #[error("`launchctl {action}` failed: {detail}")]
    Launchctl { action: &'static str, detail: String },

    #[error(
        "wrote {} but could not unload the gateway already running, so it keeps its old settings until it is replaced: {cause}; fix that and run `trg mcp serve install` again",
        path.display()
    )]
    WrittenNotReplaced {
        path: PathBuf,
        #[source]
        cause: Box<LaunchdError>,
    },

    #[error(
        "wrote {} but could not load it, so the gateway is NOT running: {cause}; fix that and run `trg mcp serve install` again, or run `trg mcp serve uninstall` to remove the file",
        path.display()
    )]
    WrittenNotLoaded {
        path: PathBuf,
        #[source]
        cause: Box<LaunchdError>,
    },
}

struct Agent<'a> {
    executable: &'a Path,
    config: &'a Path,
    listen: Option<LoopbackAddr>,
    stdout: &'a Path,
    stderr: &'a Path,
    environment: &'a [(String, String)],
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn string(text: &str) -> String {
    format!("<string>{}</string>", xml_escape(text))
}

fn plist(agent: &Agent<'_>) -> String {
    let mut arguments = vec![
        agent.executable.display().to_string(),
        "--config".to_string(),
        agent.config.display().to_string(),
        "mcp".to_string(),
        "serve".to_string(),
    ];
    if let Some(listen) = agent.listen {
        arguments.push("--listen".to_string());
        arguments.push(listen.to_string());
    }
    let arguments: String = arguments.iter().map(|a| format!("    {}\n", string(a))).collect();
    let environment: String = agent
        .environment
        .iter()
        .map(|(name, value)| format!("    <key>{}</key>\n    {}\n", xml_escape(name), string(value)))
        .collect();
    let environment = if environment.is_empty() {
        String::new()
    } else {
        format!("  <key>EnvironmentVariables</key>\n  <dict>\n{environment}  </dict>\n")
    };

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \x20 <key>Label</key>\n  {label}\n\
         \x20 <key>ProgramArguments</key>\n  <array>\n{arguments}  </array>\n\
         \x20 <key>RunAtLoad</key>\n  <true/>\n\
         \x20 <key>KeepAlive</key>\n  <true/>\n\
         \x20 <key>ProcessType</key>\n  <string>Background</string>\n\
         \x20 <key>StandardOutPath</key>\n  {stdout}\n\
         \x20 <key>StandardErrorPath</key>\n  {stderr}\n\
         {environment}</dict>\n\
         </plist>\n",
        label = string(LAUNCHD_LABEL),
        stdout = string(&agent.stdout.display().to_string()),
        stderr = string(&agent.stderr.display().to_string()),
    )
}

fn home() -> Result<PathBuf, LaunchdError> {
    std::env::var_os("HOME").map(PathBuf::from).ok_or(LaunchdError::NoHome)
}

fn plist_path(home: &Path) -> PathBuf {
    home.join("Library/LaunchAgents").join(format!("{LAUNCHD_LABEL}.plist"))
}

fn io_error(path: &Path) -> impl FnOnce(std::io::Error) -> LaunchdError + '_ {
    |cause| LaunchdError::Io {
        path: path.to_path_buf(),
        cause,
    }
}

fn domain() -> Result<String, LaunchdError> {
    let output = Command::new("id")
        .arg("-u")
        .output()
        .map_err(|cause| LaunchdError::Spawn {
            program: "id",
            action: "-u",
            cause,
        })?;
    Ok(format!("gui/{}", String::from_utf8_lossy(&output.stdout).trim()))
}

fn launchctl(action: &'static str, args: &[&str]) -> Result<(), LaunchdError> {
    let output = Command::new("launchctl")
        .arg(action)
        .args(args)
        .output()
        .map_err(|cause| LaunchdError::Spawn {
            program: "launchctl",
            action,
            cause,
        })?;
    if output.status.success() {
        return Ok(());
    }
    Err(LaunchdError::Launchctl {
        action,
        detail: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}

/// What launchctl says when there was nothing loaded to boot out.
fn is_not_loaded(detail: &str) -> bool {
    let detail = detail.to_lowercase();
    [
        "no such process",
        "could not find service",
        "could not find specified service",
    ]
    .iter()
    .any(|phrase| detail.contains(phrase))
}

/// Unloads the job, treating "it was not loaded" as done and anything else as
/// a failure the operator has to hear about.
fn boot_out(domain: &str) -> Result<(), LaunchdError> {
    match launchctl("bootout", &[&format!("{domain}/{LAUNCHD_LABEL}")]) {
        Err(LaunchdError::Launchctl { detail, .. }) if is_not_loaded(&detail) => Ok(()),
        other => other,
    }
}

/// What the daemon needs from the shell that installed it: the telemetry
/// settings, and `PATH`, which the secrets backends that shell out to a CLI
/// (`op`, `gcloud`) are found through.
fn inherited(vars: impl Iterator<Item = (String, String)>) -> Vec<(String, String)> {
    vars.filter(|(name, _)| name == "PATH" || name.starts_with("OTEL_"))
        .collect()
}

/// Written readable by its owner only: the telemetry settings it carries can
/// include authorization headers.
///
/// The contents go to a file beside `path` that is then renamed over it, so a
/// failed write leaves the previous agent intact instead of a truncated one
/// that the next login would try to load.
fn write_private(path: &Path, contents: &str) -> std::io::Result<()> {
    let mut staging = path.as_os_str().to_owned();
    staging.push(".tmp");
    let staging = PathBuf::from(staging);
    let written = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&staging)?;
        // `mode` applies only to a file this call creates.
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&staging, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&staging);
    }
    written
}

/// Writes the agent and loads it, replacing a loaded one of the same label so
/// that running it again picks up a new binary or config path.
pub(super) fn install(config_path: &Path, listen: Option<LoopbackAddr>) -> Result<PathBuf, LaunchdError> {
    let home = home()?;
    let executable = std::env::current_exe().map_err(LaunchdError::Executable)?;
    let config = std::path::absolute(config_path).map_err(io_error(config_path))?;
    let logs = home.join("Library/Logs/trg");
    std::fs::create_dir_all(&logs).map_err(io_error(&logs))?;
    let stdout = logs.join("mcp-serve.out.log");
    let stderr = logs.join("mcp-serve.err.log");
    let environment = inherited(std::env::vars());

    let path = plist_path(&home);
    let directory = path.parent().unwrap_or(&home);
    std::fs::create_dir_all(directory).map_err(io_error(directory))?;
    let contents = plist(&Agent {
        executable: &executable,
        config: &config,
        listen,
        stdout: &stdout,
        stderr: &stderr,
        environment: &environment,
    });
    write_private(&path, &contents).map_err(io_error(&path))?;

    let domain = domain()?;
    if let Err(cause) = boot_out(&domain) {
        return Err(LaunchdError::WrittenNotReplaced {
            path,
            cause: Box::new(cause),
        });
    }
    match launchctl("bootstrap", &[&domain, &path.display().to_string()]) {
        Ok(()) => Ok(path),
        Err(cause) => Err(LaunchdError::WrittenNotLoaded {
            path,
            cause: Box::new(cause),
        }),
    }
}

pub(super) fn uninstall() -> Result<PathBuf, LaunchdError> {
    let path = plist_path(&home()?);
    boot_out(&domain()?)?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(path),
        Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => Ok(path),
        Err(cause) => Err(io_error(&path)(cause)),
    }
}

#[cfg(test)]
#[path = "launchd_tests.rs"]
mod tests;
