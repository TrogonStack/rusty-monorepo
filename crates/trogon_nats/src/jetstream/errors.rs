//! Classifying JetStream failures.
//!
//! async-nats folds many server answers into a handful of error kinds. A KV
//! `get_key_value` that fails always reports `GetBucket`, whether the bucket is
//! absent or the request timed out, and the reason only lives in the wrapped
//! source. Provisioning code that reads a timeout as "absent" then creates over
//! storage that already exists, so every check here answers true only when
//! JetStream itself said so.
//!
//! The checks are extension traits so call sites read as a question about the
//! error they already hold:
//!
//! ```
//! use trogon_nats::jetstream::errors::{AlreadyExists, NotFound, WrongLastRevision};
//!
//! fn is_race<E: AlreadyExists>(error: &E) -> bool {
//!     error.is_already_exists()
//! }
//! # fn _unused<E: NotFound + WrongLastRevision>(_: &E) {}
//! ```

use std::error::Error as StdError;

use async_nats::jetstream::{
    context::{
        ConsumerInfoError, ConsumerInfoErrorKind, CreateKeyValueError, CreateKeyValueErrorKind, CreateStreamError,
        CreateStreamErrorKind, GetStreamError, GetStreamErrorKind, KeyValueError, KeyValueErrorKind, ObjectStoreError,
        ObjectStoreErrorKind, PublishError, PublishErrorKind,
    },
    kv::{CreateError, CreateErrorKind, UpdateError, UpdateErrorKind},
    stream::{ConsumerError, ConsumerErrorKind, ConsumerUpdateError, ConsumerUpdateErrorKind},
    Error as JetStreamError, ErrorCode,
};

mod sealed {
    pub trait Sealed {}
}

/// The server answered that the stream, bucket, or consumer is not there.
///
/// Timeouts, missing responders, and denied requests are not "not found".
pub trait NotFound: sealed::Sealed {
    fn is_not_found(&self) -> bool;
}

/// The server answered that the resource being created is already there.
///
/// This is the loser's side of a create race: read the winner and carry on.
pub trait AlreadyExists: sealed::Sealed {
    fn is_already_exists(&self) -> bool;
}

/// A KV `update`, `delete`, or `purge` lost to a concurrent writer.
pub trait WrongLastRevision: sealed::Sealed {
    fn is_wrong_last_revision(&self) -> bool;
}

/// A publish with an expected last sequence lost to a concurrent writer.
pub trait WrongLastSequence: sealed::Sealed {
    fn is_wrong_last_sequence(&self) -> bool;
}

fn has_code(error: &JetStreamError, codes: &[ErrorCode]) -> bool {
    codes.contains(&error.error_code())
}

/// The JetStream API error somewhere in `error`'s source chain, if any.
fn jetstream_error_in_chain<'a>(error: &'a (dyn StdError + 'static)) -> Option<&'a JetStreamError> {
    let mut current: Option<&(dyn StdError + 'static)> = Some(error);
    while let Some(err) = current {
        if let Some(found) = err.downcast_ref::<JetStreamError>() {
            return Some(found);
        }
        current = err.source();
    }
    None
}

const STREAM_NOT_FOUND: &[ErrorCode] = &[ErrorCode::STREAM_NOT_FOUND];
const STREAM_EXISTS: &[ErrorCode] = &[ErrorCode::STREAM_NAME_EXIST];
const CONSUMER_NOT_FOUND: &[ErrorCode] = &[ErrorCode::CONSUMER_NOT_FOUND];
const CONSUMER_EXISTS: &[ErrorCode] = &[ErrorCode::CONSUMER_NAME_EXIST, ErrorCode::CONSUMER_ALREADY_EXISTS];
const WRONG_LAST_SEQUENCE: &[ErrorCode] = &[
    ErrorCode::STREAM_WRONG_LAST_SEQUENCE,
    ErrorCode::STREAM_WRONG_LAST_SEQUENCE_CONSTANT,
];

impl sealed::Sealed for GetStreamError {}
impl NotFound for GetStreamError {
    fn is_not_found(&self) -> bool {
        matches!(self.kind(), GetStreamErrorKind::JetStream(ref source) if has_code(source, STREAM_NOT_FOUND))
    }
}

impl sealed::Sealed for CreateStreamError {}
impl NotFound for CreateStreamError {
    /// Covers `update_stream`, whose error is this type.
    fn is_not_found(&self) -> bool {
        match self.kind() {
            CreateStreamErrorKind::NotFound => true,
            CreateStreamErrorKind::JetStream(ref source) => has_code(source, STREAM_NOT_FOUND),
            _ => false,
        }
    }
}
impl AlreadyExists for CreateStreamError {
    fn is_already_exists(&self) -> bool {
        matches!(self.kind(), CreateStreamErrorKind::JetStream(ref source) if has_code(source, STREAM_EXISTS))
    }
}

impl sealed::Sealed for KeyValueError {}
impl NotFound for KeyValueError {
    /// Every failed `get_key_value` carries `GetBucket`; the reason is the
    /// wrapped [`GetStreamError`].
    fn is_not_found(&self) -> bool {
        self.kind() == KeyValueErrorKind::GetBucket
            && self
                .source()
                .and_then(|source| source.downcast_ref::<GetStreamError>())
                .is_some_and(NotFound::is_not_found)
    }
}

impl sealed::Sealed for ObjectStoreError {}
impl NotFound for ObjectStoreError {
    fn is_not_found(&self) -> bool {
        self.kind() == ObjectStoreErrorKind::GetStore
            && self
                .source()
                .and_then(|source| source.downcast_ref::<GetStreamError>())
                .is_some_and(NotFound::is_not_found)
    }
}

impl sealed::Sealed for CreateKeyValueError {}
impl AlreadyExists for CreateKeyValueError {
    /// Covers `create_object_store`, whose error is this type.
    fn is_already_exists(&self) -> bool {
        self.kind() == CreateKeyValueErrorKind::BucketCreate
            && self
                .source()
                .and_then(|source| source.downcast_ref::<CreateStreamError>())
                .is_some_and(AlreadyExists::is_already_exists)
    }
}

impl sealed::Sealed for CreateError {}
impl AlreadyExists for CreateError {
    /// A key `create` that lost the key to another writer.
    fn is_already_exists(&self) -> bool {
        self.kind() == CreateErrorKind::AlreadyExists
    }
}

impl sealed::Sealed for UpdateError {}
impl WrongLastRevision for UpdateError {
    /// Covers `delete` and `purge`, whose errors are this type.
    fn is_wrong_last_revision(&self) -> bool {
        self.kind() == UpdateErrorKind::WrongLastRevision
    }
}

impl sealed::Sealed for ConsumerError {}
impl NotFound for ConsumerError {
    fn is_not_found(&self) -> bool {
        matches!(self.kind(), ConsumerErrorKind::JetStream(ref source) if has_code(source, CONSUMER_NOT_FOUND))
    }
}
impl AlreadyExists for ConsumerError {
    fn is_already_exists(&self) -> bool {
        matches!(self.kind(), ConsumerErrorKind::JetStream(ref source) if has_code(source, CONSUMER_EXISTS))
    }
}

impl sealed::Sealed for ConsumerInfoError {}
impl NotFound for ConsumerInfoError {
    /// The consumer is absent. A missing stream is a different answer; see
    /// [`ConsumerInfoErrorKind::StreamNotFound`].
    fn is_not_found(&self) -> bool {
        match self.kind() {
            ConsumerInfoErrorKind::NotFound => true,
            ConsumerInfoErrorKind::JetStream(ref source) => has_code(source, CONSUMER_NOT_FOUND),
            _ => false,
        }
    }
}

impl sealed::Sealed for ConsumerUpdateError {}
impl NotFound for ConsumerUpdateError {
    fn is_not_found(&self) -> bool {
        match self.kind() {
            ConsumerUpdateErrorKind::DoesNotExist => true,
            ConsumerUpdateErrorKind::JetStream(ref source) => has_code(source, CONSUMER_NOT_FOUND),
            _ => false,
        }
    }
}

impl sealed::Sealed for PublishError {}
impl NotFound for PublishError {
    fn is_not_found(&self) -> bool {
        self.kind() == PublishErrorKind::StreamNotFound
    }
}
impl WrongLastSequence for PublishError {
    fn is_wrong_last_sequence(&self) -> bool {
        self.kind() == PublishErrorKind::WrongLastSequence
            || jetstream_error_in_chain(self).is_some_and(|source| has_code(source, WRONG_LAST_SEQUENCE))
    }
}

#[cfg(test)]
mod tests;
