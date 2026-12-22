//! [`StreamProvisioner`] and friends for a real JetStream [`Context`].

use async_nats::jetstream::{kv, object_store, stream, Context};

use super::errors::{AlreadyExists, NotFound};
use super::names::object_store_stream_name;
use super::provision::{CreateOutcome, Existing, KeyValueProvisioner, ObjectStoreProvisioner, StreamProvisioner};

/// A JetStream request failed for a reason other than "not found" or "already exists".
///
/// Wraps the async-nats error so the trait's `Error` is a concrete type.
/// [`ContextError::source`](std::error::Error::source) and
/// [`ContextError::into_inner`] reach the original for classification with
/// [`errors`](super::errors).
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct ContextError(Box<dyn std::error::Error + Send + Sync + 'static>);

impl ContextError {
    fn new(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self(Box::new(error))
    }

    /// The underlying async-nats error.
    #[must_use]
    pub fn into_inner(self) -> Box<dyn std::error::Error + Send + Sync + 'static> {
        self.0
    }

    /// The underlying async-nats error as `E`, when it is one.
    #[must_use]
    pub fn downcast_ref<E: std::error::Error + 'static>(&self) -> Option<&E> {
        self.0.downcast_ref::<E>()
    }
}

impl StreamProvisioner for Context {
    type Error = ContextError;
    type Stream = stream::Stream;

    async fn get_stream(&self, name: &str) -> Result<Option<Existing<Self::Stream>>, Self::Error> {
        match Context::get_stream(self, name).await {
            Ok(stream) => Ok(Some(Existing {
                config: stream.cached_info().config.clone(),
                handle: stream,
            })),
            Err(error) if error.is_not_found() => Ok(None),
            Err(error) => Err(ContextError::new(error)),
        }
    }

    async fn create_stream(&self, config: stream::Config) -> Result<CreateOutcome<Self::Stream>, Self::Error> {
        match Context::create_stream(self, config).await {
            Ok(stream) => Ok(CreateOutcome::Created(stream)),
            Err(error) if error.is_already_exists() => Ok(CreateOutcome::AlreadyExists),
            Err(error) => Err(ContextError::new(error)),
        }
    }

    async fn update_stream(&self, config: stream::Config) -> Result<(), Self::Error> {
        Context::update_stream(self, config)
            .await
            .map(|_| ())
            .map_err(ContextError::new)
    }
}

impl KeyValueProvisioner for Context {
    type KeyValue = kv::Store;

    async fn get_key_value(&self, bucket: &str) -> Result<Option<Existing<Self::KeyValue>>, Self::Error> {
        match Context::get_key_value(self, bucket).await {
            Ok(store) => Ok(Some(Existing {
                config: store.stream.cached_info().config.clone(),
                handle: store,
            })),
            Err(error) if error.is_not_found() => Ok(None),
            Err(error) => Err(ContextError::new(error)),
        }
    }

    async fn create_key_value(&self, config: kv::Config) -> Result<CreateOutcome<Self::KeyValue>, Self::Error> {
        match Context::create_key_value(self, config).await {
            Ok(store) => Ok(CreateOutcome::Created(store)),
            Err(error) if error.is_already_exists() => Ok(CreateOutcome::AlreadyExists),
            Err(error) => Err(ContextError::new(error)),
        }
    }
}

impl ObjectStoreProvisioner for Context {
    type ObjectStore = object_store::ObjectStore;

    async fn get_object_store(&self, bucket: &str) -> Result<Option<Existing<Self::ObjectStore>>, Self::Error> {
        // The store handle hides its stream, so read the configuration from the stream itself.
        let config = match Context::get_stream(self, object_store_stream_name(bucket)).await {
            Ok(stream) => stream.cached_info().config.clone(),
            Err(error) if error.is_not_found() => return Ok(None),
            Err(error) => return Err(ContextError::new(error)),
        };
        match Context::get_object_store(self, bucket).await {
            Ok(handle) => Ok(Some(Existing { handle, config })),
            Err(error) if error.is_not_found() => Ok(None),
            Err(error) => Err(ContextError::new(error)),
        }
    }

    async fn create_object_store(
        &self,
        config: object_store::Config,
    ) -> Result<CreateOutcome<Self::ObjectStore>, Self::Error> {
        match Context::create_object_store(self, config).await {
            Ok(store) => Ok(CreateOutcome::Created(store)),
            Err(error) if error.is_already_exists() => Ok(CreateOutcome::AlreadyExists),
            Err(error) => Err(ContextError::new(error)),
        }
    }
}
