//! `[mcp.serve]`: where `trg mcp serve` listens and the token it asks for.
//!
//! The token is a var like any other in the config, so it is read from the
//! same places a server's secrets are, an environment variable or a secrets
//! backend. A token written into the file as a plain string is refused: the
//! point of the token is that nothing on disk holds it.

use std::path::Path;

use secrecy::SecretString;
use serde::Deserialize;

use super::{
    check_exec_addresses, check_mcp_addresses_in, check_signers, read_error, traced_load, ConfigError, FetchedSecrets,
    FileRoot, LoopbackAddr, RawVarSource, SecretRead, VarSite, VarSource,
};
use crate::secrets::SecretsSection;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ServeSectionRaw {
    #[serde(default)]
    listen: Option<LoopbackAddr>,
    #[serde(default)]
    token: Option<RawVarSource>,
}

/// A `[mcp.serve]` section that has been read and checked against the declared
/// backends, with the token's value still unread.
///
/// The same split [`super::PendingMcp`] makes, for the same reason: a syntax
/// error in the file should read as one on a machine whose backend is down.
#[derive(Debug)]
pub struct PendingServe {
    listen: Option<LoopbackAddr>,
    token: VarSource,
    pub secrets: SecretsSection,
}

impl PendingServe {
    /// The address to bind: the flag when one was given, else the config's.
    pub fn listen(&self, flag: Option<LoopbackAddr>) -> Result<LoopbackAddr, ConfigError> {
        flag.or(self.listen).ok_or(ConfigError::ServeListenMissing)
    }

    /// The secret the token names, if it reads one.
    pub fn secret_vars(&self) -> Vec<SecretRead> {
        self.token.secret_read().into_iter().collect()
    }

    pub fn finish(self, fetched: &FetchedSecrets) -> Result<SecretString, ConfigError> {
        self.finish_with_env(fetched, &|name| std::env::var(name).ok())
    }

    pub(super) fn finish_with_env(
        self,
        fetched: &FetchedSecrets,
        environment: &impl Fn(&str) -> Option<String>,
    ) -> Result<SecretString, ConfigError> {
        let token = self.token.resolve_with_env(fetched, environment)?;
        if token.trim().is_empty() {
            return Err(ConfigError::ServeTokenEmpty);
        }
        if token.trim() != token {
            return Err(ConfigError::ServeTokenWhitespace);
        }
        Ok(SecretString::new(token.into_boxed_str()))
    }
}

pub fn load_serve(path: &Path) -> Result<PendingServe, ConfigError> {
    traced_load(|| load_serve_at(path))
}

pub(super) fn load_serve_at(path: &Path) -> Result<PendingServe, ConfigError> {
    let text = std::fs::read_to_string(path).map_err(|e| read_error(path, e))?;
    let root: FileRoot = toml::from_str(&text)?;
    let secrets = root.secrets.unwrap_or_default();
    secrets.resolve_mirrors()?;
    secrets.check_named()?;
    check_signers(root.git.as_ref(), &secrets)?;
    check_exec_addresses(root.exec, &secrets)?;

    let mcp = root.mcp.ok_or(ConfigError::NoServeSection)?;
    let Some(serve) = mcp.serve else {
        return Err(ConfigError::NoServeSection);
    };
    let serve: ServeSectionRaw = serve.try_into()?;
    check_mcp_addresses_in(mcp.servers, &secrets)?;

    let token = serve.token.ok_or(ConfigError::ServeTokenMissing)?;
    // A default would put a token in the file by another route.
    if matches!(token, VarSource::Literal(_) | VarSource::Env { default: Some(_), .. }) {
        return Err(ConfigError::ServeTokenLiteral);
    }
    let token = token.into_resolved(&secrets, VarSite::mcp_serve_token)?;

    Ok(PendingServe {
        listen: serve.listen,
        token,
        secrets,
    })
}

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;
