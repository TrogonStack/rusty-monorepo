use std::collections::HashMap;
use std::fmt;

mod constants;
use constants::VAR_SOURCE_EXPECTED;

use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;

use crate::secrets::onepassword::{OnePasswordReference, OpReferenceError};
use crate::secrets::{
    BackendKind, GcpReference, GcpSecretId, GcpSecretIdError, KeyError, KeychainReference, OpenbaoReference, PathError,
    SecretAddress, SecretKey, SecretPath, SecretsSection,
};

/// How a declaration addresses its value, in the one vocabulary it chose.
///
/// Each backend kind speaks exactly one of these, and each has a spelling no
/// other shares, so the shape of a table alone says which was meant and a
/// table that blends two cannot be built. Which vocabulary the named backend
/// speaks is only known once the whole document is read, so that comparison is
/// [`SecretVar::resolve_at`]'s; everything that can be refused without it is
/// refused here, while the file is parsed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RawAddress {
    /// `path` and `key`, the vocabulary of `keychain` and `openbao`.
    PathKey { path: String, key: String },
    /// `ref`, the vocabulary of `onepassword`.
    Reference(String),
    /// `secret`, the vocabulary of `gcp_secret_manager`, whose secrets hold
    /// one value each and so have an id and no fields.
    Secret(String),
}

impl RawAddress {
    pub fn vocabulary(&self) -> Vocabulary {
        match self {
            Self::PathKey { .. } => Vocabulary::PathKey,
            Self::Reference(_) => Vocabulary::Reference,
            Self::Secret(_) => Vocabulary::Secret,
        }
    }

    /// The fields as the file spells them, in the order they are written.
    pub fn fields(&self) -> Vec<(&'static str, &str)> {
        match self {
            Self::PathKey { path, key } => vec![("path", path), ("key", key)],
            Self::Reference(reference) => vec![("ref", reference)],
            Self::Secret(secret) => vec![("secret", secret)],
        }
    }

    /// The address fields as the optional spellings a table or a flag set
    /// offers, which is the one place a partial or blended shape can show up.
    pub fn from_parts(
        backend: &str,
        path: Option<String>,
        key: Option<String>,
        reference: Option<String>,
        secret: Option<String>,
    ) -> Result<Self, AddressShapeError> {
        let backend = backend.to_string();
        match (path, key, reference, secret) {
            (Some(path), Some(key), None, None) => Ok(Self::PathKey { path, key }),
            (None, None, Some(reference), None) => Ok(Self::Reference(reference)),
            (None, None, None, Some(secret)) => Ok(Self::Secret(secret)),
            (Some(_), None, None, None) => Err(AddressShapeError::Incomplete {
                backend,
                present: "path",
                missing: "key",
            }),
            (None, Some(_), None, None) => Err(AddressShapeError::Incomplete {
                backend,
                present: "key",
                missing: "path",
            }),
            (None, None, None, None) => Err(AddressShapeError::Empty { backend }),
            (path, key, reference, secret) => {
                let given = [
                    ("path", path.is_some()),
                    ("key", key.is_some()),
                    ("ref", reference.is_some()),
                    ("secret", secret.is_some()),
                ]
                .into_iter()
                .filter(|(_, present)| *present)
                .map(|(field, _)| format!("`{field}`"))
                .collect::<Vec<_>>()
                .join(", ");
                Err(AddressShapeError::Mixed { backend, given })
            }
        }
    }
}

#[path = "var_types/__type_1_vocabulary.rs"]
mod __type_1_vocabulary;
pub use self::__type_1_vocabulary::Vocabulary;

#[path = "var_types/__type_2_addressshapeerror.rs"]
mod __type_2_addressshapeerror;
pub use self::__type_2_addressshapeerror::AddressShapeError;

#[path = "var_types/__type_3_rawsecretvar.rs"]
mod __type_3_rawsecretvar;
pub use self::__type_3_rawsecretvar::RawSecretVar;

#[path = "var_types/__type_4_rawsecretvarfields.rs"]
mod __type_4_rawsecretvarfields;
pub(crate) use self::__type_4_rawsecretvarfields::RawSecretVarFields;

/// Deserialise `T` out of a TOML value already read, keeping its own message.
///
/// Used where a shape is chosen by what the table holds rather than by trying
/// each variant in turn, because trying each in turn reports only that none
/// of them matched and loses the one message that names the mistake.
pub(crate) fn from_toml_value<'de, T: Deserialize<'de>, E: serde::de::Error>(value: toml::Value) -> Result<T, E> {
    T::deserialize(value).map_err(|e| E::custom(e.message()))
}

#[path = "var_types/__type_5_varsite.rs"]
mod __type_5_varsite;
pub use self::__type_5_varsite::VarSite;

#[path = "var_types/__type_6_secretvarerror.rs"]
mod __type_6_secretvarerror;
pub use self::__type_6_secretvarerror::SecretVarError;

#[path = "var_types/__type_7_secretvar.rs"]
mod __type_7_secretvar;
pub use self::__type_7_secretvar::SecretVar;

#[path = "var_types/__type_8_secretread.rs"]
mod __type_8_secretread;
pub use self::__type_8_secretread::SecretRead;

/// Read a raw declaration in the vocabulary of one backend kind.
///
/// Split out of [`SecretVar::resolve`] so the dispatch on kind reads as the
/// one place that says how each backend is addressed. A kind added to
/// [`BackendKind`] cannot be forgotten here. The shape of the address is
/// already known to be whole, so all that is left to refuse is a vocabulary
/// the kind does not speak and a value that does not parse.
fn parse_address(kind: BackendKind, raw: &RawSecretVar, site: &VarSite) -> Result<SecretAddress, SecretVarError> {
    let given = raw.address.vocabulary();
    if given != Vocabulary::of(kind) {
        return Err(SecretVarError::WrongVocabulary {
            site: site.clone(),
            backend: raw.backend.clone(),
            kind,
            given,
        });
    }
    match (&raw.address, kind) {
        (RawAddress::PathKey { path, key }, BackendKind::Keychain | BackendKind::Openbao) => {
            let path = SecretPath::parse(path).map_err(|cause| SecretVarError::Path {
                site: site.clone(),
                cause,
            })?;
            let key = SecretKey::parse(key).map_err(|cause| SecretVarError::Key {
                site: site.clone(),
                cause,
            })?;
            Ok(match kind {
                BackendKind::Keychain => SecretAddress::Keychain(KeychainReference::new(path, key)),
                _ => SecretAddress::Openbao(OpenbaoReference::new(path, key)),
            })
        }
        (RawAddress::Secret(id), BackendKind::GcpSecretManager) => GcpSecretId::parse(id)
            .map(|id| SecretAddress::GcpSecretManager(GcpReference::new(id)))
            .map_err(|cause| SecretVarError::SecretId {
                site: site.clone(),
                cause,
            }),
        (RawAddress::Reference(reference), BackendKind::OnePassword) => OnePasswordReference::parse(reference)
            .map(|r| SecretAddress::OnePassword(Box::new(r)))
            .map_err(|cause| SecretVarError::Reference {
                site: site.clone(),
                cause,
            }),
        _ => Err(SecretVarError::WrongVocabulary {
            site: site.clone(),
            backend: raw.backend.clone(),
            kind,
            given,
        }),
    }
}

/// A TOML basic string, always on one line, because an inline table is.
fn toml_basic_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for c in raw.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[path = "var_types/__type_9_fetchedsecrets.rs"]
mod __type_9_fetchedsecrets;
pub use self::__type_9_fetchedsecrets::FetchedSecrets;

#[path = "var_types/__type_10_varsource.rs"]
mod __type_10_varsource;
pub use self::__type_10_varsource::VarSource;

#[path = "var_types/__type_11_withfallbacks.rs"]
mod __type_11_withfallbacks;
pub use self::__type_11_withfallbacks::WithFallbacks;

/// A [`VarSource`] as deserialised, before its backend is known.
pub type RawVarSource = VarSource<RawSecretVar>;

impl RawVarSource {
    /// Check this source's secret, if it has one, against the declared
    /// backends.
    pub fn into_resolved(
        self,
        secrets: &SecretsSection,
        site: impl Fn() -> VarSite,
    ) -> Result<VarSource, SecretVarError> {
        Ok(match self {
            VarSource::Literal(s) => VarSource::Literal(s),
            VarSource::Env { env, default } => VarSource::Env { env, default },
            VarSource::Secret(raw) => VarSource::Secret(SecretVar::resolve(&raw, secrets, site())?),
            VarSource::SecretWithFallbacks(raw) => {
                if raw.fallbacks.is_empty() {
                    return Err(SecretVarError::EmptyFallbacks { site: site() });
                }
                VarSource::SecretWithFallbacks(Box::new(WithFallbacks {
                    primary: SecretVar::resolve(&raw.primary, secrets, site())?,
                    fallbacks: raw
                        .fallbacks
                        .iter()
                        .map(|fallback| SecretVar::resolve(fallback, secrets, site()))
                        .collect::<Result<_, _>>()?,
                }))
            }
        })
    }

    /// Resolve a backend declaration's own var, which may not itself come
    /// from a backend.
    ///
    /// A separate method from [`VarSource::resolve`] because these are read
    /// while the registry is still being built, so there is nothing to read a
    /// secret out of yet. [`crate::secrets::BackendError::SecretVar`] rejects
    /// the attempt with the config still in view; this arm is what remains if
    /// anything ever reaches here without that check.
    pub fn resolve_bootstrap(&self, _fetched: &FetchedSecrets) -> Result<String, VarResolveError> {
        match self {
            VarSource::Literal(s) => Ok(s.clone()),
            VarSource::Env { env, default } => resolve_env(env, default.as_deref()),
            VarSource::Secret(raw) => Err(VarResolveError::SecretInDeclaration(raw.backend.clone())),
            VarSource::SecretWithFallbacks(raw) => {
                Err(VarResolveError::SecretInDeclaration(raw.primary.backend.clone()))
            }
        }
    }
}

fn resolve_env(name: &str, default: Option<&str>) -> Result<String, VarResolveError> {
    resolve_env_with(name, default, &|name| std::env::var(name).ok())
}

fn resolve_env_with(
    name: &str,
    default: Option<&str>,
    environment: &impl Fn(&str) -> Option<String>,
) -> Result<String, VarResolveError> {
    match environment(name) {
        Some(v) => Ok(v),
        None => default
            .map(str::to_string)
            .ok_or_else(|| VarResolveError::MissingEnv(name.to_string())),
    }
}

#[path = "var_types/__type_12_varresolveerror.rs"]
mod __type_12_varresolveerror;
pub use self::__type_12_varresolveerror::VarResolveError;

#[path = "var_types/__type_13_envvalue.rs"]
mod __type_13_envvalue;
pub use self::__type_13_envvalue::EnvValue;

/// An [`EnvValue`] as deserialised, before its backends are known.
pub type RawEnvValue = EnvValue<RawSecretVar>;

impl RawEnvValue {
    /// Check every secret in this value against the declared backends.
    pub fn into_resolved(
        self,
        secrets: &SecretsSection,
        site: impl Fn() -> VarSite,
    ) -> Result<EnvValue, SecretVarError> {
        Ok(match self {
            EnvValue::Scalar(v) => EnvValue::Scalar(v.into_resolved(secrets, &site)?),
            EnvValue::Composed(segs) => EnvValue::Composed(
                segs.into_iter()
                    .map(|s| s.into_resolved(secrets, &site))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
        })
    }
}

#[path = "var_types/__type_14_varref.rs"]
mod __type_14_varref;
pub use self::__type_14_varref::VarRef;

#[path = "var_types/__type_15_segment.rs"]
mod __type_15_segment;
pub use self::__type_15_segment::Segment;

#[path = "var_types/__type_16_vartemplate.rs"]
mod __type_16_vartemplate;
pub use self::__type_16_vartemplate::VarTemplate;

#[cfg(test)]
#[path = "var_tests.rs"]
mod tests;
