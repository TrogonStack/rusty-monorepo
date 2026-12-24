//! Secret storage backends, addressed by name.
//!
//! A backend speaks opaque key-value: a [`SecretPath`] addresses a map, and a
//! [`SecretKey`] addresses one value inside that map. Nothing here knows about
//! OAuth. The adapter in [`crate::oauth::store`] is what projects rmcp's
//! `StoredCredentials` onto this model.
//!
//! Dispatch is an enum rather than `dyn`, so no call boxes a future or goes
//! through a vtable. Adding a kind is a variant plus an arm, and the compiler
//! then names every site that needs updating.

#![cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        acyclic_modules,
        reason = "Registry configuration resolves mirrors and named variables whose execution also requires the registry; extracting their common address model is tracked separately"
    )
)]
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
pub mod address;
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
pub mod config;
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
pub mod gcp;
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
pub mod keychain;
pub mod kv_v2;
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
pub mod mirror;
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
pub mod named;
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
pub mod onepassword;
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
pub mod openbao;
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
pub(crate) mod telemetry;
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
pub mod vars;

use std::collections::HashMap;
use std::fmt;

use secrecy::{ExposeSecret, SecretString};

pub use address::SecretAddress;
pub use config::{BackendConfig, BackendError, Registry, SecretsSection, ServerBackendError};
pub use gcp::{
    GcloudAccount, GcpAccount, GcpAccountError, GcpBackend, GcpProject, GcpProjectError, GcpReference, GcpSecretId,
    GcpSecretIdError, GcpVersion,
};
pub use keychain::{KeychainBackend, KeychainReference};
pub use mirror::{
    Fingerprint, Mirror, MirrorConfig, MirrorConfigError, MirrorError, MirrorName, MirrorNameError, MirrorOutcome,
    MirrorTarget, RawMirrorTarget, TargetOutcomes,
};
pub use named::{NamedSecretConfig, NamedSecretError, SecretName, SecretNameError};
pub use onepassword::{
    OnePasswordBackend, OnePasswordItem, OnePasswordItemFields, OnePasswordReference, OpAccount, OpRead,
    OpReferenceError, OpReferencePart,
};
pub use openbao::{OpenBaoBackend, OpenbaoReference, TokenError};
pub use vars::VarFetchError;

/// The kinds of backend that exist, as a closed set.
///
/// Named as a type rather than passed around as `&'static str` because the
/// kind is what decides how a var is addressed, and a dispatch on a string
/// would let a new backend slip through every match arm that has to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BackendKind {
    Keychain,
    Openbao,
    OnePassword,
    GcpSecretManager,
}

impl BackendKind {
    /// The `kind = "..."` spelling this is written with in the config file.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Keychain => "keychain",
            Self::Openbao => "openbao",
            Self::OnePassword => "onepassword",
            Self::GcpSecretManager => "gcp_secret_manager",
        }
    }

    /// Whether `trg` can write to a backend of this kind.
    ///
    /// 1Password items are managed in 1Password, so an error about a missing
    /// value there must not offer a `trg secret put` that would only fail.
    pub fn is_writable(self) -> bool {
        match self {
            Self::Keychain | Self::Openbao | Self::GcpSecretManager => true,
            Self::OnePassword => false,
        }
    }
}

impl fmt::Display for BackendKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[path = "mod_types/__type_1_secretserror.rs"]
mod __type_1_secretserror;
pub use self::__type_1_secretserror::SecretsError;

#[path = "mod_types/__type_2_credentialpatherror.rs"]
mod __type_2_credentialpatherror;
pub use self::__type_2_credentialpatherror::CredentialPathError;

#[path = "mod_types/__type_3_patherror.rs"]
mod __type_3_patherror;
pub use self::__type_3_patherror::PathError;

#[path = "mod_types/__type_4_keyerror.rs"]
mod __type_4_keyerror;
pub use self::__type_4_keyerror::KeyError;

#[path = "mod_types/__type_5_referror.rs"]
mod __type_5_referror;
pub use self::__type_5_referror::RefError;

#[path = "mod_types/__type_6_secretpath.rs"]
mod __type_6_secretpath;
pub use self::__type_6_secretpath::SecretPath;

#[path = "mod_types/__type_7_secretkey.rs"]
mod __type_7_secretkey;
pub use self::__type_7_secretkey::SecretKey;

#[path = "mod_types/__type_8_secretref.rs"]
mod __type_8_secretref;
pub use self::__type_8_secretref::SecretRef;

#[path = "mod_types/__type_9_secretmap.rs"]
mod __type_9_secretmap;
pub use self::__type_9_secretmap::SecretMap;

#[path = "mod_types/__type_10_backend.rs"]
mod __type_10_backend;
pub use self::__type_10_backend::Backend;

#[cfg(test)]
pub use fake::FakeFailure;

#[cfg(test)]
pub mod fake;

#[cfg(test)]
#[cfg_attr(dylint_lib = "trogon_dylint_lints", deny(acyclic_modules))]
mod tests;
