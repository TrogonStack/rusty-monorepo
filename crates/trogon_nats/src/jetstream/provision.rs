//! The JetStream operations `ensure_*` needs, as narrow traits.
//!
//! [`async_nats::jetstream::Context`] implements them (see [`ContextError`]),
//! and [`mocks`](super::mocks) implements them in memory, so provisioning
//! logic is testable without a server.

use std::error::Error;
use std::future::Future;

use async_nats::jetstream::{kv, object_store, stream};

/// A resource that was found, with the stream configuration the server holds
/// for it. For a KV bucket or object store that is the configuration of the
/// backing `KV_<bucket>` / `OBJ_<bucket>` stream.
#[derive(Debug, Clone)]
pub struct Existing<H> {
    pub handle: H,
    pub config: stream::Config,
}

/// What a create call did.
#[derive(Debug, Clone)]
pub enum CreateOutcome<H> {
    Created(H),
    /// The server said the resource exists: a concurrent creator won the race.
    AlreadyExists,
}

/// Read, create and update streams.
///
/// Implementations answer `Ok(None)` for "JetStream says it is not there" and
/// an error for everything else (timeouts, denied requests), so callers never
/// create over a stream they merely failed to read.
pub trait StreamProvisioner: Send + Sync {
    type Error: Error + Send + Sync + 'static;
    type Stream: Send;

    fn get_stream(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<Existing<Self::Stream>>, Self::Error>> + Send;

    fn create_stream(
        &self,
        config: stream::Config,
    ) -> impl Future<Output = Result<CreateOutcome<Self::Stream>, Self::Error>> + Send;

    /// Replace the configuration of an existing stream.
    fn update_stream(&self, config: stream::Config) -> impl Future<Output = Result<(), Self::Error>> + Send;
}

/// Read and create KV buckets. Updates go through [`StreamProvisioner::update_stream`]
/// on the bucket's stream.
pub trait KeyValueProvisioner: StreamProvisioner {
    type KeyValue: Send;

    fn get_key_value(
        &self,
        bucket: &str,
    ) -> impl Future<Output = Result<Option<Existing<Self::KeyValue>>, Self::Error>> + Send;

    fn create_key_value(
        &self,
        config: kv::Config,
    ) -> impl Future<Output = Result<CreateOutcome<Self::KeyValue>, Self::Error>> + Send;
}

/// Read and create object stores. Updates go through [`StreamProvisioner::update_stream`]
/// on the store's stream.
pub trait ObjectStoreProvisioner: StreamProvisioner {
    type ObjectStore: Send;

    fn get_object_store(
        &self,
        bucket: &str,
    ) -> impl Future<Output = Result<Option<Existing<Self::ObjectStore>>, Self::Error>> + Send;

    fn create_object_store(
        &self,
        config: object_store::Config,
    ) -> impl Future<Output = Result<CreateOutcome<Self::ObjectStore>, Self::Error>> + Send;
}
