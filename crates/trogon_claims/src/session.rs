//! Versioned snapshots of dynamic identities and principals for trusted session stores.
//!
//! Serialize a [`Principal`] or [`Identity`] with dynamic claims. Decode only
//! from an authenticated store, and enforce expiry and revocation before
//! promoting [`StoredPrincipal`] or [`StoredIdentity`]. This format does not
//! authenticate the data or enforce the lifetime of a session.
//!
//! Classification and proof verification are request-local. Restore replays
//! only the asserted sender constraint. Encrypted confirmation keys cannot
//! be persisted. Claims themselves may be sensitive, so protect the store.
//!
//! Bootstrap credentials stay outside the storage format.
//!
//! ```compile_fail,E0277
//! fn persist<T: serde::Serialize>() {}
//! persist::<trogon_claims::BootstrapCredential>();
//! ```
//!
//! A decoded record needs an explicit trust decision before use.
//!
//! ```compile_fail,E0277
//! fn restore<T: serde::de::DeserializeOwned>() {}
//! restore::<trogon_claims::Principal>();
//! ```

mod actor;
mod binding;
mod claim;
mod identity;

use serde::{de, ser, Deserialize, Deserializer, Serialize, Serializer};

use self::identity::IdentityRecord;
use crate::constants::SESSION_VERSION;
use crate::identity::Identity;
use crate::principal::{PrimaryIdentityIndex, Principal};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PrincipalRecord {
    version: u8,
    primary: usize,
    identities: Vec<IdentityRecord>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SingleIdentityRecord {
    version: u8,
    identity: IdentityRecord,
}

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
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let primary = self
            .identities()
            .iter()
            .position(|identity| match (identity, self.primary()) {
                (Identity::Anonymous, Identity::Anonymous) => true,
                (Identity::Authenticated(a), Identity::Authenticated(b)) => std::sync::Arc::ptr_eq(a, b),
                _ => false,
            })
            .ok_or_else(|| ser::Error::custom("primary identity is missing"))?;
        PrincipalRecord {
            version: SESSION_VERSION,
            primary,
            identities: self
                .identities()
                .iter()
                .map(IdentityRecord::capture)
                .collect::<Result<_, S::Error>>()?,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for StoredPrincipal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let record = PrincipalRecord::deserialize(deserializer)?;
        if record.version != SESSION_VERSION {
            return Err(de::Error::custom("unsupported principal session version"));
        }
        let mut identities = record.identities.into_iter().map(IdentityRecord::restore::<D::Error>);
        let first = identities
            .next()
            .ok_or_else(|| de::Error::custom("empty principal"))??;
        let mut principal = Principal::new(first);
        for identity in identities {
            principal = principal.with_identity(identity?);
        }
        if record.primary != 0 {
            principal = principal
                .try_with_primary(PrimaryIdentityIndex::new(record.primary))
                .map_err(de::Error::custom)?;
        }
        Ok(Self(principal))
    }
}

impl Serialize for Identity {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SingleIdentityRecord {
            version: SESSION_VERSION,
            identity: IdentityRecord::capture::<S::Error>(self)?,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for StoredIdentity {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let record = SingleIdentityRecord::deserialize(deserializer)?;
        if record.version != SESSION_VERSION {
            return Err(de::Error::custom("unsupported identity session version"));
        }
        record.identity.restore().map(Self)
    }
}
