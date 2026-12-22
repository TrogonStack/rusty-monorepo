//! Runs `ensure_*` against a real `nats-server -js`. Needs `nats-server` on PATH:
//! `cargo test -p trogon_nats --features jetstream --test jetstream_ensure -- --ignored`.
#![cfg(feature = "jetstream")]
#![allow(clippy::unwrap_used)]

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use async_nats::jetstream::{
    self, kv, object_store,
    stream::{self, StorageType},
};
use trogon_nats::jetstream::{
    ensure_kv, ensure_object_store, ensure_stream,
    errors::{AlreadyExists, NotFound, WrongLastRevision},
    kv_stream_name, object_store_stream_name, DriftPolicy, EnsureError, EnsureOptions, Fields, Outcome, StreamField,
};

struct Server {
    child: Child,
    url: String,
    _store: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

async fn start() -> (Server, jetstream::Context) {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let store = tempfile::tempdir().unwrap();
    let child = Command::new("nats-server")
        .args(["-js", "-a", "127.0.0.1", "-p", &port.to_string(), "-sd"])
        .arg(store.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let url = format!("127.0.0.1:{port}");
    let server = Server {
        child,
        url: url.clone(),
        _store: store,
    };
    for _ in 0..100 {
        if let Ok(client) = async_nats::connect(&server.url).await {
            return (server, jetstream::new(client));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("nats-server did not accept connections on {url}");
}

fn fail() -> EnsureOptions {
    EnsureOptions::new(DriftPolicy::Fail)
}

#[tokio::test]
#[ignore = "needs nats-server on PATH"]
async fn stream_create_unchanged_drift_update() {
    let (_server, js) = start().await;
    let desired = stream::Config {
        name: "events".into(),
        subjects: vec!["events.>".into()],
        max_age: Duration::from_secs(60),
        ..Default::default()
    };

    let created = ensure_stream(&js, desired.clone(), &fail()).await.unwrap();
    assert_eq!(created.outcome, Outcome::Created);
    let again = ensure_stream(&js, desired.clone(), &fail()).await.unwrap();
    assert_eq!(again.outcome, Outcome::Unchanged);

    let changed = stream::Config {
        max_age: Duration::from_secs(120),
        ..desired.clone()
    };
    let error = ensure_stream(&js, changed.clone(), &fail()).await.unwrap_err();
    assert!(matches!(error, EnsureError::Drift { .. }), "{error}");

    let updated = ensure_stream(&js, changed, &EnsureOptions::new(DriftPolicy::Update))
        .await
        .unwrap();
    assert_eq!(updated.outcome, Outcome::Updated);
    let mut live = js.get_stream("events").await.unwrap();
    assert_eq!(live.info().await.unwrap().config.max_age, Duration::from_secs(120));

    let memory = stream::Config {
        storage: StorageType::Memory,
        ..desired
    };
    let options = EnsureOptions::new(DriftPolicy::Update).with_fields(Fields::Only(vec![StreamField::Storage]));
    let error = ensure_stream(&js, memory, &options).await.unwrap_err();
    assert!(
        matches!(&error, EnsureError::ImmutableDrift { immutable, .. } if immutable == &[StreamField::Storage]),
        "{error}"
    );
}

#[tokio::test]
#[ignore = "needs nats-server on PATH"]
async fn concurrent_ensure_converges() {
    let (_server, js) = start().await;
    let desired = stream::Config {
        name: "raced".into(),
        subjects: vec!["raced.>".into()],
        ..Default::default()
    };
    let results = futures_join(&js, &desired).await;
    assert!(results.iter().all(Result::is_ok), "{results:?}");
    // The server answers a create with an identical config as a success, so several
    // callers may each report `Created`; none may report drift or an error.
    assert!(results.iter().any(|r| matches!(r, Ok(Outcome::Created))), "{results:?}");
}

async fn futures_join(js: &jetstream::Context, desired: &stream::Config) -> Vec<Result<Outcome, String>> {
    let mut tasks = Vec::new();
    for _ in 0..8 {
        let js = js.clone();
        let desired = desired.clone();
        tasks.push(tokio::spawn(async move {
            ensure_stream(&js, desired, &fail())
                .await
                .map(|ensured| ensured.outcome)
                .map_err(|error| error.to_string())
        }));
    }
    let mut out = Vec::new();
    for task in tasks {
        out.push(task.await.unwrap());
    }
    out
}

#[tokio::test]
#[ignore = "needs nats-server on PATH"]
async fn kv_ensure_and_classifiers() {
    let (_server, js) = start().await;
    let config = kv::Config {
        bucket: "settings".into(),
        history: 1,
        ..Default::default()
    };

    let created = ensure_kv(&js, config.clone(), &fail()).await.unwrap();
    assert_eq!(created.outcome, Outcome::Created);
    assert!(js.get_stream(kv_stream_name("settings")).await.is_ok());
    let again = ensure_kv(&js, config.clone(), &fail()).await.unwrap();
    assert_eq!(again.outcome, Outcome::Unchanged);

    let history = kv::Config {
        history: 5,
        ..config.clone()
    };
    let error = ensure_kv(&js, history.clone(), &fail()).await.unwrap_err();
    assert!(matches!(error, EnsureError::Drift { .. }), "{error}");
    let updated = ensure_kv(&js, history, &EnsureOptions::new(DriftPolicy::Update))
        .await
        .unwrap();
    assert_eq!(updated.outcome, Outcome::Updated);

    // Classifiers against real server answers.
    let missing = js.get_key_value("nope").await.unwrap_err();
    assert!(missing.is_not_found(), "{missing}");
    let duplicate = js
        .create_key_value(kv::Config {
            bucket: "settings".into(),
            history: 1,
            ..Default::default()
        })
        .await;
    if let Err(error) = duplicate {
        assert!(error.is_already_exists(), "{error}");
    }
    let store = created.handle;
    let revision = store.create("k", "v".into()).await.unwrap();
    let already = store.create("k", "w".into()).await.unwrap_err();
    assert!(already.is_already_exists());
    let stale = store.update("k", "x".into(), revision + 100).await.unwrap_err();
    assert!(stale.is_wrong_last_revision(), "{stale}");
    let missing_stream = js.get_stream("nope").await.unwrap_err();
    assert!(missing_stream.is_not_found());
}

#[tokio::test]
#[ignore = "needs nats-server on PATH"]
async fn object_store_ensure() {
    let (_server, js) = start().await;
    let config = object_store::Config {
        bucket: "blobs".into(),
        max_age: Duration::from_secs(3600),
        ..Default::default()
    };

    assert_eq!(
        ensure_object_store(&js, config.clone(), &fail()).await.unwrap().outcome,
        Outcome::Created
    );
    assert!(js.get_stream(object_store_stream_name("blobs")).await.is_ok());
    assert_eq!(
        ensure_object_store(&js, config.clone(), &fail()).await.unwrap().outcome,
        Outcome::Unchanged
    );

    let changed = object_store::Config {
        max_age: Duration::from_secs(7200),
        ..config
    };
    let updated = ensure_object_store(&js, changed, &EnsureOptions::new(DriftPolicy::Update))
        .await
        .unwrap();
    assert_eq!(updated.outcome, Outcome::Updated);

    let missing = js.get_object_store("nope").await.err().unwrap();
    assert!(missing.is_not_found(), "{missing}");
}
