//! Idempotent provisioning of streams, KV buckets and object stores.
//!
//! Each `ensure_*` reads the resource, creates it when JetStream says it is
//! absent, re-reads it when the create lost a race, and then compares what the
//! server holds with what the caller wants. What happens on a difference is the
//! caller's [`DriftPolicy`].

use async_nats::jetstream::{kv, object_store, stream};

use super::drift::{compare, format_drift, FieldDrift, Fields, StreamField};
use super::names::{kv_stream_name, object_store_stream_name};
use super::provision::{CreateOutcome, Existing, KeyValueProvisioner, ObjectStoreProvisioner, StreamProvisioner};

/// What to do when the live configuration differs from the desired one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DriftPolicy {
    /// Return [`EnsureError::Drift`] listing the drifted fields. Nothing is written.
    #[default]
    Fail,
    /// Write the drifted fields (and only those) onto the live configuration.
    /// Fails with [`EnsureError::ImmutableDrift`], writing nothing, when a
    /// drifted field is one the server refuses to change.
    Update,
    /// Log the drift and carry on. The drift is still reported in [`Ensured::drift`].
    Ignore,
}

/// How [`ensure_stream`], [`ensure_kv`] and [`ensure_object_store`] compare and react.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnsureOptions {
    pub drift: DriftPolicy,
    pub fields: Fields,
}

impl EnsureOptions {
    #[must_use]
    pub fn new(drift: DriftPolicy) -> Self {
        Self {
            drift,
            fields: Fields::default(),
        }
    }

    #[must_use]
    pub fn with_fields(mut self, fields: Fields) -> Self {
        self.fields = fields;
        self
    }
}

/// What an `ensure_*` call did to the resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// This call created it.
    Created,
    /// It existed and matched.
    Unchanged,
    /// It existed, drifted, and was updated ([`DriftPolicy::Update`]).
    Updated,
    /// It existed and drifted, and the drift was left alone ([`DriftPolicy::Ignore`]).
    DriftIgnored,
}

/// The resource, plus what `ensure_*` found and did.
#[derive(Debug, Clone)]
pub struct Ensured<H> {
    pub handle: H,
    pub outcome: Outcome,
    /// The fields that differed: updated for [`Outcome::Updated`], left alone
    /// for [`Outcome::DriftIgnored`], empty otherwise.
    pub drift: Vec<FieldDrift>,
}

#[derive(Debug, thiserror::Error)]
pub enum EnsureError<E: std::error::Error + 'static> {
    /// A JetStream request failed.
    #[error("{operation} {resource}: {source}")]
    Backend {
        resource: String,
        operation: &'static str,
        #[source]
        source: E,
    },
    /// The create said the resource exists, but it could not be read back.
    #[error("{resource} already exists but could not be read back")]
    Vanished { resource: String },
    /// [`DriftPolicy::Fail`] and the configuration differs.
    #[error("{resource} drifted from the desired configuration: {}", format_drift(.drift))]
    Drift { resource: String, drift: Vec<FieldDrift> },
    /// [`DriftPolicy::Update`] and a drifted field cannot be changed in place.
    #[error(
        "{resource} drifted in fields the server cannot update ({}); recreate it: {}",
        fields(.immutable),
        format_drift(.drift)
    )]
    ImmutableDrift {
        resource: String,
        /// Every drifted field.
        drift: Vec<FieldDrift>,
        /// The drifted fields that cannot be updated.
        immutable: Vec<StreamField>,
    },
}

fn fields(fields: &[StreamField]) -> String {
    fields.iter().map(|f| f.name()).collect::<Vec<_>>().join(", ")
}

const KV_FIELDS: &[StreamField] = &[
    StreamField::MaxMessagesPerSubject,
    StreamField::MaxMessageSize,
    StreamField::MaxAge,
    StreamField::MaxBytes,
    StreamField::Storage,
    StreamField::NumReplicas,
    StreamField::Description,
];

const OBJECT_STORE_FIELDS: &[StreamField] = &[
    StreamField::MaxAge,
    StreamField::MaxBytes,
    StreamField::Storage,
    StreamField::NumReplicas,
    StreamField::Description,
];

/// Make sure the stream `desired.name` exists with the declared configuration.
///
/// # Errors
///
/// See [`EnsureError`].
pub async fn ensure_stream<P: StreamProvisioner>(
    provisioner: &P,
    desired: stream::Config,
    options: &EnsureOptions,
) -> Result<Ensured<P::Stream>, EnsureError<P::Error>> {
    let resource = format!("stream {}", desired.name);
    let existing = match get_stream(provisioner, &resource, &desired.name).await? {
        Some(existing) => existing,
        None => match provisioner
            .create_stream(desired.clone())
            .await
            .map_err(|source| backend(&resource, "create", source))?
        {
            CreateOutcome::Created(handle) => return Ok(created(handle)),
            CreateOutcome::AlreadyExists => {
                get_stream(provisioner, &resource, &desired.name)
                    .await?
                    .ok_or_else(|| EnsureError::Vanished {
                        resource: resource.clone(),
                    })?
            }
        },
    };
    reconcile(provisioner, &resource, existing, &desired, StreamField::ALL, options).await
}

/// Make sure the KV bucket `desired.bucket` exists with the declared configuration.
///
/// Compared: history, value size, max age, max bytes, storage, replicas, description.
///
/// # Errors
///
/// See [`EnsureError`].
pub async fn ensure_kv<P: KeyValueProvisioner>(
    provisioner: &P,
    desired: kv::Config,
    options: &EnsureOptions,
) -> Result<Ensured<P::KeyValue>, EnsureError<P::Error>> {
    let resource = format!("key-value bucket {}", desired.bucket);
    let existing = match get_kv(provisioner, &resource, &desired.bucket).await? {
        Some(existing) => existing,
        None => match provisioner
            .create_key_value(desired.clone())
            .await
            .map_err(|source| backend(&resource, "create", source))?
        {
            CreateOutcome::Created(handle) => return Ok(created(handle)),
            CreateOutcome::AlreadyExists => {
                get_kv(provisioner, &resource, &desired.bucket)
                    .await?
                    .ok_or_else(|| EnsureError::Vanished {
                        resource: resource.clone(),
                    })?
            }
        },
    };
    let view = kv_desired_stream(&desired);
    // History 0 means "not declared": async-nats creates the bucket with 1, so
    // comparing or writing 0 would report drift on every default bucket and
    // could lift the one-revision limit under `DriftPolicy::Update`.
    let fields = if desired.history == 0 {
        &KV_FIELDS[1..]
    } else {
        KV_FIELDS
    };
    reconcile(provisioner, &resource, existing, &view, fields, options).await
}

/// Make sure the object store `desired.bucket` exists with the declared configuration.
///
/// Compared: max age, max bytes, storage, replicas, description.
///
/// # Errors
///
/// See [`EnsureError`].
pub async fn ensure_object_store<P: ObjectStoreProvisioner>(
    provisioner: &P,
    desired: object_store::Config,
    options: &EnsureOptions,
) -> Result<Ensured<P::ObjectStore>, EnsureError<P::Error>> {
    let resource = format!("object store {}", desired.bucket);
    let existing = match get_object_store(provisioner, &resource, &desired.bucket).await? {
        Some(existing) => existing,
        None => match provisioner
            .create_object_store(desired.clone())
            .await
            .map_err(|source| backend(&resource, "create", source))?
        {
            CreateOutcome::Created(handle) => return Ok(created(handle)),
            CreateOutcome::AlreadyExists => get_object_store(provisioner, &resource, &desired.bucket)
                .await?
                .ok_or_else(|| EnsureError::Vanished {
                    resource: resource.clone(),
                })?,
        },
    };
    let view = object_store_desired_stream(&desired);
    reconcile(provisioner, &resource, existing, &view, OBJECT_STORE_FIELDS, options).await
}

/// The stream-level view of a KV config: only the fields [`ensure_kv`] compares.
pub(crate) fn kv_desired_stream(config: &kv::Config) -> stream::Config {
    stream::Config {
        name: kv_stream_name(&config.bucket),
        max_messages_per_subject: config.history.max(0),
        max_message_size: config.max_value_size,
        max_age: config.max_age,
        max_bytes: config.max_bytes,
        storage: config.storage,
        num_replicas: config.num_replicas,
        description: Some(config.description.clone()).filter(|description| !description.is_empty()),
        ..Default::default()
    }
}

/// The stream-level view of an object store config: only the fields [`ensure_object_store`] compares.
pub(crate) fn object_store_desired_stream(config: &object_store::Config) -> stream::Config {
    stream::Config {
        name: object_store_stream_name(&config.bucket),
        max_age: config.max_age,
        max_bytes: config.max_bytes,
        storage: config.storage,
        num_replicas: config.num_replicas,
        description: config.description.clone().filter(|description| !description.is_empty()),
        ..Default::default()
    }
}

fn created<H>(handle: H) -> Ensured<H> {
    Ensured {
        handle,
        outcome: Outcome::Created,
        drift: Vec::new(),
    }
}

fn backend<E: std::error::Error + 'static>(resource: &str, operation: &'static str, source: E) -> EnsureError<E> {
    EnsureError::Backend {
        resource: resource.to_string(),
        operation,
        source,
    }
}

async fn get_stream<P: StreamProvisioner>(
    provisioner: &P,
    resource: &str,
    name: &str,
) -> Result<Option<Existing<P::Stream>>, EnsureError<P::Error>> {
    provisioner
        .get_stream(name)
        .await
        .map_err(|source| backend(resource, "get", source))
}

async fn get_kv<P: KeyValueProvisioner>(
    provisioner: &P,
    resource: &str,
    bucket: &str,
) -> Result<Option<Existing<P::KeyValue>>, EnsureError<P::Error>> {
    provisioner
        .get_key_value(bucket)
        .await
        .map_err(|source| backend(resource, "get", source))
}

async fn get_object_store<P: ObjectStoreProvisioner>(
    provisioner: &P,
    resource: &str,
    bucket: &str,
) -> Result<Option<Existing<P::ObjectStore>>, EnsureError<P::Error>> {
    provisioner
        .get_object_store(bucket)
        .await
        .map_err(|source| backend(resource, "get", source))
}

async fn reconcile<P: StreamProvisioner, H>(
    provisioner: &P,
    resource: &str,
    existing: Existing<H>,
    desired: &stream::Config,
    candidates: &[StreamField],
    options: &EnsureOptions,
) -> Result<Ensured<H>, EnsureError<P::Error>> {
    let Existing { handle, config: live } = existing;
    let drift = compare(desired, &live, candidates, &options.fields);
    if drift.is_empty() {
        return Ok(Ensured {
            handle,
            outcome: Outcome::Unchanged,
            drift,
        });
    }
    match options.drift {
        DriftPolicy::Fail => Err(EnsureError::Drift {
            resource: resource.to_string(),
            drift,
        }),
        DriftPolicy::Ignore => {
            tracing::warn!(resource, drift = %format_drift(&drift), "configuration drift left in place");
            Ok(Ensured {
                handle,
                outcome: Outcome::DriftIgnored,
                drift,
            })
        }
        DriftPolicy::Update => {
            let immutable: Vec<StreamField> = drift
                .iter()
                .map(|d| d.field)
                .filter(|field| field.is_immutable())
                .collect();
            if !immutable.is_empty() {
                return Err(EnsureError::ImmutableDrift {
                    resource: resource.to_string(),
                    drift,
                    immutable,
                });
            }
            // Start from what the server holds so operator-owned fields survive.
            let mut updated = live;
            for d in &drift {
                d.field.apply(&mut updated, desired);
            }
            provisioner
                .update_stream(updated)
                .await
                .map_err(|source| backend(resource, "update", source))?;
            tracing::info!(resource, drift = %format_drift(&drift), "configuration drift updated");
            Ok(Ensured {
                handle,
                outcome: Outcome::Updated,
                drift,
            })
        }
    }
}

#[cfg(test)]
mod tests;
