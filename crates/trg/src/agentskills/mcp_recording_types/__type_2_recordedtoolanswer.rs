#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One `tools/call` result, reduced to what a `fixed` mock declaration can hold: the text a
/// skill would read out of `content[*].text`, and whether the server flagged it as an error.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedToolAnswer {
    pub text: String,
    pub is_error: bool,
}

impl RecordedToolAnswer {
    pub(super) fn from_result(result: &Value) -> Self {
        let is_error = result.get("isError").and_then(Value::as_bool).unwrap_or(false);
        let text_items: Vec<&str> = result
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|item| item.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|item| item.get("text").and_then(Value::as_str))
            .collect();
        let text = if text_items.is_empty() {
            serde_json::to_string(result).unwrap_or_default()
        } else {
            text_items.join("\n")
        };
        Self { text, is_error }
    }
}
