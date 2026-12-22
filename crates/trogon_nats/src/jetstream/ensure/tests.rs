use std::time::Duration;

use async_nats::jetstream::{
    kv, object_store,
    stream::{Config, RetentionPolicy, StorageType},
};

use super::*;
use crate::jetstream::mocks::{MockError, MockJetStream, Operation};

fn stream(name: &str) -> Config {
    Config {
        name: name.to_string(),
        subjects: vec![format!("{name}.>")],
        ..Default::default()
    }
}

fn options(drift: DriftPolicy) -> EnsureOptions {
    EnsureOptions::new(drift)
}

#[tokio::test]
async fn creates_a_missing_stream() {
    let js = MockJetStream::new();
    let ensured = ensure_stream(&js, stream("events"), &options(DriftPolicy::Fail))
        .await
        .unwrap();

    assert_eq!(ensured.outcome, Outcome::Created);
    assert!(ensured.drift.is_empty());
    assert_eq!(js.stream_config("events").unwrap().subjects, vec!["events.>"]);
}

#[tokio::test]
async fn an_existing_matching_stream_is_left_alone() {
    let js = MockJetStream::new().with_stream(stream("events"));
    let ensured = ensure_stream(&js, stream("events"), &options(DriftPolicy::Fail))
        .await
        .unwrap();

    assert_eq!(ensured.outcome, Outcome::Unchanged);
    assert!(js.calls_of(Operation::Create).is_empty());
    assert!(js.calls_of(Operation::Update).is_empty());
}

#[tokio::test]
async fn a_lost_create_race_reads_the_winner() {
    let js = MockJetStream::new();
    js.race_create("events", stream("events"));
    let ensured = ensure_stream(&js, stream("events"), &options(DriftPolicy::Fail))
        .await
        .unwrap();

    assert_eq!(ensured.outcome, Outcome::Unchanged);
    assert_eq!(js.calls_of(Operation::Get).len(), 2);
}

#[tokio::test]
async fn a_lost_race_still_checks_the_winner_for_drift() {
    let js = MockJetStream::new();
    js.race_create(
        "events",
        Config {
            max_age: Duration::from_secs(5),
            ..stream("events")
        },
    );
    let desired = Config {
        max_age: Duration::from_secs(60),
        ..stream("events")
    };
    let error = ensure_stream(&js, desired, &options(DriftPolicy::Fail))
        .await
        .unwrap_err();

    assert!(matches!(error, EnsureError::Drift { .. }), "{error}");
}

#[tokio::test]
async fn a_failed_get_never_creates() {
    let js = MockJetStream::new();
    js.fail_next(Operation::Get, "timed out");
    let error = ensure_stream(&js, stream("events"), &options(DriftPolicy::Fail))
        .await
        .unwrap_err();

    assert!(
        matches!(error, EnsureError::Backend { operation: "get", .. }),
        "{error}"
    );
    assert!(js.calls_of(Operation::Create).is_empty());
}

#[tokio::test]
async fn a_failed_create_is_a_backend_error() {
    let js = MockJetStream::new();
    js.fail_next(Operation::Create, "denied");
    let error = ensure_stream(&js, stream("events"), &options(DriftPolicy::Fail))
        .await
        .unwrap_err();

    match error {
        EnsureError::Backend {
            operation: "create",
            source,
            ..
        } => assert_eq!(source, MockError("denied".into())),
        other => panic!("unexpected {other}"),
    }
}

#[tokio::test]
async fn fail_policy_lists_every_drifted_field() {
    let js = MockJetStream::new().with_stream(Config {
        max_age: Duration::from_secs(5),
        max_bytes: 10,
        ..stream("events")
    });
    let desired = Config {
        max_age: Duration::from_secs(60),
        max_bytes: 20,
        ..stream("events")
    };
    let error = ensure_stream(&js, desired, &options(DriftPolicy::Fail))
        .await
        .unwrap_err();

    let EnsureError::Drift { drift, .. } = &error else {
        panic!("unexpected {error}");
    };
    let fields: Vec<_> = drift.iter().map(|d| d.field).collect();
    assert_eq!(fields, [StreamField::MaxBytes, StreamField::MaxAge]);
    assert!(error.to_string().contains("max_age: expected 60s, found 5s"), "{error}");
    assert!(js.calls_of(Operation::Update).is_empty());
}

#[tokio::test]
async fn update_policy_writes_only_the_drifted_fields() {
    let operator_set = Config {
        max_age: Duration::from_secs(5),
        num_replicas: 3,
        ..stream("events")
    };
    let js = MockJetStream::new().with_stream(operator_set);
    let desired = Config {
        max_age: Duration::from_secs(60),
        ..stream("events")
    };
    let ensured = ensure_stream(&js, desired, &options(DriftPolicy::Update))
        .await
        .unwrap();

    assert_eq!(ensured.outcome, Outcome::Updated);
    assert_eq!(ensured.drift.len(), 1);
    let stored = js.stream_config("events").unwrap();
    assert_eq!(stored.max_age, Duration::from_secs(60));
    assert_eq!(stored.num_replicas, 3, "fields the caller did not declare are kept");
}

#[tokio::test]
async fn update_policy_refuses_immutable_drift_without_writing() {
    let js = MockJetStream::new().with_stream(Config {
        storage: StorageType::Memory,
        max_age: Duration::from_secs(5),
        ..stream("events")
    });
    let desired = Config {
        max_age: Duration::from_secs(60),
        ..stream("events")
    };
    let options =
        options(DriftPolicy::Update).with_fields(Fields::Only(vec![StreamField::Storage, StreamField::MaxAge]));
    let error = ensure_stream(&js, desired, &options).await.unwrap_err();

    let EnsureError::ImmutableDrift { immutable, drift, .. } = &error else {
        panic!("unexpected {error}");
    };
    assert_eq!(immutable, &[StreamField::Storage]);
    assert_eq!(drift.len(), 2);
    assert!(js.calls_of(Operation::Update).is_empty());
}

#[tokio::test]
async fn retention_is_immutable() {
    let js = MockJetStream::new().with_stream(stream("events"));
    let desired = Config {
        retention: RetentionPolicy::WorkQueue,
        ..stream("events")
    };
    let error = ensure_stream(&js, desired, &options(DriftPolicy::Update))
        .await
        .unwrap_err();

    assert!(
        matches!(&error, EnsureError::ImmutableDrift { immutable, .. } if immutable == &[StreamField::Retention]),
        "{error}"
    );
}

#[tokio::test]
async fn ignore_policy_reports_drift_and_writes_nothing() {
    let js = MockJetStream::new().with_stream(Config {
        max_age: Duration::from_secs(5),
        ..stream("events")
    });
    let desired = Config {
        max_age: Duration::from_secs(60),
        ..stream("events")
    };
    let ensured = ensure_stream(&js, desired, &options(DriftPolicy::Ignore))
        .await
        .unwrap();

    assert_eq!(ensured.outcome, Outcome::DriftIgnored);
    assert_eq!(ensured.drift[0].field, StreamField::MaxAge);
    assert_eq!(js.stream_config("events").unwrap().max_age, Duration::from_secs(5));
}

#[tokio::test]
async fn a_failed_update_is_a_backend_error() {
    let js = MockJetStream::new().with_stream(Config {
        max_age: Duration::from_secs(5),
        ..stream("events")
    });
    js.fail_next(Operation::Update, "denied");
    let desired = Config {
        max_age: Duration::from_secs(60),
        ..stream("events")
    };
    let error = ensure_stream(&js, desired, &options(DriftPolicy::Update))
        .await
        .unwrap_err();

    assert!(
        matches!(
            error,
            EnsureError::Backend {
                operation: "update",
                ..
            }
        ),
        "{error}"
    );
}

fn bucket(history: i64) -> kv::Config {
    kv::Config {
        bucket: "settings".into(),
        history,
        ..Default::default()
    }
}

#[tokio::test]
async fn kv_is_created_in_its_backing_stream() {
    let js = MockJetStream::new();
    let ensured = ensure_kv(&js, bucket(1), &options(DriftPolicy::Fail)).await.unwrap();

    assert_eq!(ensured.outcome, Outcome::Created);
    assert_eq!(js.stream_config("KV_settings").unwrap().max_messages_per_subject, 1);
}

#[tokio::test]
async fn kv_history_drift_fails() {
    let js = MockJetStream::new().with_kv(&bucket(5));
    let error = ensure_kv(&js, bucket(1), &options(DriftPolicy::Fail))
        .await
        .unwrap_err();

    assert!(
        matches!(&error, EnsureError::Drift { drift, .. } if drift[0].field == StreamField::MaxMessagesPerSubject
            && drift[0].expected == "1"
            && drift[0].actual == "5"),
        "{error}"
    );
}

#[tokio::test]
async fn kv_history_left_unset_accepts_any_history() {
    let js = MockJetStream::new().with_kv(&bucket(5));
    let ensured = ensure_kv(&js, bucket(0), &options(DriftPolicy::Fail)).await.unwrap();
    assert_eq!(ensured.outcome, Outcome::Unchanged);
}

#[tokio::test]
async fn kv_update_applies_max_age_and_keeps_the_bucket_subjects() {
    let js = MockJetStream::new().with_kv(&bucket(1));
    let desired = kv::Config {
        max_age: Duration::from_secs(30),
        ..bucket(1)
    };
    let ensured = ensure_kv(&js, desired, &options(DriftPolicy::Update)).await.unwrap();

    assert_eq!(ensured.outcome, Outcome::Updated);
    let stored = js.stream_config("KV_settings").unwrap();
    assert_eq!(stored.max_age, Duration::from_secs(30));
    assert_eq!(stored.subjects, vec!["$KV.settings.>"]);
}

#[tokio::test]
async fn kv_storage_drift_is_immutable() {
    let js = MockJetStream::new().with_kv(&kv::Config {
        storage: StorageType::Memory,
        ..bucket(1)
    });
    let desired = kv::Config {
        storage: StorageType::File,
        ..bucket(1)
    };
    let options = options(DriftPolicy::Update).with_fields(Fields::Only(vec![StreamField::Storage]));
    let error = ensure_kv(&js, desired, &options).await.unwrap_err();

    assert!(matches!(error, EnsureError::ImmutableDrift { .. }), "{error}");
}

#[tokio::test]
async fn kv_race_reads_the_winner() {
    let js = MockJetStream::new();
    let winner = MockJetStream::new()
        .with_kv(&bucket(1))
        .stream_config("KV_settings")
        .unwrap();
    js.race_create("KV_settings", winner);
    let ensured = ensure_kv(&js, bucket(1), &options(DriftPolicy::Fail)).await.unwrap();
    assert_eq!(ensured.outcome, Outcome::Unchanged);
}

fn store() -> object_store::Config {
    object_store::Config {
        bucket: "blobs".into(),
        max_age: Duration::from_secs(60),
        ..Default::default()
    }
}

#[tokio::test]
async fn object_store_create_then_unchanged() {
    let js = MockJetStream::new();
    let first = ensure_object_store(&js, store(), &options(DriftPolicy::Fail))
        .await
        .unwrap();
    assert_eq!(first.outcome, Outcome::Created);
    assert!(js.stream_config("OBJ_blobs").is_some());

    let second = ensure_object_store(&js, store(), &options(DriftPolicy::Fail))
        .await
        .unwrap();
    assert_eq!(second.outcome, Outcome::Unchanged);
}

#[tokio::test]
async fn object_store_drift_update() {
    let js = MockJetStream::new().with_object_store(&store());
    let desired = object_store::Config {
        max_age: Duration::from_secs(120),
        ..store()
    };
    let ensured = ensure_object_store(&js, desired, &options(DriftPolicy::Update))
        .await
        .unwrap();

    assert_eq!(ensured.outcome, Outcome::Updated);
    assert_eq!(js.stream_config("OBJ_blobs").unwrap().max_age, Duration::from_secs(120));
}

#[tokio::test]
async fn kv_history_left_unset_is_not_compared_even_under_all_fields() {
    let js = MockJetStream::new().with_kv(&bucket(1));
    let options = EnsureOptions {
        drift: DriftPolicy::Update,
        fields: Fields::All,
    };

    let ensured = ensure_kv(&js, bucket(0), &options).await.unwrap();

    assert_eq!(ensured.outcome, Outcome::Unchanged);
    assert!(js.calls_of(Operation::Update).is_empty());
}
