#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How a harness takes telemetry configuration, if at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarnessPassthrough {
    /// Configured through `OTEL_*` variables and its own switches.
    EnvVars,
    /// Configured through an `[otel]` table in its `config.toml`.
    CodexConfig,
    /// Exports nothing a run could forward.
    Unsupported,
}
