//! `[secrets]` deserialisation and resolution into a [`Registry`].
//!
//! Backends are **addressed, never searched**. A server names exactly one
//! backend and that is the one used; there is no ordered list, no probing, and
//! no fallback to a second backend when the first fails.
//!
//! The one exception is a config *value* that opts in with `fallbacks = [...]`,
//! a list of full addresses read in order after its own. It is a property of that one
//! read, spelled out where the value is declared, and it exists only on values
//! `trg` reads. What `trg` writes, the OAuth credentials a server's `secrets`
//! names, is a bare backend name and has no such form. See
//! [`crate::secrets::vars`].
//!
//! Backend declarations resolve through [`RawVarSource`] only, so a backend can
//! read `{ env = "BAO_ADDR" }` but cannot read `{ secret = "..." }`. That keeps
//! bootstrap acyclic: nothing needed to reach a secret store may itself live in
//! a secret store.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use serde::Deserialize;

use super::gcp::{GcpAccount, GcpBackend, GcpProject};
use super::keychain::{KeychainBackend, DEFAULT_SERVICE};
use super::mirror::{self, Mirror, MirrorConfig, MirrorConfigError, MirrorName};
use super::named::{NamedSecretConfig, NamedSecretError, SecretName};
use super::onepassword::{OnePasswordBackend, OpAccount};
use super::openbao::{
    expand_tilde, OpenBaoBackend, OpenBaoBuildError, OpenBaoSettings, TokenSource, DEFAULT_TIMEOUT_MS,
};
use super::{Backend, BackendKind};
use crate::config::{FetchedSecrets, RawVarSource, SecretRead, SecretVarError, VarResolveError, VarSite};

/// The `[secrets]` table.
#[derive(Debug, Default, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct SecretsSection {
    #[serde(default)]
    pub backends: HashMap<String, BackendConfig>,
    #[serde(default)]
    pub mirrors: BTreeMap<MirrorName, MirrorConfig>,
    #[serde(default)]
    pub vars: BTreeMap<SecretName, NamedSecretConfig>,
}

impl SecretsSection {
    /// The kind a name was declared with, for the second config phase to
    /// decide how a var naming it must be addressed.
    pub fn kind_of(&self, name: &str) -> Option<BackendKind> {
        self.backends.get(name).map(BackendConfig::kind)
    }

    /// Every declared name, sorted, so an error about an undeclared one can
    /// show what was on offer instead.
    pub fn declared_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.backends.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    /// The declared mirrors, checked against the declared backends.
    ///
    /// Run at config load as well as by `trg secret mirror`, so a mirror that
    /// could never apply is a config error wherever the file is read, not a
    /// surprise the first time someone mirrors.
    pub fn resolve_mirrors(&self) -> Result<Vec<Mirror>, MirrorConfigError> {
        mirror::resolve_all(self)
    }

    /// Every declared named secret, in name order, against the declared
    /// backends.
    ///
    /// Run at config load for the same reason as the mirrors: a secret that
    /// could never be read is a config error wherever the file is read.
    pub fn resolve_named_all(&self) -> Result<BTreeMap<SecretName, SecretRead>, SecretVarError> {
        self.vars
            .iter()
            .map(|(name, config)| self.resolve_named_one(name, config).map(|read| (name.clone(), read)))
            .collect()
    }

    /// The load-time check alone, for callers that do not want the reads.
    pub fn check_named(&self) -> Result<(), SecretVarError> {
        self.resolve_named_all().map(drop)
    }

    /// The one secret a caller asked for by name.
    pub fn resolve_named(&self, name: &SecretName) -> Result<SecretRead, NamedSecretError> {
        let Some(config) = self.vars.get(name) else {
            return Err(if self.vars.is_empty() {
                NamedSecretError::NoneDeclared { name: name.clone() }
            } else {
                NamedSecretError::Unknown {
                    name: name.clone(),
                    declared: self.vars.keys().map(SecretName::as_str).collect::<Vec<_>>().join(", "),
                }
            });
        };
        Ok(self.resolve_named_one(name, config)?)
    }

    fn resolve_named_one(&self, name: &SecretName, config: &NamedSecretConfig) -> Result<SecretRead, SecretVarError> {
        let resolved = config
            .clone()
            .into_source()
            .into_resolved(self, || VarSite::named_secret(name.as_str()))?;
        Ok(resolved.secret_read().expect("a secret table always reads a secret"))
    }
}

#[path = "config_types/__type_1_backendconfig.rs"]
mod __type_1_backendconfig;
pub use self::__type_1_backendconfig::BackendConfig;

#[path = "config_types/__type_2_keychainconfig.rs"]
mod __type_2_keychainconfig;
pub use self::__type_2_keychainconfig::KeychainConfig;

#[path = "config_types/__type_3_onepasswordconfig.rs"]
mod __type_3_onepasswordconfig;
pub use self::__type_3_onepasswordconfig::OnePasswordConfig;

#[path = "config_types/__type_4_gcpsecretmanagerconfig.rs"]
mod __type_4_gcpsecretmanagerconfig;
pub use self::__type_4_gcpsecretmanagerconfig::GcpSecretManagerConfig;

#[path = "config_types/__type_5_openbaoconfig.rs"]
mod __type_5_openbaoconfig;
pub use self::__type_5_openbaoconfig::OpenbaoConfig;

#[path = "config_types/__type_6_backenderror.rs"]
mod __type_6_backenderror;
pub use self::__type_6_backenderror::BackendError;

#[path = "config_types/__type_7_registry.rs"]
mod __type_7_registry;
pub use self::__type_7_registry::Registry;

#[path = "config_types/__type_8_serverbackenderror.rs"]
mod __type_8_serverbackenderror;
pub use self::__type_8_serverbackenderror::ServerBackendError;

fn build(name: &str, config: &BackendConfig) -> Result<Backend, BackendError> {
    match config {
        BackendConfig::Keychain(KeychainConfig { service }) => Ok(Backend::Keychain(KeychainBackend::new(
            service.clone().unwrap_or_else(|| DEFAULT_SERVICE.to_string()),
        ))),
        BackendConfig::Openbao(openbao) => {
            let OpenbaoConfig {
                addr,
                mount,
                path_prefix,
                owner,
                machine_id,
                token_file,
                token,
                ca_cert_file,
                timeout_ms,
            } = openbao.as_ref();
            for (field, source) in [("addr", Some(addr)), ("token", token.as_ref())] {
                if source.is_some_and(|s| s.reads_secret()) {
                    return Err(BackendError::SecretVar {
                        name: name.to_string(),
                        field,
                    });
                }
            }

            let addr = addr
                .resolve_bootstrap(&FetchedSecrets::new())
                .map_err(|cause| BackendError::Resolve {
                    name: name.to_string(),
                    field: "addr",
                    cause: Box::new(cause),
                })?;

            let token = match (token_file, token) {
                (Some(file), None) => TokenSource::File(expand_tilde(file)),
                (None, Some(var)) => TokenSource::Var(var.clone()),
                (None, None) => {
                    return Err(BackendError::TokenSource {
                        name: name.to_string(),
                        found: "neither",
                    })
                }
                (Some(_), Some(_)) => {
                    return Err(BackendError::TokenSource {
                        name: name.to_string(),
                        found: "both",
                    })
                }
            };

            // Two separate axes, and neither is derived from anything.
            //
            // `owner` says whose credential it is, which is the boundary an
            // ACL draws. `machine_id` says which holder may refresh it, which
            // matters only where a provider rotates refresh tokens and treats
            // a reused one as replay. One person on two machines is one owner
            // and two holders, so neither substitutes for the other.
            let settings = OpenBaoSettings {
                addr,
                mount: mount.clone(),
                path_prefix: path_prefix.clone(),
                owner: owner.clone(),
                machine_id: machine_id.clone(),
                token,
                ca_cert_file: ca_cert_file.as_deref().map(expand_tilde),
                timeout: Duration::from_millis(timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS)),
            };

            OpenBaoBackend::new(settings)
                .map(Backend::OpenBao)
                .map_err(|cause| BackendError::Build {
                    name: name.to_string(),
                    cause,
                })
        }
        BackendConfig::OnePassword(OnePasswordConfig { account }) => {
            Ok(Backend::OnePassword(OnePasswordBackend::new(account.clone())))
        }
        BackendConfig::GcpSecretManager(GcpSecretManagerConfig { project, account }) => {
            Ok(Backend::Gcp(GcpBackend::new(project.clone(), account.clone())))
        }
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
