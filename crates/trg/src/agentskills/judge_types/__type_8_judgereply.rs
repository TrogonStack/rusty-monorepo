#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What a judge endpoint answered one turn with: the text callers parse their
/// verdict from, and what the endpoint said about the call itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgeReply {
    pub content: String,
    pub response_model: Option<JudgeModel>,
    pub response_id: Option<String>,
    pub finish_reason: Option<String>,
    pub usage: JudgeUsage,
}

impl JudgeReply {
    pub fn from_payload(api: JudgeApi, payload: &serde_json::Value) -> Option<Self> {
        let text = |pointer: &str| {
            payload
                .pointer(pointer)
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        };
        let finish_reason = match api {
            JudgeApi::OpenAiChatCompletions => text("/choices/0/finish_reason"),
            JudgeApi::AnthropicMessages => text("/stop_reason"),
        };
        Some(Self {
            content: extract_content(api, payload)?,
            response_model: text("/model").and_then(JudgeModel::new),
            response_id: text("/id"),
            finish_reason,
            usage: JudgeUsage::from_payload(api, payload),
        })
    }
}
