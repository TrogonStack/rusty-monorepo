use thiserror::Error;
use trogon_claims::{ActorKey, ObjectId, PrincipalKey};

pub trait Directory: Send + Sync + 'static {
    fn account(&self, key: &PrincipalKey) -> Option<ObjectId>;
    fn service(&self, key: &ActorKey) -> Option<ObjectId>;
}

#[derive(Debug, Error)]
pub enum DirectoryError {
    #[error("invalid directory")]
    Invalid,
}

pub struct InMemoryDirectory;

impl InMemoryDirectory {
    pub fn from_json(_json: &str) -> Result<Self, DirectoryError> {
        Ok(Self)
    }
}

impl Directory for InMemoryDirectory {
    fn account(&self, _key: &PrincipalKey) -> Option<ObjectId> {
        None
    }

    fn service(&self, _key: &ActorKey) -> Option<ObjectId> {
        None
    }
}
