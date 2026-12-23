mod constants;
use constants::CURRENT;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProjectLockVersion;

impl Serialize for ProjectLockVersion {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u32(CURRENT)
    }
}

impl<'de> Deserialize<'de> for ProjectLockVersion {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let version = u32::deserialize(deserializer)?;
        if version == CURRENT {
            Ok(Self)
        } else {
            Err(serde::de::Error::custom(format!(
                "unsupported lock version {version} (expected {CURRENT})"
            )))
        }
    }
}
