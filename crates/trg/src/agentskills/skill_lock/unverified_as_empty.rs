//! An absent hash is spelled as the empty string on disk: it marks an entry whose content was never verified.
use super::content_hash::ContentHash;
use serde::{Deserialize, Deserializer, Serializer};

pub fn serialize<S: Serializer>(hash: &Option<ContentHash>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(hash.as_ref().map_or("", ContentHash::as_str))
}

pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<ContentHash>, D::Error> {
    let raw = String::deserialize(deserializer)?;
    if raw.is_empty() {
        return Ok(None);
    }
    ContentHash::parse(&raw).map(Some).map_err(serde::de::Error::custom)
}
