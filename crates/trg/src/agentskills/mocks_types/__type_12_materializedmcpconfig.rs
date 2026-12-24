#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where a run's materialized mock server table was written, in each of the formats a
/// harness reads it from.
///
/// The two files always describe the same servers, so they are made together and travel
/// together: a caller holding only one of them cannot pick the wrong one for its harness,
/// and cannot reconstruct the other by guessing at a file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializedMcpConfig {
    pub(super) json: PathBuf,
    pub(super) toml: PathBuf,
}

impl MaterializedMcpConfig {
    /// Both paths are resolved by a child process with a working directory of its own, so
    /// a relative one names a different file there than it does here.
    pub fn parse(json: PathBuf, toml: PathBuf) -> Result<Self, String> {
        for path in [&json, &toml] {
            if !path.is_absolute() {
                return Err(format!(
                    "an mcp config is read by a child process, so `{}` must be absolute",
                    path.display()
                ));
            }
        }
        Ok(Self { json, toml })
    }

    /// The `{"mcpServers": ...}` document claude-code reads through `--mcp-config`.
    pub fn json(&self) -> &Path {
        &self.json
    }

    /// The `[mcp_servers.*]` fragment codex reads as the `config.toml` of its config home.
    pub fn toml(&self) -> &Path {
        &self.toml
    }

    /// Remove the `mcp-launch` copy once the harness that was handed it has exited, whatever
    /// way it ended.
    ///
    /// A mock server reads its own environment, not this file: the harness reads it only to
    /// learn what to spawn, and does so once, at its own startup. Nothing still depends on it
    /// once the harness process is gone, so the credentials it carries do not need to survive
    /// into the report the run directory becomes.
    pub fn scrub(&self) -> io::Result<()> {
        let Some(dir) = self.json.parent() else {
            return Ok(());
        };
        match fs::remove_dir_all(dir) {
            Ok(()) => Ok(()),
            Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(source),
        }
    }
}
