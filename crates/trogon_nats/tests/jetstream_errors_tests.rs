#![cfg(feature = "jetstream")]
#![allow(clippy::unwrap_used)]

use async_nats::jetstream::context::{
    ConsumerInfoError, ConsumerInfoErrorKind, CreateKeyValueError, CreateKeyValueErrorKind, CreateStreamError,
    CreateStreamErrorKind, GetStreamError, GetStreamErrorKind, KeyValueError, KeyValueErrorKind, ObjectStoreError,
    ObjectStoreErrorKind, PublishError, PublishErrorKind,
};
use async_nats::jetstream::kv::{CreateError, CreateErrorKind, UpdateError, UpdateErrorKind};
use async_nats::jetstream::stream::{ConsumerError, ConsumerErrorKind, ConsumerUpdateError, ConsumerUpdateErrorKind};
use async_nats::jetstream::Error as JetStreamError;

use trogon_nats::jetstream::errors::{AlreadyExists, NotFound, WrongLastRevision, WrongLastSequence};

fn api_error(err_code: u64) -> JetStreamError {
    serde_json::from_value(serde_json::json!({
        "code": 400,
        "err_code": err_code,
        "description": "from the server",
    }))
    .unwrap()
}

fn get_stream_not_found() -> GetStreamError {
    GetStreamError::new(GetStreamErrorKind::JetStream(api_error(10059)))
}

fn create_stream_exists() -> CreateStreamError {
    CreateStreamError::new(CreateStreamErrorKind::JetStream(api_error(10058)))
}

#[test]
fn get_stream_not_found_needs_the_server_to_say_so() {
    assert!(get_stream_not_found().is_not_found());
    assert!(!GetStreamError::new(GetStreamErrorKind::JetStream(api_error(10001))).is_not_found());
    assert!(!GetStreamError::new(GetStreamErrorKind::Request).is_not_found());
}

#[test]
fn create_stream_race_is_the_name_in_use_code() {
    assert!(create_stream_exists().is_already_exists());
    assert!(!CreateStreamError::new(CreateStreamErrorKind::JetStream(api_error(10059))).is_already_exists());
    assert!(!CreateStreamError::new(CreateStreamErrorKind::TimedOut).is_already_exists());
}

#[test]
fn update_stream_not_found_by_kind_or_code() {
    assert!(CreateStreamError::new(CreateStreamErrorKind::NotFound).is_not_found());
    assert!(CreateStreamError::new(CreateStreamErrorKind::JetStream(api_error(10059))).is_not_found());
    assert!(!CreateStreamError::new(CreateStreamErrorKind::TimedOut).is_not_found());
}

#[test]
fn key_value_not_found_unwraps_the_get_stream_error() {
    let absent = KeyValueError::with_source(KeyValueErrorKind::GetBucket, get_stream_not_found());
    assert!(absent.is_not_found());

    let timed_out = KeyValueError::with_source(
        KeyValueErrorKind::GetBucket,
        GetStreamError::new(GetStreamErrorKind::Request),
    );
    assert!(!timed_out.is_not_found());
    assert!(!KeyValueError::new(KeyValueErrorKind::GetBucket).is_not_found());
    assert!(!KeyValueError::with_source(KeyValueErrorKind::InvalidStoreName, get_stream_not_found()).is_not_found());
}

#[test]
fn object_store_not_found_unwraps_the_get_stream_error() {
    let absent = ObjectStoreError::with_source(ObjectStoreErrorKind::GetStore, get_stream_not_found());
    assert!(absent.is_not_found());
    assert!(!ObjectStoreError::new(ObjectStoreErrorKind::GetStore).is_not_found());
    assert!(!ObjectStoreError::new(ObjectStoreErrorKind::InvalidBucketName).is_not_found());
}

#[test]
fn bucket_create_race_unwraps_the_create_stream_error() {
    let lost = CreateKeyValueError::with_source(CreateKeyValueErrorKind::BucketCreate, create_stream_exists());
    assert!(lost.is_already_exists());

    let other = CreateKeyValueError::with_source(
        CreateKeyValueErrorKind::BucketCreate,
        CreateStreamError::new(CreateStreamErrorKind::TimedOut),
    );
    assert!(!other.is_already_exists());
    assert!(!CreateKeyValueError::new(CreateKeyValueErrorKind::BucketCreate).is_already_exists());
    assert!(
        !CreateKeyValueError::with_source(CreateKeyValueErrorKind::JetStream, create_stream_exists())
            .is_already_exists()
    );
}

#[test]
fn kv_create_conflict_is_already_exists() {
    assert!(CreateError::new(CreateErrorKind::AlreadyExists).is_already_exists());
    assert!(!CreateError::new(CreateErrorKind::Publish).is_already_exists());
}

#[test]
fn kv_wrong_last_revision() {
    assert!(UpdateError::new(UpdateErrorKind::WrongLastRevision).is_wrong_last_revision());
    assert!(!UpdateError::new(UpdateErrorKind::TimedOut).is_wrong_last_revision());
}

#[test]
fn consumer_codes() {
    let missing = ConsumerError::new(ConsumerErrorKind::JetStream(api_error(10014)));
    assert!(missing.is_not_found());
    assert!(!missing.is_already_exists());

    for code in [10013, 10148] {
        let exists = ConsumerError::new(ConsumerErrorKind::JetStream(api_error(code)));
        assert!(exists.is_already_exists(), "code {code}");
        assert!(!exists.is_not_found(), "code {code}");
    }
    assert!(!ConsumerError::new(ConsumerErrorKind::TimedOut).is_not_found());
}

#[test]
fn consumer_info_not_found_is_the_consumer_not_the_stream() {
    assert!(ConsumerInfoError::new(ConsumerInfoErrorKind::NotFound).is_not_found());
    assert!(!ConsumerInfoError::new(ConsumerInfoErrorKind::StreamNotFound).is_not_found());
    assert!(!ConsumerInfoError::new(ConsumerInfoErrorKind::TimedOut).is_not_found());
}

#[test]
fn consumer_update_does_not_exist() {
    assert!(ConsumerUpdateError::new(ConsumerUpdateErrorKind::DoesNotExist).is_not_found());
    assert!(ConsumerUpdateError::new(ConsumerUpdateErrorKind::JetStream(api_error(10014))).is_not_found());
    assert!(!ConsumerUpdateError::new(ConsumerUpdateErrorKind::TimedOut).is_not_found());
}

#[test]
fn publish_wrong_last_sequence_by_kind_or_code() {
    assert!(PublishError::new(PublishErrorKind::WrongLastSequence).is_wrong_last_sequence());
    assert!(PublishError::with_source(PublishErrorKind::Other, api_error(10071)).is_wrong_last_sequence());
    assert!(!PublishError::with_source(PublishErrorKind::Other, api_error(10070)).is_wrong_last_sequence());
    assert!(!PublishError::new(PublishErrorKind::TimedOut).is_wrong_last_sequence());
}

#[test]
fn publish_to_missing_stream_is_not_found() {
    assert!(PublishError::new(PublishErrorKind::StreamNotFound).is_not_found());
    assert!(!PublishError::new(PublishErrorKind::Other).is_not_found());
}
