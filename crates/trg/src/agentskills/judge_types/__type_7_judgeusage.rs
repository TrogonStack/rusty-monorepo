#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Token counts a judge endpoint reported for one turn, normalized to the
/// GenAI conventions: `input_tokens` includes the cached tokens, which the
/// cache fields then break out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JudgeUsage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_input_tokens: Option<u64>,
    pub cache_write_input_tokens: Option<u64>,
}

impl JudgeUsage {
    pub fn from_payload(api: JudgeApi, payload: &serde_json::Value) -> Self {
        let count = |pointer: &str| payload.pointer(pointer).and_then(serde_json::Value::as_u64);
        match api {
            JudgeApi::OpenAiChatCompletions => Self {
                input_tokens: count("/usage/prompt_tokens"),
                output_tokens: count("/usage/completion_tokens"),
                cache_read_input_tokens: count("/usage/prompt_tokens_details/cached_tokens"),
                cache_write_input_tokens: None,
            },
            JudgeApi::AnthropicMessages => {
                let cache_read = count("/usage/cache_read_input_tokens");
                let cache_write = count("/usage/cache_creation_input_tokens");
                Self {
                    input_tokens: count("/usage/input_tokens")
                        .map(|uncached| uncached + cache_read.unwrap_or(0) + cache_write.unwrap_or(0)),
                    output_tokens: count("/usage/output_tokens"),
                    cache_read_input_tokens: cache_read,
                    cache_write_input_tokens: cache_write,
                }
            }
        }
    }
}
