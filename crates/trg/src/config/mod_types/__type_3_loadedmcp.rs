#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Everything one `trg mcp` invocation needs out of the config file.
///
/// Loaded in a single read so that `[mcp]` and `[secrets]` cannot drift apart
/// between two parses of the same file.
#[derive(Debug)]
pub struct LoadedMcp {
    pub server: ResolvedMcpServer,
    pub secrets: SecretsSection,
}
