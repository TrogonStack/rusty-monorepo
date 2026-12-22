//! An in-memory JetStream for testing code built on [`ensure_stream`](super::ensure_stream)
//! and friends without a server.
//!
//! [`MockJetStream`] implements [`StreamProvisioner`], [`KeyValueProvisioner`]
//! and [`ObjectStoreProvisioner`]. It keeps stream configurations by name (KV
//! buckets and object stores live in `KV_<bucket>` / `OBJ_<bucket>` like on a
//! server), records every call, rejects updates to storage and retention the
//! way the server does, and can simulate a lost create race or a failing call.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_nats::jetstream::{kv, object_store, stream};

use super::ensure::{kv_desired_stream, object_store_desired_stream};
use super::names::{kv_stream_name, object_store_stream_name};
use super::provision::{CreateOutcome, Existing, KeyValueProvisioner, ObjectStoreProvisioner, StreamProvisioner};

/// A handle returned by the mock: the name of the stream behind the resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockHandle(pub String);

/// A failure injected with [`MockJetStream::fail_next`], or a refused update.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct MockError(pub String);

/// The kind of request a mock call makes, for [`MockJetStream::fail_next`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operation {
    Get,
    Create,
    Update,
}

/// One call the mock received, with the stream name it targeted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub operation: Operation,
    pub stream: String,
}

#[derive(Debug, Default)]
struct State {
    streams: HashMap<String, stream::Config>,
    calls: Vec<Call>,
    races: HashMap<String, stream::Config>,
    failures: HashMap<Operation, Vec<String>>,
}

/// An in-memory JetStream. Clones share state.
#[derive(Debug, Clone, Default)]
pub struct MockJetStream {
    state: Arc<Mutex<State>>,
}

impl MockJetStream {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("mock state lock poisoned")
    }

    /// Seed a stream, as if it had been created before the test began.
    #[must_use]
    pub fn with_stream(self, config: stream::Config) -> Self {
        self.lock().streams.insert(config.name.clone(), config);
        self
    }

    /// Seed a KV bucket.
    #[must_use]
    pub fn with_kv(self, config: &kv::Config) -> Self {
        let stream = kv_server_config(config);
        self.with_stream(stream)
    }

    /// Seed an object store.
    #[must_use]
    pub fn with_object_store(self, config: &object_store::Config) -> Self {
        let stream = object_store_server_config(config);
        self.with_stream(stream)
    }

    /// The configuration currently held for the stream `name`.
    #[must_use]
    pub fn stream_config(&self, name: &str) -> Option<stream::Config> {
        self.lock().streams.get(name).cloned()
    }

    /// Every call received so far, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        self.lock().calls.clone()
    }

    /// Calls of one kind received so far.
    #[must_use]
    pub fn calls_of(&self, operation: Operation) -> Vec<Call> {
        self.lock()
            .calls
            .iter()
            .filter(|call| call.operation == operation)
            .cloned()
            .collect()
    }

    /// The next create of the stream `name` (directly, or as a KV bucket or
    /// object store) loses a race: `winner` is stored as if another process
    /// created it first, and the create answers "already exists".
    pub fn race_create(&self, name: &str, winner: stream::Config) {
        self.lock().races.insert(name.to_string(), winner);
    }

    /// The next call of `operation` fails with `message`.
    pub fn fail_next(&self, operation: Operation, message: &str) {
        self.lock()
            .failures
            .entry(operation)
            .or_default()
            .push(message.to_string());
    }

    fn record(&self, operation: Operation, stream: &str) -> Result<MutexGuard<'_, State>, MockError> {
        let mut state = self.lock();
        state.calls.push(Call {
            operation,
            stream: stream.to_string(),
        });
        if let Some(queue) = state.failures.get_mut(&operation) {
            if !queue.is_empty() {
                return Err(MockError(queue.remove(0)));
            }
        }
        Ok(state)
    }

    fn get(&self, name: &str) -> Result<Option<Existing<MockHandle>>, MockError> {
        let state = self.record(Operation::Get, name)?;
        Ok(state.streams.get(name).map(|config| Existing {
            handle: MockHandle(name.to_string()),
            config: config.clone(),
        }))
    }

    fn create(&self, config: stream::Config) -> Result<CreateOutcome<MockHandle>, MockError> {
        let name = config.name.clone();
        let mut state = self.record(Operation::Create, &name)?;
        if let Some(winner) = state.races.remove(&name) {
            state.streams.insert(name, winner);
            return Ok(CreateOutcome::AlreadyExists);
        }
        if state.streams.contains_key(&name) {
            return Ok(CreateOutcome::AlreadyExists);
        }
        state.streams.insert(name.clone(), config);
        Ok(CreateOutcome::Created(MockHandle(name)))
    }
}

/// What a server stores for a KV bucket: the compared fields plus the defaults it fills in.
fn kv_server_config(config: &kv::Config) -> stream::Config {
    let mut stream = kv_desired_stream(config);
    stream.subjects = vec![format!("$KV.{}.>", config.bucket)];
    if stream.max_messages_per_subject < 1 {
        stream.max_messages_per_subject = 1;
    }
    stream.num_replicas = stream.num_replicas.max(1);
    stream.allow_rollup = true;
    stream.deny_delete = true;
    stream.allow_direct = true;
    stream
}

fn object_store_server_config(config: &object_store::Config) -> stream::Config {
    let mut stream = object_store_desired_stream(config);
    stream.subjects = vec![format!("$O.{}.C.>", config.bucket), format!("$O.{}.M.>", config.bucket)];
    stream.num_replicas = stream.num_replicas.max(1);
    stream.allow_rollup = true;
    stream.allow_direct = true;
    stream
}

impl StreamProvisioner for MockJetStream {
    type Error = MockError;
    type Stream = MockHandle;

    async fn get_stream(&self, name: &str) -> Result<Option<Existing<Self::Stream>>, Self::Error> {
        self.get(name)
    }

    async fn create_stream(&self, config: stream::Config) -> Result<CreateOutcome<Self::Stream>, Self::Error> {
        self.create(config)
    }

    async fn update_stream(&self, config: stream::Config) -> Result<(), Self::Error> {
        let mut state = self.record(Operation::Update, &config.name)?;
        let Some(live) = state.streams.get(&config.name) else {
            return Err(MockError(format!("stream {} not found", config.name)));
        };
        if live.storage != config.storage {
            return Err(MockError(
                "stream configuration update can not change storage type".to_string(),
            ));
        }
        if live.retention != config.retention {
            return Err(MockError(
                "stream configuration update can not change retention policy".to_string(),
            ));
        }
        state.streams.insert(config.name.clone(), config);
        Ok(())
    }
}

impl KeyValueProvisioner for MockJetStream {
    type KeyValue = MockHandle;

    async fn get_key_value(&self, bucket: &str) -> Result<Option<Existing<Self::KeyValue>>, Self::Error> {
        self.get(&kv_stream_name(bucket))
    }

    async fn create_key_value(&self, config: kv::Config) -> Result<CreateOutcome<Self::KeyValue>, Self::Error> {
        self.create(kv_server_config(&config))
    }
}

impl ObjectStoreProvisioner for MockJetStream {
    type ObjectStore = MockHandle;

    async fn get_object_store(&self, bucket: &str) -> Result<Option<Existing<Self::ObjectStore>>, Self::Error> {
        self.get(&object_store_stream_name(bucket))
    }

    async fn create_object_store(
        &self,
        config: object_store::Config,
    ) -> Result<CreateOutcome<Self::ObjectStore>, Self::Error> {
        self.create(object_store_server_config(&config))
    }
}
