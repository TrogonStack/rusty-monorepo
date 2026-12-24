#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A config that has been read and validated as far as it can be without
/// talking to anything.
///
/// The file is parsed, the server is selected, and its declarations are known.
/// What is left is the values behind any `{ backend = ... }` vars, which is a
/// network read and so is not something a config loader should be doing on its
/// own. The caller builds a [`crate::secrets::Registry`] out of
/// [`PendingMcp::secrets`], fetches those, and calls [`PendingMcp::finish`].
///
/// Nothing before that point needs a reachable backend, so a config with a
/// syntax error is still reported as a syntax error on a machine that is
/// offline or holding an expired token.
#[derive(Debug)]
pub struct PendingMcp {
    pub(super) entry: McpServerEntry,
    pub secrets: SecretsSection,
}

impl PendingMcp {
    /// The `[secrets.backends]` entry this server names for its own OAuth
    /// credentials, readable before anything is fetched because it is a plain
    /// string rather than a var. Commands that only touch stored credentials
    /// need this and nothing else from the entry.
    pub fn server_secrets(&self) -> Option<&str> {
        self.entry.secrets.as_deref()
    }

    /// Every distinct secret this server's vars name.
    ///
    /// Deduplicated, because two vars pointing at the same coordinates are one
    /// read, and sorted so the order a caller sees does not depend on hashing.
    pub fn secret_vars(&self) -> Vec<SecretRead> {
        let Some(vars) = &self.entry.vars else {
            return Vec::new();
        };
        sorted_distinct(vars.values().filter_map(VarSource::secret_read))
    }

    pub fn finish(self, fetched: &FetchedSecrets) -> Result<LoadedMcp, ConfigError> {
        self.finish_with_env(fetched, &|name| std::env::var(name).ok())
    }

    pub(super) fn finish_with_env(
        self,
        fetched: &FetchedSecrets,
        environment: &impl Fn(&str) -> Option<String>,
    ) -> Result<LoadedMcp, ConfigError> {
        finish_mcp(self, fetched, environment)
    }
}
