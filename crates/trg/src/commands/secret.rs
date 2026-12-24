//! `trg secret get`, `trg secret put` and `trg secret mirror`.
//!
//! A secret has an identity of its own rather than one borrowed from whichever
//! MCP server happens to read it, so the arguments here are the inline table
//! from `[mcp.servers.<name>.vars]` spelled out on a command line: the same
//! backend name, addressed in the same vocabulary. A value that reads here
//! reads there, and a var that is refused here is refused at load too, because
//! both go through [`SecretVar::resolve_at`].

mod constants;
use constants::OTHER_ERROR;
use std::io::{IsTerminal, Read, Write};

use clap::{Args, Subcommand};
use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;
use tracing::field::Empty;
use tracing::Instrument;

use crate::config::{RawAddress, RawSecretVar, SecretRead, SecretVar, VarSite};
use crate::exit_code::ExitCode;
use crate::output::{print_json, OutputFormat};
use crate::secrets::mirror as secrets_mirror;
use crate::secrets::onepassword::{OnePasswordReference, OpRead};
use crate::secrets::telemetry::record_error;
use crate::secrets::{
    vars, Backend, BackendKind, GcpSecretId, Registry, SecretAddress, SecretKey, SecretMap, SecretName, SecretPath,
};
use crate::secrets::{Mirror, MirrorError, MirrorOutcome, TargetOutcomes};
use crate::telemetry::semconv::trg::SECRETS_MIRROR_NAME;
use crate::telemetry::semconv::trg::{SECRETS_BACKEND_KIND, SECRETS_BACKEND_NAME};

#[derive(Subcommand)]
pub enum SecretCommands {
    /// Read one value out of a secrets backend
    Get(GetArgs),
    /// Write one value into a secrets backend, reading it from stdin
    Put(PutArgs),
    /// Copy values from their source into the targets `[secrets.mirrors.<name>]` declares
    Mirror(MirrorArgs),
}

#[path = "secret_types/__type_1_commonargs.rs"]
mod __type_1_commonargs;
pub use self::__type_1_commonargs::CommonArgs;

#[path = "secret_types/__type_2_addressargs.rs"]
mod __type_2_addressargs;
pub use self::__type_2_addressargs::AddressArgs;

/// The one place the address flags become the vocabulary a table would use,
/// shared by every command that takes them. The combinations clap refuses
/// never reach it, so each arm is a vocabulary rather than a repair.
fn address_from_flags(
    path: Option<&str>,
    key: Option<&str>,
    reference: Option<&str>,
    secret: Option<&str>,
) -> Option<RawAddress> {
    let own = |value: &str| value.to_string();
    match (path, key, reference, secret) {
        (Some(path), Some(key), None, None) => Some(RawAddress::PathKey {
            path: own(path),
            key: own(key),
        }),
        (None, None, Some(reference), None) => Some(RawAddress::Reference(own(reference))),
        (None, None, None, Some(secret)) => Some(RawAddress::Secret(own(secret))),
        _ => None,
    }
}

#[path = "secret_types/__type_3_getargs.rs"]
mod __type_3_getargs;
pub use self::__type_3_getargs::GetArgs;

/// One `--fallback`, read the way a config would read the same table, so the
/// flag cannot accept an address the config would refuse.
fn parse_fallback(text: &str) -> Result<RawSecretVar, String> {
    #[derive(serde::Deserialize)]
    struct Fallback {
        fallback: RawSecretVar,
    }
    toml::from_str::<Fallback>(&format!("fallback = {text}"))
        .map(|parsed| parsed.fallback)
        .map_err(|e| e.message().to_string())
}

#[path = "secret_types/__type_4_putargs.rs"]
mod __type_4_putargs;
pub use self::__type_4_putargs::PutArgs;

#[path = "secret_types/__type_5_mirrorargs.rs"]
mod __type_5_mirrorargs;
pub use self::__type_5_mirrorargs::MirrorArgs;

#[path = "secret_types/__type_6_mirroraction.rs"]
mod __type_6_mirroraction;
pub use self::__type_6_mirroraction::MirrorAction;

#[path = "secret_types/__type_7_mirrorselection.rs"]
mod __type_7_mirrorselection;
pub use self::__type_7_mirrorselection::MirrorSelection;

impl SecretCommands {
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            debug_remnants,
            reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
        )
    )]
    pub async fn handle(self, registry: &Registry) -> ExitCode {
        let span = self.span();
        let result = match self {
            SecretCommands::Get(args) => get(registry, &args).instrument(span.clone()).await,
            SecretCommands::Put(args) => put(registry, &args).instrument(span.clone()).await,
            SecretCommands::Mirror(args) => mirror_all(registry, &args).instrument(span.clone()).await,
        };

        match result {
            Ok(code) => code,
            Err(message) => {
                record_error(&span, OTHER_ERROR);
                eprintln!("{message}");
                ExitCode::Failed
            }
        }
    }

    /// Names the backend addressed and its kind, and nothing of the address
    /// within it or the value read or written there.
    fn span(&self) -> tracing::Span {
        match self {
            SecretCommands::Get(args) => tracing::info_span!(
                "secret get",
                { SECRETS_BACKEND_NAME } = args.backend.as_deref(),
                { SECRETS_BACKEND_KIND } = Empty,
                "error.type" = Empty,
                "otel.status_code" = Empty,
            ),
            SecretCommands::Put(args) => tracing::info_span!(
                "secret put",
                { SECRETS_BACKEND_NAME } = args.common.backend.as_str(),
                { SECRETS_BACKEND_KIND } = Empty,
                "error.type" = Empty,
                "otel.status_code" = Empty,
            ),
            SecretCommands::Mirror(_) => {
                tracing::info_span!("secret mirror", "error.type" = Empty, "otel.status_code" = Empty)
            }
        }
    }
}

/// Puts the resolved backend's kind on the command span, once it is known.
fn record_kind(backend: &Backend) {
    tracing::Span::current().record(SECRETS_BACKEND_KIND, backend.kind());
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "This terminal CLI boundary returns a rendered error message; upstream typed errors are displayed here rather than propagated to another error consumer"
    )
)]
async fn get(registry: &Registry, args: &GetArgs) -> Result<ExitCode, String> {
    if let Some(name) = &args.name {
        return get_named(registry, args, name).await;
    }
    let raw = args
        .raw()
        .ok_or("give `--name`, or `--backend` with `--path` and `--key`, `--ref` or `--secret`")?;
    if !args.fallbacks.is_empty() {
        return get_with_fallbacks(registry, args, &raw).await;
    }
    let backend = registry.resolve(&raw.backend).map_err(|e| e.to_string())?;
    record_kind(&backend);
    let var =
        SecretVar::resolve_at(kind_of(registry, &raw.backend)?, &raw, VarSite::Flags).map_err(|e| e.to_string())?;

    let value = read(&backend, &var).await?;

    if args.output_format.is_json() {
        return Ok(print_json(&document(&raw, &value), ExitCode::Success));
    }

    write_value(&value)?;
    Ok(ExitCode::Success)
}

/// A read that opted in to more than one address goes through the same fetch
/// a config var does, so what counts as unable to answer, what is reported and
/// what is recorded cannot differ between the two.
///
/// The first backend is not built up front: one that cannot be built on this
/// machine is exactly the case a fallback is for.
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "This terminal CLI boundary returns a rendered error message; upstream typed errors are displayed here rather than propagated to another error consumer"
    )
)]
async fn get_with_fallbacks(registry: &Registry, args: &GetArgs, raw: &RawSecretVar) -> Result<ExitCode, String> {
    let primary =
        SecretVar::resolve_at(kind_of(registry, &raw.backend)?, raw, VarSite::Flags).map_err(|e| e.to_string())?;
    let mut addresses = vec![primary];
    for (i, fallback) in args.fallbacks.iter().enumerate() {
        addresses.push(
            SecretVar::resolve_at(
                kind_of(registry, &fallback.backend)?,
                fallback,
                VarSite::fallback_flag(i + 1),
            )
            .map_err(|e| e.to_string())?,
        );
    }
    let read = SecretRead::from_addresses(addresses).ok_or("no address to read")?;

    let fetched = vars::fetch(registry, std::slice::from_ref(&read))
        .await
        .map_err(|e| e.to_string())?;
    let value = fetched.get(&read).ok_or("the read answered nothing")?;

    if args.output_format.is_json() {
        let mut out = document(raw, value);
        if let (Some(answered_by), Some(map)) = (fetched.answered_by(&read), out.as_object_mut()) {
            map.insert("answered_by".to_string(), Value::String(answered_by.to_string()));
        }
        return Ok(print_json(&out, ExitCode::Success));
    }

    write_value(value)?;
    Ok(ExitCode::Success)
}

/// A secret read by the name it is declared under goes through the same fetch
/// as a config var, so what falls through, what is reported and what is
/// recorded is the same as for `--fallback`.
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "This terminal CLI boundary returns a rendered error message; upstream typed errors are displayed here rather than propagated to another error consumer"
    )
)]
async fn get_named(registry: &Registry, args: &GetArgs, name: &SecretName) -> Result<ExitCode, String> {
    let read = registry.named_read(name).map_err(|e| e.to_string())?;
    let fetched = vars::fetch(registry, std::slice::from_ref(&read))
        .await
        .map_err(|e| e.to_string())?;
    let value = fetched.get(&read).ok_or("the read answered nothing")?;

    if args.output_format.is_json() {
        let mut map = serde_json::Map::new();
        map.insert("name".to_string(), serde_json::Value::String(name.as_str().to_string()));
        map.insert(
            "value".to_string(),
            serde_json::Value::String(value.expose_secret().to_string()),
        );
        if let Some(answered_by) = fetched.answered_by(&read) {
            map.insert(
                "answered_by".to_string(),
                serde_json::Value::String(answered_by.to_string()),
            );
        }
        let out = serde_json::Value::Object(map);
        return Ok(print_json(&out, ExitCode::Success));
    }

    write_value(value)?;
    Ok(ExitCode::Success)
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "This terminal CLI boundary returns a rendered error message; upstream typed errors are displayed here rather than propagated to another error consumer"
    )
)]
async fn put(registry: &Registry, args: &PutArgs) -> Result<ExitCode, String> {
    let backend = registry.resolve(&args.common.backend).map_err(|e| e.to_string())?;
    record_kind(&backend);

    // Checked before stdin is read, so a read-only backend is rejected without
    // first consuming a piped secret or prompting an interactive user for one
    // that was never going to be written.
    let kind = kind_of(registry, &args.common.backend)?;
    if !kind.is_writable() {
        return Err(read_only(&args.common.backend, kind));
    }

    // The address is checked as a declaration would be, for the same reasons
    // and with the same messages, and before stdin is read for the same one.
    let var = SecretVar::resolve_at(kind, &args.raw()?, VarSite::Flags).map_err(|e| e.to_string())?;
    let name = var.backend();

    let value = read_value()?;
    let (existed, written) = match var.address() {
        SecretAddress::GcpSecretManager(r) => (
            add_version(&backend, r.secret(), value, name).await?,
            PutAddress::Secret {
                secret: r.secret().as_str(),
            },
        ),
        SecretAddress::Keychain(r) => (
            Some(write_key(&backend, r.path(), r.key().clone(), value, name).await?),
            PutAddress::PathKey {
                path: r.path().as_str(),
                key: r.key().as_str(),
            },
        ),
        SecretAddress::Openbao(r) => (
            Some(write_key(&backend, r.path(), r.key().clone(), value, name).await?),
            PutAddress::PathKey {
                path: r.path().as_str(),
                key: r.key().as_str(),
            },
        ),
        SecretAddress::OnePassword(_) => return Err(read_only(name, kind)),
    };

    // The confirmation is on stderr under `text` so a `put` in a pipeline
    // leaves stdout empty. Under `json` it is the result, and moves to stdout
    // with everything else a caller parses.
    if args.common.output_format.is_json() {
        let document = PutDocument {
            backend: name,
            address: written,
            replaced: existed,
            declaration: var.declaration(),
        };
        return Ok(print_json(&document, ExitCode::Success));
    }

    let verb = if existed == Some(true) { "replaced" } else { "wrote" };
    match written {
        PutAddress::PathKey { path, key } => eprintln!("{verb} `{key}` at `{path}` in `{name}`"),
        PutAddress::Secret { secret } => eprintln!("added a version of `{secret}` in `{name}`"),
    }
    eprintln!("declare it with: {}", var.declaration());
    Ok(ExitCode::Success)
}

/// What a `put` wrote, in the vocabulary it was addressed in and with no null
/// placeholder for the one it was not.
#[derive(Clone, Copy, serde::Serialize)]
#[serde(untagged)]
enum PutAddress<'a> {
    PathKey { path: &'a str, key: &'a str },
    Secret { secret: &'a str },
}

#[derive(serde::Serialize)]
struct PutDocument<'a> {
    backend: &'a str,
    #[serde(flatten)]
    address: PutAddress<'a>,
    /// Absent when the write could not tell. A Secret Manager `put` has only
    /// the right to add a version, which is not the right to read one.
    #[serde(skip_serializing_if = "Option::is_none")]
    replaced: Option<bool>,
    declaration: String,
}

fn read_only(backend: &str, kind: BackendKind) -> String {
    format!(
        "backend `{backend}` is of kind `{kind}`, which `trg` only reads from; \
         its entries are managed in the product itself, so write the value there \
         and read it back with `trg secret get`"
    )
}

/// The declared mirrors, in name order, or only the named ones.
///
/// A mirror that fails does not stop the ones after it, and a target that
/// fails does not stop the others of its mirror: they are independent, so one
/// unreachable backend should not hide that the rest are already in sync or
/// still drifted. The exit code still reports the failure.
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "This terminal CLI boundary returns a rendered error message; upstream typed errors are displayed here rather than propagated to another error consumer"
    )
)]
async fn mirror_all(registry: &Registry, mirror_args: &MirrorArgs) -> Result<ExitCode, String> {
    let apply = mirror_args.apply();
    let args = mirror_args.selection();
    let declared = registry.mirrors().map_err(|e| e.to_string())?;
    if declared.is_empty() {
        return Err("no `[secrets.mirrors.<name>]` tables are declared".to_string());
    }
    let mirrors = select_mirrors(declared, &args.names)?;

    let resolve = |name: &str| registry.resolve(name);
    let mut runs = Vec::with_capacity(mirrors.len());
    for entry in &mirrors {
        let span = tracing::info_span!(
            "mirror secret",
            { SECRETS_MIRROR_NAME } = entry.name().as_str(),
            "error.type" = Empty,
            "otel.status_code" = Empty,
        );
        let run = secrets_mirror::mirror(&resolve, entry, apply)
            .instrument(span.clone())
            .await;
        match &run {
            Err(e) => record_error(&span, e.error_type()),
            Ok(targets) if targets.iter().any(Result::is_err) => record_error(&span, "mirror_failed"),
            Ok(_) => {}
        }
        runs.push(run);
    }

    let results: Vec<Vec<TargetResult>> = mirrors
        .iter()
        .zip(&runs)
        .map(|(entry, run)| target_results(entry, run))
        .collect();
    let failed = results.iter().flatten().filter(|r| r.is_err()).count();
    if failed > 0 {
        record_error(&tracing::Span::current(), "mirror_failed");
    }
    let code = if failed > 0 {
        ExitCode::Failed
    } else {
        ExitCode::Success
    };

    if args.output_format.is_json() {
        let entries: Vec<Value> = mirrors
            .iter()
            .zip(&results)
            .map(|(entry, results)| {
                let targets: Vec<Value> = entry
                    .targets()
                    .iter()
                    .zip(results)
                    .map(|(target, result)| {
                        let mut out = serde_json::Map::new();
                        out.insert("target".to_string(), Value::String(target.address()));
                        match result {
                            Ok(outcome) => out.insert("status".to_string(), Value::String(outcome.label().to_string())),
                            Err(e) => {
                                out.insert("error".to_string(), Value::String(e.to_string()));
                                out.insert("status".to_string(), Value::String("failed".to_string()))
                            }
                        };
                        Value::Object(out)
                    })
                    .collect();
                #[derive(serde::Serialize)]
                struct MirrorEntry<'a> {
                    name: &'a str,
                    source: String,
                    targets: Vec<Value>,
                }
                serde_json::to_value(MirrorEntry {
                    name: entry.name().as_str(),
                    source: entry.source().to_string(),
                    targets,
                })
                .expect("mirror entry contains only serializable fields")
            })
            .collect();
        #[derive(serde::Serialize)]
        struct MirrorDocument {
            applied: bool,
            entries: Vec<Value>,
        }
        return Ok(print_json(
            &MirrorDocument {
                applied: apply,
                entries,
            },
            code,
        ));
    }

    for (entry, results) in mirrors.iter().zip(&results) {
        for (target, result) in entry.targets().iter().zip(results) {
            let label = result.as_ref().map_or("failed", |outcome| outcome.label());
            println!("{label:<13} {} -> {}", entry.name(), target.describe());
            if let Err(e) = result {
                eprintln!("  {e}");
            }
        }
    }
    println!("{}", mirror_summary(&results, apply));

    Ok(code)
}

type TargetResult<'a> = Result<MirrorOutcome, &'a MirrorError>;

/// One result per target, so a source that could not be read reads as every
/// one of its targets failing.
fn target_results<'a>(entry: &Mirror, run: &'a Result<TargetOutcomes, MirrorError>) -> Vec<TargetResult<'a>> {
    match run {
        Ok(targets) => targets.iter().map(|r| r.as_ref().map(|o| *o)).collect(),
        Err(e) => entry.targets().iter().map(|_| Err(e)).collect(),
    }
}

fn select_mirrors(declared: Vec<Mirror>, names: &[String]) -> Result<Vec<Mirror>, String> {
    if names.is_empty() {
        return Ok(declared);
    }
    let known = || {
        declared
            .iter()
            .map(|m| format!("`{}`", m.name()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    for name in names {
        if !declared.iter().any(|m| m.name().as_str() == name) {
            return Err(format!("`{name}` is not a declared mirror; declared: {}", known()));
        }
    }
    Ok(declared
        .into_iter()
        .filter(|m| names.iter().any(|n| n == m.name().as_str()))
        .collect())
}

fn mirror_summary(results: &[Vec<TargetResult<'_>>], apply: bool) -> String {
    let all: Vec<&TargetResult<'_>> = results.iter().flatten().collect();
    let count = |wanted: MirrorOutcome| all.iter().filter(|r| matches!(r, Ok(o) if *o == wanted)).count();
    let failed = all.iter().filter(|r| r.is_err()).count();
    let mut parts = vec![format!("{} up to date", count(MirrorOutcome::UpToDate))];
    if apply {
        parts.push(format!("{} created", count(MirrorOutcome::Created)));
        parts.push(format!("{} updated", count(MirrorOutcome::Updated)));
    } else {
        parts.push(format!("{} would create", count(MirrorOutcome::WouldCreate)));
        parts.push(format!("{} would update", count(MirrorOutcome::WouldUpdate)));
    }
    parts.push(format!("{failed} failed"));
    let noun = if all.len() == 1 { "target" } else { "targets" };
    let mut line = format!("{} {noun}: {}", all.len(), parts.join(", "));
    if !apply && all.iter().any(|r| matches!(r, Ok(o) if o.is_drift())) {
        line.push_str("; run `trg secret mirror apply` to write");
    }
    line
}

/// The declared kind of a backend that has already resolved.
fn kind_of(registry: &Registry, name: &str) -> Result<BackendKind, String> {
    registry.kind_of(name).ok_or_else(|| {
        format!(
            "`{name}` is not a declared secrets backend; declared: {}",
            registry.names()
        )
    })
}

/// The result document, carrying the address in the form it was given and no
/// null placeholder for the form it was not.
fn document(raw: &RawSecretVar, value: &SecretString) -> Value {
    let mut out = serde_json::Map::new();
    out.insert("backend".to_string(), Value::String(raw.backend.clone()));
    for (field, given) in raw.address.fields() {
        out.insert(field.to_string(), Value::String(given.to_string()));
    }
    out.insert("value".to_string(), Value::String(value.expose_secret().to_string()));
    Value::Object(out)
}

async fn read(backend: &Backend, var: &SecretVar) -> Result<SecretString, String> {
    match var.address() {
        SecretAddress::Keychain(r) => read_key(backend, r.path(), r.key(), var.backend()).await,
        SecretAddress::Openbao(r) => read_key(backend, r.path(), r.key(), var.backend()).await,
        SecretAddress::OnePassword(r) => read_field(backend, r, var.backend()).await,
        SecretAddress::GcpSecretManager(r) => backend
            .get_secret(r.secret())
            .await
            .map_err(|e| format!("could not read `{}` from `{}`: {e}", r.secret(), var.backend()))?
            .ok_or_else(|| format!("no version of `{}` in `{}`", r.secret(), var.backend())),
    }
}

async fn read_key(backend: &Backend, path: &SecretPath, key: &SecretKey, name: &str) -> Result<SecretString, String> {
    let map = backend
        .get(path)
        .await
        .map_err(|e| format!("could not read `{path}` from `{name}`: {e}"))?
        .ok_or_else(|| format!("no entry at `{path}` in `{name}`"))?;

    // Key names are not secret; the values behind them are, and none of them
    // is named here.
    map.get(key).cloned().ok_or_else(|| {
        format!(
            "no key `{key}` at `{path}` (that entry holds: {})",
            map.sorted_keys()
                .iter()
                .map(|k| k.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        )
    })
}

/// A plain 1Password read answers with the whole item, so the field is selected out
/// of that here rather than asked for by itself. Several references into one
/// item therefore still cost one `op item get`, the same way several keys at
/// one path cost one round trip.
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "This terminal CLI boundary returns a rendered error message; upstream typed errors are displayed here rather than propagated to another error consumer"
    )
)]
async fn read_field(backend: &Backend, reference: &OnePasswordReference, name: &str) -> Result<SecretString, String> {
    let item = reference.item();
    if reference.query().is_some() {
        return match backend
            .read(reference)
            .await
            .map_err(|e| format!("could not read `{reference}` from `{name}`: {e}"))?
        {
            OpRead::Value(value) => Ok(value),
            OpRead::MissingItem => Err(format!("no item `{item}` in `{name}`")),
            OpRead::MissingField => Err(format!("no field at `{reference}` on item `{item}` in `{name}`")),
        };
    }
    let fields = backend
        .get_item(item)
        .await
        .map_err(|e| format!("could not read `{item}` from `{name}`: {e}"))?
        .ok_or_else(|| format!("no item `{item}` in `{name}`"))?;

    fields
        .get(reference)
        .map_err(|e| e.to_string())?
        .cloned()
        .ok_or_else(|| {
            format!(
                "no field at `{reference}` (that item holds: {})",
                fields.addresses().join(", ")
            )
        })
}

/// Read, modify, write, answering whether the key was already there.
///
/// An entry holds several keys and the others belong to whoever put them
/// there, so the whole map is carried back. Not atomic against a concurrent
/// writer, which is a race a single person at one terminal does not run into
/// and a guard against it would have to be built on KV v2's own
/// compare-and-set.
async fn write_key(
    backend: &Backend,
    path: &SecretPath,
    key: SecretKey,
    value: SecretString,
    name: &str,
) -> Result<bool, String> {
    let mut map = backend
        .get(path)
        .await
        .map_err(|e| format!("could not read `{path}` from `{name}`: {e}"))?
        .unwrap_or_else(SecretMap::new);

    let existed = map.contains_key(&key);
    map.insert(key, value);

    backend
        .set(path, &map)
        .await
        .map_err(|e| format!("could not write `{path}` to `{name}`: {e}"))?;

    Ok(existed)
}

/// Add a version to a Secret Manager secret.
///
/// Whether the secret already held one is not asked: reading it needs
/// `secretmanager.versions.access`, which `roles/secretmanager.secretVersionAdder`
/// does not carry, and a write that fails for want of a read it does not need
/// is worse than a confirmation that says less. So the answer is unknown, never
/// a guess.
async fn add_version(
    backend: &Backend,
    secret: &GcpSecretId,
    value: SecretString,
    name: &str,
) -> Result<Option<bool>, String> {
    backend
        .add_secret_version(secret, &value)
        .await
        .map_err(|e| format!("could not write `{secret}` to `{name}`: {e}"))?;
    Ok(None)
}

/// Take the value from stdin, never from an argument.
///
/// A `--value` flag would put the secret in `argv`, where anything else on the
/// machine can read it out of `ps`, and in the shell history besides.
fn read_value() -> Result<SecretString, String> {
    if std::io::stdin().is_terminal() {
        return Err("the value is read from stdin, so pipe it in: \
                    `op read \"op://...\" | trg secret put ...`"
            .to_string());
    }

    let mut buf = String::new();
    tracing::info_span!("read stdin").in_scope(|| {
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("could not read the value from stdin: {e}"))
    })?;

    let value = strip_one_line_ending(&buf);

    if value.is_empty() {
        return Err("refusing to write an empty value; \
                    a command that failed upstream is the usual reason for one"
            .to_string());
    }

    Ok(SecretString::from(value.to_string()))
}

/// One trailing line ending is the shell's, not the secret's, and a CRLF is one
/// line ending rather than a newline with a stray carriage return in front of
/// it. Anything beyond that was deliberate and is left alone.
fn strip_one_line_ending(buf: &str) -> &str {
    buf.strip_suffix("\r\n")
        .or_else(|| buf.strip_suffix('\n'))
        .unwrap_or(buf)
}

/// Print the value raw, so it can be piped, with a newline only where a person
/// is looking at it.
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "This terminal CLI boundary returns a rendered error message; upstream typed errors are displayed here rather than propagated to another error consumer"
    )
)]
fn write_value(value: &SecretString) -> Result<(), String> {
    let mut out = std::io::stdout();
    let terminating = if out.is_terminal() { "\n" } else { "" };
    write!(out, "{}{terminating}", value.expose_secret()).map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "secret_tests.rs"]
mod tests;
