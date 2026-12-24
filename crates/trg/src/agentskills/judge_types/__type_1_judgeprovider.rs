#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum, Serialize, Deserialize, JsonSchema)]
pub enum JudgeProvider {
    #[default]
    #[value(name = "openai")]
    #[serde(rename = "openai")]
    OpenAi,
    #[value(name = "anthropic")]
    #[serde(rename = "anthropic")]
    Anthropic,
    /// Any endpoint speaking the OpenAI chat-completions protocol, addressed
    /// through `TRG_JUDGE_BASE_URL` and `TRG_JUDGE_API_KEY`.
    #[value(name = "compatible")]
    #[serde(rename = "compatible")]
    Compatible,
}

impl JudgeProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::Compatible => "compatible",
        }
    }

    pub fn api(self) -> JudgeApi {
        match self {
            Self::OpenAi | Self::Compatible => JudgeApi::OpenAiChatCompletions,
            Self::Anthropic => JudgeApi::AnthropicMessages,
        }
    }

    pub(super) fn default_base_url(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("https://api.openai.com/v1"),
            Self::Anthropic => Some("https://api.anthropic.com/v1"),
            Self::Compatible => None,
        }
    }

    pub(super) fn default_api_key_env(self) -> &'static str {
        match self {
            Self::OpenAi => "OPENAI_API_KEY",
            Self::Anthropic => "ANTHROPIC_API_KEY",
            Self::Compatible => API_KEY_ENV,
        }
    }
}
