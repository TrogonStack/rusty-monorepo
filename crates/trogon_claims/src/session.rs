//! Versioned snapshots of dynamic identities and principals for trusted session stores.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::identity::Identity;
use crate::principal::Principal;

/// A decoded principal from storage. The caller must authenticate the storage
/// and validate session freshness before restoring the principal.
pub struct StoredPrincipal(Principal);

impl StoredPrincipal {
    pub fn into_trusted_principal(self) -> Principal {
        self.0
    }
}

/// A decoded identity from storage. As with [`StoredPrincipal`], trust in the
/// session must be established separately.
pub struct StoredIdentity(Identity);

impl StoredIdentity {
    pub fn into_trusted_identity(self) -> Identity {
        self.0
    }
}

impl Serialize for Principal {
    fn serialize<S: Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("session storage unavailable"))
    }
}

impl<'de> Deserialize<'de> for StoredPrincipal {
    fn deserialize<D: Deserializer<'de>>(_deserializer: D) -> Result<Self, D::Error> {
        Err(serde::de::Error::custom("session storage unavailable"))
    }
}

impl Serialize for Identity {
    fn serialize<S: Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("session storage unavailable"))
    }
}

impl<'de> Deserialize<'de> for StoredIdentity {
    fn deserialize<D: Deserializer<'de>>(_deserializer: D) -> Result<Self, D::Error> {
        Err(serde::de::Error::custom("session storage unavailable"))
    }
}
