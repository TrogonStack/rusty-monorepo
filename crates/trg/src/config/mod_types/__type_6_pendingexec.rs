#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// An exec entry that has been read and validated, with its secret vars
/// still unread — the same split [`PendingMcp`] makes, for the same reason:
/// a config with a syntax error should read as one whether or not a backend
/// it names is reachable.
#[derive(Debug)]
pub struct PendingExec {
    pub(super) entry: ExecEntry,
    pub secrets: SecretsSection,
}

impl PendingExec {
    /// Every distinct secret this entry's `env` names, deduplicated and
    /// sorted for the same reason [`PendingMcp::secret_vars`] is.
    pub fn secret_vars(&self) -> Vec<SecretRead> {
        sorted_distinct(self.entry.env.values().flat_map(EnvValue::secret_reads))
    }

    pub fn finish(self, fetched: &FetchedSecrets) -> Result<LoadedExec, ConfigError> {
        self.finish_with_env(fetched, &|name| std::env::var(name).ok())
    }

    pub(super) fn finish_with_env(
        self,
        fetched: &FetchedSecrets,
        environment: &impl Fn(&str) -> Option<String>,
    ) -> Result<LoadedExec, ConfigError> {
        finish_exec(self, fetched, environment)
    }
}
