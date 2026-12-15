use std::collections::HashMap;

use serde::Deserialize;
use thiserror::Error;
use trogon_claims::{ActorIssuer, ActorKey, ClientId, Issuer, ObjectId, PrincipalKey, SubjectId, ValueObjectError};

/// Synchronous lookups against trusted local data shared by both transports.
/// Resolve the full issuer-scoped key and return `None` for an unknown identity.
pub trait Directory: Send + Sync + 'static {
    fn account(&self, key: &PrincipalKey) -> Option<ObjectId>;
    fn service(&self, key: &ActorKey) -> Option<ObjectId>;
}

#[derive(Debug, Error)]
pub enum DirectoryError {
    #[error("expected a directory object with users and services")]
    ExpectedObject,
    #[error("invalid directory JSON")]
    Format(#[from] serde_json::Error),
    #[error("invalid directory identifier")]
    Invalid(#[from] ValueObjectError),
    #[error("directory keys must not be blank")]
    BlankKey,
    #[error("users require a subject")]
    MissingSubject,
    #[error("duplicate issuer-scoped directory key")]
    DuplicateKey,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    users: Vec<Mapping>,
    services: Vec<Mapping>,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Mapping {
    Subject { iss: String, sub: String, id: String },
    Client { iss: String, client_id: String, id: String },
}

fn nonblank(value: String) -> Result<String, DirectoryError> {
    if value.trim().is_empty() {
        return Err(DirectoryError::BlankKey);
    }
    Ok(value)
}

/// An immutable index of user and service mappings loaded before serving requests.
pub struct InMemoryDirectory {
    users: HashMap<PrincipalKey, ObjectId>,
    services: HashMap<ActorKey, ObjectId>,
}

impl InMemoryDirectory {
    /// Read the format in `directory.json`. A service may have several distinct
    /// keys that resolve to one local ID. Each key must have exactly one mapping.
    pub fn from_json(json: &str) -> Result<Self, DirectoryError> {
        // Serde also accepts positional arrays for named structs.
        if !json.trim_start().starts_with('{') {
            return Err(DirectoryError::ExpectedObject);
        }
        let config: Config = serde_json::from_str(json)?;
        let mut users = HashMap::with_capacity(config.users.len());
        for mapping in config.users {
            let Mapping::Subject { iss, sub, id } = mapping else {
                return Err(DirectoryError::MissingSubject);
            };
            let key = PrincipalKey::new(Issuer::try_new(nonblank(iss)?)?, SubjectId::try_new(nonblank(sub)?)?);
            if users.insert(key, ObjectId::try_new(id)?).is_some() {
                return Err(DirectoryError::DuplicateKey);
            }
        }
        let mut services = HashMap::with_capacity(config.services.len());
        for mapping in config.services {
            let (key, id) = match mapping {
                Mapping::Subject { iss, sub, id } => (
                    ActorKey::Subject {
                        issuer: ActorIssuer::Stated(Issuer::try_new(nonblank(iss)?)?),
                        sub: SubjectId::try_new(nonblank(sub)?)?,
                    },
                    id,
                ),
                Mapping::Client { iss, client_id, id } => (
                    ActorKey::Client {
                        issuer: ActorIssuer::Stated(Issuer::try_new(nonblank(iss)?)?),
                        client_id: ClientId::try_new(nonblank(client_id)?)?,
                    },
                    id,
                ),
            };
            if services.insert(key, ObjectId::try_new(id)?).is_some() {
                return Err(DirectoryError::DuplicateKey);
            }
        }
        Ok(Self { users, services })
    }
}

impl Directory for InMemoryDirectory {
    fn account(&self, key: &PrincipalKey) -> Option<ObjectId> {
        self.users.get(key).cloned()
    }

    fn service(&self, key: &ActorKey) -> Option<ObjectId> {
        self.services.get(key).cloned()
    }
}
