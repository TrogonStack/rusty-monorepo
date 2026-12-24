//! One-way mirroring of a value from one backend into another.
//!
//! The source stays the source of truth: a mirror copies a value toward a
//! target `trg` can write to, and never reads the target back as an input.
//! That is also why a mirror is a declaration rather than a flag on
//! `trg secret put`. The pair is what is worth keeping, so that running it
//! again converges on the same state instead of depending on whoever typed
//! the pipeline last.
//!
//! Whether two values agree is decided by a [`Fingerprint`], never by
//! comparing or printing the values themselves.

mod constants;
mod openssh;
mod transit;
use constants::SOURCE_KEY;
use std::collections::HashMap;
use std::fmt;

use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tracing::field::Empty;
use tracing::Instrument;

use super::telemetry::record_error;
use super::vars::{self, VarFetchError};
use super::{
    Backend, BackendConfig, BackendError, BackendKind, GcpProject, GcpSecretId, SecretAddress, SecretKey, SecretPath,
    SecretsError, SecretsSection,
};
use crate::config::signers::{TransitKeyName, TransitMount};
use crate::config::{
    AddressShapeError, FetchedSecrets, RawAddress, RawSecretVar, SecretRead, SecretVar, SecretVarError, VarSite,
};
use crate::git::ssh::transit_key::TransitKeyError;
use crate::secrets::openbao::WrapError;
use crate::telemetry::semconv::trg::SECRETS_BACKEND_NAME;
use openssh::{SourceKey, SourceKeyError};

/// `<byte length>:<sha256>` of a value with one trailing newline removed.
///
/// One newline comes off because a backend may add one on the way in, and a
/// value that differs only by that is the same value. The length leads so an
/// empty value can never be mistaken for an agreeing one: its digest is a
/// constant, but its length is not a length any real secret has.
#[derive(Clone, PartialEq, Eq)]
pub struct Fingerprint {
    length: usize,
    digest: [u8; 32],
}

impl Fingerprint {
    pub fn of(value: &str) -> Self {
        let value = value.strip_suffix('\n').unwrap_or(value);
        Self {
            length: value.len(),
            digest: Sha256::digest(value.as_bytes()).into(),
        }
    }

    /// The fingerprint of every byte, trailing newline included.
    ///
    /// For a backend that stores bytes as given, where a value ending in a
    /// newline (a PEM key) and the same value without it are two values, and
    /// treating them as one would report as in sync a target that is not.
    pub fn exact(value: &str) -> Self {
        Self {
            length: value.len(),
            digest: Sha256::digest(value.as_bytes()).into(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.length, crate::agentskills::hex_encode(self.digest))
    }
}

/// Redacted to the length, because a digest of a weak secret is a way to
/// guess it and this type reaches `Debug` through the error types.
impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint({} bytes)", self.length)
    }
}

#[path = "mirror_types/__type_1_mirrorname.rs"]
mod __type_1_mirrorname;
pub use self::__type_1_mirrorname::MirrorName;

#[path = "mirror_types/__type_2_mirrornameerror.rs"]
mod __type_2_mirrornameerror;
pub use self::__type_2_mirrornameerror::MirrorNameError;

#[path = "mirror_types/__type_3_mirrorconfig.rs"]
mod __type_3_mirrorconfig;
pub use self::__type_3_mirrorconfig::MirrorConfig;

#[path = "mirror_types/__type_4_rawmirrortarget.rs"]
mod __type_4_rawmirrortarget;
pub use self::__type_4_rawmirrortarget::RawMirrorTarget;

#[path = "mirror_types/__type_5_rawtransittarget.rs"]
mod __type_5_rawtransittarget;
pub use self::__type_5_rawtransittarget::RawTransitTarget;

#[path = "mirror_types/__type_6_rawmirrortargetfields.rs"]
mod __type_6_rawmirrortargetfields;
pub use self::__type_6_rawmirrortargetfields::RawMirrorTargetFields;

#[path = "mirror_types/__type_7_rawmirrortargeterror.rs"]
mod __type_7_rawmirrortargeterror;
pub use self::__type_7_rawmirrortargeterror::RawMirrorTargetError;

#[path = "mirror_types/__type_8_valuetarget.rs"]
mod __type_8_valuetarget;
pub use self::__type_8_valuetarget::ValueTarget;

#[path = "mirror_types/__type_9_secrettarget.rs"]
mod __type_9_secrettarget;
pub use self::__type_9_secrettarget::SecretTarget;

#[path = "mirror_types/__type_10_transittarget.rs"]
mod __type_10_transittarget;
pub use self::__type_10_transittarget::TransitTarget;

#[path = "mirror_types/__type_11_mirrortarget.rs"]
mod __type_11_mirrortarget;
pub use self::__type_11_mirrortarget::MirrorTarget;

#[path = "mirror_types/__type_12_mirror.rs"]
mod __type_12_mirror;
pub use self::__type_12_mirror::Mirror;

#[path = "mirror_types/__type_13_mirrorconfigerror.rs"]
mod __type_13_mirrorconfigerror;
pub use self::__type_13_mirrorconfigerror::MirrorConfigError;

/// Resolve every declared mirror, in name order, so output and errors do not
/// depend on how the file happened to be arranged.
pub fn resolve_all(secrets: &SecretsSection) -> Result<Vec<Mirror>, MirrorConfigError> {
    let mut out = Vec::with_capacity(secrets.mirrors.len());
    let mut claimed: HashMap<SecretVar, MirrorName> = HashMap::new();
    let mut claimed_transit: HashMap<(String, String, String), MirrorName> = HashMap::new();
    let mut claimed_secrets: HashMap<(GcpProject, GcpSecretId), MirrorName> = HashMap::new();
    let mut paths: HashMap<(String, SecretPath), (MirrorName, SecretVar)> = HashMap::new();

    for (name, config) in &secrets.mirrors {
        let mirror = resolve_one(name, config, secrets)?;
        for target in &mirror.targets {
            let target = match target {
                MirrorTarget::Value(target) => target,
                MirrorTarget::Secret(target) => {
                    let at = (target.project.clone(), target.secret.clone());
                    match claimed_secrets.get(&at) {
                        Some(first) if first == name => {
                            return Err(MirrorConfigError::RepeatedTarget {
                                name: name.clone(),
                                target: target.var.to_string(),
                            })
                        }
                        Some(first) => {
                            return Err(MirrorConfigError::DuplicateTarget {
                                name: name.clone(),
                                first: first.clone(),
                                target: target.var.to_string(),
                            })
                        }
                        None => {
                            claimed_secrets.insert(at, name.clone());
                        }
                    }
                    match claimed.get(&target.var) {
                        Some(first) if first == name => {
                            return Err(MirrorConfigError::RepeatedTarget {
                                name: name.clone(),
                                target: target.var.to_string(),
                            })
                        }
                        Some(first) => {
                            return Err(MirrorConfigError::DuplicateTarget {
                                name: name.clone(),
                                first: first.clone(),
                                target: target.var.to_string(),
                            })
                        }
                        None => {
                            claimed.insert(target.var.clone(), name.clone());
                        }
                    }
                    continue;
                }
                MirrorTarget::Transit(target) => {
                    let at = (
                        target.endpoint.clone(),
                        target.mount.as_str().to_string(),
                        target.key.as_str().to_string(),
                    );
                    let described = MirrorTarget::Transit(target.clone()).address();
                    match claimed_transit.get(&at) {
                        Some(first) if first == name => {
                            return Err(MirrorConfigError::RepeatedTarget {
                                name: name.clone(),
                                target: described,
                            })
                        }
                        Some(first) => {
                            return Err(MirrorConfigError::DuplicateTarget {
                                name: name.clone(),
                                first: first.clone(),
                                target: described,
                            })
                        }
                        None => {
                            claimed_transit.insert(at, name.clone());
                        }
                    }
                    continue;
                }
            };
            match claimed.get(&target.var) {
                Some(first) if first == name => {
                    return Err(MirrorConfigError::RepeatedTarget {
                        name: name.clone(),
                        target: target.var.to_string(),
                    })
                }
                Some(first) => {
                    return Err(MirrorConfigError::DuplicateTarget {
                        name: name.clone(),
                        first: first.clone(),
                        target: target.var.to_string(),
                    })
                }
                None => {
                    claimed.insert(target.var.clone(), name.clone());
                }
            }
            let at = (target.var.backend().to_string(), target.path.clone());
            match paths.get(&at) {
                Some((first, source)) if source != &mirror.source => {
                    return Err(MirrorConfigError::ConflictingSource {
                        name: name.clone(),
                        first: first.clone(),
                        backend: at.0,
                        path: at.1.to_string(),
                    })
                }
                Some(_) => {}
                None => {
                    paths.insert(at, (name.clone(), mirror.source.clone()));
                }
            }
        }
        out.push(mirror);
    }

    Ok(out)
}

fn resolve_one(
    name: &MirrorName,
    config: &MirrorConfig,
    secrets: &SecretsSection,
) -> Result<Mirror, MirrorConfigError> {
    if config.targets.is_empty() {
        return Err(MirrorConfigError::NoTargets { name: name.clone() });
    }
    let source = SecretVar::resolve(&config.source, secrets, VarSite::mirror(name.as_str(), "source"))?;

    let mut targets = Vec::with_capacity(config.targets.len());
    for (offset, raw) in config.targets.iter().enumerate() {
        let side = format!("targets[{offset}]");
        let raw = match raw {
            RawMirrorTarget::Transit(transit) => {
                targets.push(MirrorTarget::Transit(resolve_transit(name, transit, secrets)?));
                continue;
            }
            RawMirrorTarget::Var(raw) => raw,
        };
        let var = SecretVar::resolve(raw, secrets, VarSite::mirror(name.as_str(), &side))?;

        let kind = var.address().backend_kind();
        if !kind.is_writable() {
            return Err(MirrorConfigError::TargetNotWritable {
                name: name.clone(),
                backend: var.backend().to_string(),
                kind,
            });
        }
        if source == var {
            return Err(MirrorConfigError::SameAddress {
                name: name.clone(),
                address: source.to_string(),
            });
        }
        if let SecretAddress::GcpSecretManager(r) = var.address() {
            // A secret holds one value and records no origin beside it, so
            // there is no `source` key to reserve and no path to share.
            let secret = r.secret().clone();
            let Some(BackendConfig::GcpSecretManager(gcp)) = secrets.backends.get(var.backend()) else {
                unreachable!("a gcp address is only resolved against a gcp backend")
            };
            let project = gcp.project.clone();
            targets.push(MirrorTarget::Secret(SecretTarget { var, project, secret }));
            continue;
        }
        let Some((path, key)) = var.address().path_key() else {
            unreachable!("a writable kind is addressed by path and key")
        };
        if key.as_str() == SOURCE_KEY {
            return Err(MirrorConfigError::ReservedKey { name: name.clone() });
        }
        let (path, key) = (path.clone(), key.clone());
        targets.push(MirrorTarget::Value(ValueTarget { var, path, key }));
    }

    Ok(Mirror {
        name: name.clone(),
        source,
        targets,
    })
}

fn resolve_transit(
    name: &MirrorName,
    raw: &RawTransitTarget,
    secrets: &SecretsSection,
) -> Result<TransitTarget, MirrorConfigError> {
    let key = raw.transit_key.as_str();
    match secrets.kind_of(&raw.backend) {
        None => {
            return Err(MirrorConfigError::UndeclaredTransitBackend {
                name: name.clone(),
                backend: raw.backend.clone(),
                declared: secrets.declared_names().join(", "),
            })
        }
        Some(BackendKind::Openbao) => {}
        Some(kind) => {
            return Err(MirrorConfigError::TransitNotOpenbao {
                name: name.clone(),
                backend: raw.backend.clone(),
                kind,
            })
        }
    }
    let segment = |field: &'static str, value: &str| MirrorConfigError::TransitSegment {
        name: name.clone(),
        field,
        value: value.to_string(),
    };
    let key = TransitKeyName::parse(key).ok_or_else(|| segment("transit_key", key))?;
    let mount = match raw.transit_mount.as_deref() {
        None => TransitMount::default(),
        Some(mount) => TransitMount::parse(mount).ok_or_else(|| segment("transit_mount", mount))?,
    };
    let endpoint = match secrets.backends.get(&raw.backend) {
        Some(BackendConfig::Openbao(config)) => config
            .addr
            .resolve_bootstrap(&FetchedSecrets::new())
            .map(|addr| canonical_endpoint(&addr))
            .unwrap_or_else(|_| format!("backend:{}", raw.backend)),
        _ => format!("backend:{}", raw.backend),
    };
    Ok(TransitTarget {
        backend: raw.backend.clone(),
        endpoint,
        key,
        mount,
    })
}

/// The server an OpenBao address reaches, spelled one way: the host
/// lowercased and a default port dropped, as URL parsing does, and no trailing
/// `/`. An address that does not parse is compared as written.
fn canonical_endpoint(addr: &str) -> String {
    reqwest::Url::parse(addr)
        .map(|url| url.as_str().trim_end_matches('/').to_string())
        .unwrap_or_else(|_| addr.trim_end_matches('/').to_string())
}

#[path = "mirror_types/__type_14_mirroroutcome.rs"]
mod __type_14_mirroroutcome;
pub use self::__type_14_mirroroutcome::MirrorOutcome;

#[path = "mirror_types/__type_15_mirrorerror.rs"]
mod __type_15_mirrorerror;
pub use self::__type_15_mirrorerror::MirrorError;

fn exposure(exportable: bool, allow_plaintext_backup: bool) -> &'static str {
    match (exportable, allow_plaintext_backup) {
        (true, true) => "is exportable and allows plaintext backup",
        (true, false) => "is exportable",
        _ => "allows plaintext backup",
    }
}

/// What each target of one mirror did, in the order the mirror lists them.
pub type TargetOutcomes = Vec<Result<MirrorOutcome, MirrorError>>;

/// Bring every target of a mirror in line with its source, or report how it
/// would.
///
/// The source is read once for all of them, and an empty or unreadable source
/// is the one failure that stops every target. After that each target stands
/// alone, so one backend being down does not hide that the others are in
/// sync or still drifted.
///
/// A dry run reads both sides and writes nothing. An applied run writes only
/// when the fingerprints differ, then reads the target back and fails if what
/// it holds is not what was written, since a write the backend acknowledged
/// but did not keep must not be reported as mirrored.
pub async fn mirror<F>(resolve: &F, mirror: &Mirror, apply: bool) -> Result<TargetOutcomes, MirrorError>
where
    F: Fn(&str) -> Result<Backend, BackendError>,
{
    let source = SecretRead::from(mirror.source.clone());
    let fetched = vars::fetch_with(resolve, std::slice::from_ref(&source)).await?;
    let Some(value) = fetched.get(&source) else {
        unreachable!("a fetch answers for every var it was asked about")
    };
    let wanted = Fingerprint::of(value.expose_secret());
    let wanted_exact = Fingerprint::exact(value.expose_secret());
    if wanted.is_empty() {
        return Err(MirrorError::EmptySource);
    }
    let reference = mirror.source_reference();
    let key = mirror
        .targets
        .iter()
        .any(|target| matches!(target, MirrorTarget::Transit(_)))
        .then(|| openssh::parse(value.expose_secret()));

    let mut outcomes = Vec::with_capacity(mirror.targets.len());
    for target in &mirror.targets {
        let span = tracing::info_span!(
            "mirror target",
            { SECRETS_BACKEND_NAME } = target.backend(),
            "error.type" = Empty,
            "otel.status_code" = Empty,
        );
        let outcome = match (target, &key) {
            (MirrorTarget::Value(target), _) => {
                sync_target(resolve, target, value, &wanted, &reference, apply)
                    .instrument(span.clone())
                    .await
            }
            (MirrorTarget::Secret(target), _) => {
                sync_secret(resolve, target, value, &wanted_exact, apply)
                    .instrument(span.clone())
                    .await
            }
            (MirrorTarget::Transit(target), Some(key)) => {
                sync_transit(resolve, target, key, apply).instrument(span.clone()).await
            }
            (MirrorTarget::Transit(_), None) => unreachable!("a key is parsed whenever a Transit target exists"),
        };
        if let Err(e) = &outcome {
            record_error(&span, e.error_type());
        }
        outcomes.push(outcome);
    }
    Ok(outcomes)
}

async fn sync_transit<F>(
    resolve: &F,
    target: &TransitTarget,
    key: &Result<SourceKey, SourceKeyError>,
    apply: bool,
) -> Result<MirrorOutcome, MirrorError>
where
    F: Fn(&str) -> Result<Backend, BackendError>,
{
    let backend = resolve(&target.backend).map_err(|cause| MirrorError::TargetBackend {
        name: target.backend.clone(),
        cause: Box::new(cause),
    })?;
    transit::sync(&backend, target, key, apply).await
}

async fn sync_target<F>(
    resolve: &F,
    target: &ValueTarget,
    value: &SecretString,
    wanted: &Fingerprint,
    reference: &str,
    apply: bool,
) -> Result<MirrorOutcome, MirrorError>
where
    F: Fn(&str) -> Result<Backend, BackendError>,
{
    let backend = resolve(target.var.backend()).map_err(|cause| MirrorError::TargetBackend {
        name: target.var.backend().to_string(),
        cause: Box::new(cause),
    })?;
    let existing = backend.get(&target.path).await.map_err(MirrorError::TargetRead)?;
    let held = existing
        .as_ref()
        .and_then(|map| map.get(&target.key))
        .map(|held| Fingerprint::of(held.expose_secret()));

    let outcome = match &held {
        None => MirrorOutcome::WouldCreate,
        Some(held) if held == wanted => return Ok(MirrorOutcome::UpToDate),
        Some(_) => MirrorOutcome::WouldUpdate,
    };
    if !apply {
        return Ok(outcome);
    }

    let mut map = existing.unwrap_or_default();
    map.insert(target.key.clone(), value.clone());
    let Ok(source_key) = SecretKey::parse(SOURCE_KEY) else {
        unreachable!("`{SOURCE_KEY}` is a valid key")
    };
    map.insert(source_key, SecretString::from(reference.to_string()));
    backend
        .set(&target.path, &map)
        .await
        .map_err(MirrorError::TargetWrite)?;

    verify_readback(&backend, target, wanted).await?;

    Ok(match outcome {
        MirrorOutcome::WouldCreate => MirrorOutcome::Created,
        _ => MirrorOutcome::Updated,
    })
}

/// Add a version to a Secret Manager secret when its latest one differs.
///
/// Compared byte for byte, since the store keeps bytes as given and a PEM
/// key's final newline is part of it. The secret is never created: one that
/// is missing is an error even in a dry run, because applying could not fix it.
async fn sync_secret<F>(
    resolve: &F,
    target: &SecretTarget,
    value: &SecretString,
    wanted: &Fingerprint,
    apply: bool,
) -> Result<MirrorOutcome, MirrorError>
where
    F: Fn(&str) -> Result<Backend, BackendError>,
{
    let backend = resolve(target.var.backend()).map_err(|cause| MirrorError::TargetBackend {
        name: target.var.backend().to_string(),
        cause: Box::new(cause),
    })?;
    let held = backend
        .get_secret(&target.secret)
        .await
        .map_err(MirrorError::TargetRead)?;
    let outcome = match &held {
        Some(held) if Fingerprint::exact(held.expose_secret()) == *wanted => return Ok(MirrorOutcome::UpToDate),
        Some(_) => MirrorOutcome::WouldUpdate,
        None => {
            // Nothing readable is either a secret with no version yet or no
            // secret at all, and only the first is something to fill. Applying
            // needs no answer: adding a version to a secret that is not there
            // is itself refused as a missing container, and nothing is written.
            // Asking first would need `secretmanager.secrets.get`, which neither
            // `secretAccessor` nor `secretVersionAdder` carries, so only a dry
            // run asks, since it would otherwise report a plan that applying
            // cannot carry out.
            if !apply
                && !backend
                    .secret_exists(&target.secret)
                    .await
                    .map_err(MirrorError::TargetRead)?
            {
                return Err(MirrorError::TargetRead(backend.missing_container(&target.secret)));
            }
            MirrorOutcome::WouldCreate
        }
    };
    if !apply {
        return Ok(outcome);
    }

    let created = backend
        .add_secret_version(&target.secret, value)
        .await
        .map_err(MirrorError::TargetWrite)?
        .ok_or_else(|| {
            MirrorError::TargetRead(SecretsError::Unavailable(
                "gcloud did not say which version it added, so the write could not be read back".to_string(),
            ))
        })?;

    // The version that was just created, never `latest`: reading a version by
    // number right after adding it is strongly consistent, and the alias is
    // not, so it can still answer with the previous value for a while.
    let back = backend
        .get_secret_version(&target.secret, &created)
        .await
        .map_err(MirrorError::TargetRead)?;
    match back {
        Some(back) if Fingerprint::exact(back.expose_secret()) == *wanted => {}
        _ => return Err(MirrorError::ReadbackMismatch),
    }

    Ok(match outcome {
        MirrorOutcome::WouldCreate => MirrorOutcome::Created,
        _ => MirrorOutcome::Updated,
    })
}

async fn verify_readback(backend: &Backend, target: &ValueTarget, wanted: &Fingerprint) -> Result<(), MirrorError> {
    let back = backend
        .get(&target.path)
        .await
        .map_err(MirrorError::TargetRead)?
        .and_then(|map| map.get(&target.key).cloned());
    match back {
        Some(back) if Fingerprint::of(back.expose_secret()) == *wanted => Ok(()),
        _ => Err(MirrorError::ReadbackMismatch),
    }
}

#[cfg(test)]
#[path = "mirror_tests.rs"]
mod tests;
