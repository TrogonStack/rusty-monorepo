#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetContent {
    Text(String),
    Image { media_type: ImageMediaType, bytes: Vec<u8> },
    Missing(String),
}

impl TargetContent {
    pub(crate) fn from_path(path: &Path) -> Self {
        if let Some(media_type) = ImageMediaType::from_extension(path) {
            return match std::fs::read(path) {
                Ok(bytes) => Self::Image { media_type, bytes },
                Err(e) => Self::Missing(format!("cannot read '{}': {e}", path.display())),
            };
        }
        match std::fs::read_to_string(path) {
            Ok(text) => Self::Text(text),
            Err(e) => Self::Missing(format!("cannot read '{}': {e}", path.display())),
        }
    }
}
