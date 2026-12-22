//! Comparing a live stream configuration with the one a service wants.
//!
//! Only fields the caller actually declared are compared, and values are
//! normalized the way JetStream reports them, so a stream created by an
//! operator with extra settings does not read as drifted.

use std::fmt;

use async_nats::jetstream::stream;

/// A [`stream::Config`] field [`compare`] can look at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum StreamField {
    Subjects,
    Retention,
    Storage,
    Discard,
    MaxBytes,
    MaxMessages,
    MaxMessagesPerSubject,
    MaxMessageSize,
    MaxConsumers,
    MaxAge,
    NumReplicas,
    NoAck,
    DuplicateWindow,
    Description,
    AllowRollup,
    DenyDelete,
    DenyPurge,
    AllowDirect,
    Mirror,
}

impl StreamField {
    /// Every comparable field.
    pub const ALL: &'static [StreamField] = &[
        Self::Subjects,
        Self::Retention,
        Self::Storage,
        Self::Discard,
        Self::MaxBytes,
        Self::MaxMessages,
        Self::MaxMessagesPerSubject,
        Self::MaxMessageSize,
        Self::MaxConsumers,
        Self::MaxAge,
        Self::NumReplicas,
        Self::NoAck,
        Self::DuplicateWindow,
        Self::Description,
        Self::AllowRollup,
        Self::DenyDelete,
        Self::DenyPurge,
        Self::AllowDirect,
        Self::Mirror,
    ];

    /// The field as the server spells it in the stream configuration.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Subjects => "subjects",
            Self::Retention => "retention",
            Self::Storage => "storage",
            Self::Discard => "discard",
            Self::MaxBytes => "max_bytes",
            Self::MaxMessages => "max_msgs",
            Self::MaxMessagesPerSubject => "max_msgs_per_subject",
            Self::MaxMessageSize => "max_msg_size",
            Self::MaxConsumers => "max_consumers",
            Self::MaxAge => "max_age",
            Self::NumReplicas => "num_replicas",
            Self::NoAck => "no_ack",
            Self::DuplicateWindow => "duplicate_window",
            Self::Description => "description",
            Self::AllowRollup => "allow_rollup_hdrs",
            Self::DenyDelete => "deny_delete",
            Self::DenyPurge => "deny_purge",
            Self::AllowDirect => "allow_direct",
            Self::Mirror => "mirror",
        }
    }

    /// True for fields the server refuses to change on an existing stream, so
    /// the only fix is to recreate it.
    #[must_use]
    pub fn is_immutable(self) -> bool {
        matches!(self, Self::Storage | Self::Retention | Self::Mirror)
    }

    /// The field's value as it is compared: limits read as "unlimited" when
    /// zero or negative, replicas read as 1 when zero, and subjects are
    /// compared as a set.
    #[must_use]
    pub fn value(self, config: &stream::Config) -> String {
        match self {
            Self::Subjects => {
                // A stream without subjects listens on its own name.
                let mut subjects = if config.subjects.is_empty() && !config.name.is_empty() {
                    vec![config.name.clone()]
                } else {
                    config.subjects.clone()
                };
                subjects.sort();
                format!("[{}]", subjects.join(","))
            }
            Self::Retention => format!("{:?}", config.retention),
            Self::Storage => format!("{:?}", config.storage),
            Self::Discard => format!("{:?}", config.discard),
            Self::MaxBytes => limit(config.max_bytes),
            Self::MaxMessages => limit(config.max_messages),
            Self::MaxMessagesPerSubject => limit(config.max_messages_per_subject),
            Self::MaxMessageSize => limit(i64::from(config.max_message_size)),
            Self::MaxConsumers => limit(i64::from(config.max_consumers)),
            Self::MaxAge => duration(config.max_age),
            Self::NumReplicas => config.num_replicas.max(1).to_string(),
            Self::NoAck => config.no_ack.to_string(),
            Self::DuplicateWindow => duration(config.duplicate_window),
            Self::Description => config.description.clone().unwrap_or_default(),
            Self::AllowRollup => config.allow_rollup.to_string(),
            Self::DenyDelete => config.deny_delete.to_string(),
            Self::DenyPurge => config.deny_purge.to_string(),
            Self::AllowDirect => config.allow_direct.to_string(),
            Self::Mirror => config
                .mirror
                .as_ref()
                .map_or_else(|| "none".to_string(), |mirror| mirror.name.clone()),
        }
    }

    /// Copy this field from `desired` into `target`.
    pub(crate) fn apply(self, target: &mut stream::Config, desired: &stream::Config) {
        match self {
            Self::Subjects => target.subjects.clone_from(&desired.subjects),
            Self::Retention => target.retention = desired.retention,
            Self::Storage => target.storage = desired.storage,
            Self::Discard => target.discard = desired.discard,
            Self::MaxBytes => target.max_bytes = desired.max_bytes,
            Self::MaxMessages => target.max_messages = desired.max_messages,
            Self::MaxMessagesPerSubject => target.max_messages_per_subject = desired.max_messages_per_subject,
            Self::MaxMessageSize => target.max_message_size = desired.max_message_size,
            Self::MaxConsumers => target.max_consumers = desired.max_consumers,
            Self::MaxAge => target.max_age = desired.max_age,
            Self::NumReplicas => target.num_replicas = desired.num_replicas,
            Self::NoAck => target.no_ack = desired.no_ack,
            Self::DuplicateWindow => target.duplicate_window = desired.duplicate_window,
            Self::Description => target.description.clone_from(&desired.description),
            Self::AllowRollup => target.allow_rollup = desired.allow_rollup,
            Self::DenyDelete => target.deny_delete = desired.deny_delete,
            Self::DenyPurge => target.deny_purge = desired.deny_purge,
            Self::AllowDirect => target.allow_direct = desired.allow_direct,
            Self::Mirror => target.mirror.clone_from(&desired.mirror),
        }
    }
}

impl fmt::Display for StreamField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

fn limit(value: i64) -> String {
    if value <= 0 {
        "unlimited".to_string()
    } else {
        value.to_string()
    }
}

fn duration(value: std::time::Duration) -> String {
    if value.is_zero() {
        "0".to_string()
    } else {
        format!("{value:?}")
    }
}

/// One field whose live value differs from the desired one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDrift {
    pub field: StreamField,
    /// The desired value, normalized for comparison.
    pub expected: String,
    /// The value the server reports, normalized for comparison.
    pub actual: String,
}

impl fmt::Display for FieldDrift {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: expected {}, found {}", self.field, self.expected, self.actual)
    }
}

/// Renders drift as `a: expected x, found y; b: ...` for error messages.
#[must_use]
pub fn format_drift(drift: &[FieldDrift]) -> String {
    drift.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")
}

/// Which fields count as something the caller declared.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Fields {
    /// Fields whose desired value differs from `stream::Config::default()`
    /// after normalization. A field left at its default is the caller saying
    /// nothing, so whatever the operator set stays. The catch is that a
    /// deliberate default (`Storage::File`, unlimited bytes) is not enforced;
    /// name those with [`Fields::Only`].
    #[default]
    NonDefault,
    /// Exactly these fields, defaults included.
    Only(Vec<StreamField>),
    /// Every field the resource kind owns, defaults included.
    All,
}

/// Compare `live` with `desired` over `candidates`, restricted by `fields`.
#[must_use]
pub fn compare(
    desired: &stream::Config,
    live: &stream::Config,
    candidates: &[StreamField],
    fields: &Fields,
) -> Vec<FieldDrift> {
    let defaults = stream::Config::default();
    candidates
        .iter()
        .copied()
        .filter(|field| match fields {
            Fields::All => true,
            Fields::Only(only) => only.contains(field),
            Fields::NonDefault => field.value(desired) != field.value(&defaults),
        })
        .filter_map(|field| {
            let expected = field.value(desired);
            let actual = field.value(live);
            (expected != actual).then_some(FieldDrift {
                field,
                expected,
                actual,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
