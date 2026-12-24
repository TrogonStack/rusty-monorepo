mod constants;
use constants::HEX_LEN;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Lowercase hex SHA-256 of a skill's installed content.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContentHash(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a 64 character lowercase hex SHA-256")]
pub struct ContentHashError(String);

impl ContentHash {
    pub fn parse(value: &str) -> Result<Self, ContentHashError> {
        let valid = value.len() == HEX_LEN && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if valid {
            Ok(Self(value.to_string()))
        } else {
            Err(ContentHashError(value.to_string()))
        }
    }

    pub(super) fn from_digest(digest: impl AsRef<[u8]>) -> Self {
        Self(crate::agentskills::hex_encode(digest))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for ContentHash {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ContentHash {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}
