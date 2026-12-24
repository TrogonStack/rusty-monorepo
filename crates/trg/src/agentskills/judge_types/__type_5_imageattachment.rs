#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A picture attached to a judge request, already carrying the encoding both
/// providers' vision content parts require.
///
/// Built from `graders::ImageMediaType` plus the file's bytes rather than a
/// path, so a request can be assembled (and, in tests, inspected) without a
/// filesystem in the loop.
#[derive(Debug, Clone)]
pub struct ImageAttachment {
    pub(super) media_type: ImageMediaType,
    pub(super) base64_data: String,
}

impl ImageAttachment {
    pub fn new(media_type: ImageMediaType, bytes: &[u8]) -> Self {
        Self {
            media_type,
            base64_data: base64_encode(bytes),
        }
    }
}
