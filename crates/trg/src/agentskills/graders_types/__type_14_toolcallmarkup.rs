#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where a run's final text first carries tool-call markup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolCallMarkup {
    pub(super) marker: &'static str,
    pub(super) offset: usize,
}

impl ToolCallMarkup {
    pub fn find_in(text: &str) -> Option<Self> {
        let lowered = text.to_ascii_lowercase();
        TOOL_CALL_MARKUP
            .iter()
            .filter_map(|marker| lowered.find(marker).map(|offset| Self { marker, offset }))
            .min_by_key(|found| found.offset)
    }
}

impl fmt::Display for ToolCallMarkup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "tool-call markup '{}' at byte {}",
            self.marker.trim_end(),
            self.offset
        )
    }
}
