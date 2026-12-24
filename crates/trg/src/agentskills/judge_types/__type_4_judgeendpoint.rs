#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A resolved endpoint and credential, ready to be called.
#[derive(Clone)]
pub struct JudgeEndpoint {
    pub provider: JudgeProvider,
    pub model: JudgeModel,
    pub base_url: String,
    pub(super) api_key: SecretString,
}

impl std::fmt::Debug for JudgeEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JudgeEndpoint")
            .field("provider", &self.provider)
            .field("model", &self.model)
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl JudgeEndpoint {
    /// Resolves the endpoint from the provider defaults and the process
    /// environment.
    ///
    /// `field` names the flag the caller is validating, so `compare
    /// --judge-model` and `grade --grader-model` each report against their own
    /// flag.
    pub fn resolve(provider: JudgeProvider, model: &JudgeModel, field: &str) -> Result<Self, EvalError> {
        Self::resolve_from(&ProcessEnv, provider, model, field)
    }

    pub fn resolve_from(
        env: &impl JudgeEnv,
        provider: JudgeProvider,
        model: &JudgeModel,
        field: &str,
    ) -> Result<Self, EvalError> {
        let base_url = match env.non_empty(BASE_URL_ENV) {
            Some(value) => value.trim_end_matches('/').to_string(),
            None => provider
                .default_base_url()
                .ok_or_else(|| {
                    invalid(
                        field,
                        format!(
                            "provider '{}' has no built-in endpoint, so {BASE_URL_ENV} must be set",
                            provider.as_str()
                        ),
                    )
                })?
                .to_string(),
        };

        let key_env = provider.default_api_key_env();
        let api_key = env
            .non_empty(API_KEY_ENV)
            .or_else(|| env.non_empty(key_env))
            .ok_or_else(|| {
                invalid(
                    field,
                    format!(
                        "{key_env} (or {API_KEY_ENV}) must be set to judge with provider '{}'",
                        provider.as_str()
                    ),
                )
            })?;

        Ok(Self {
            provider,
            model: model.clone(),
            base_url,
            api_key: SecretString::from(api_key),
        })
    }

    pub fn url(&self) -> String {
        match self.provider.api() {
            JudgeApi::OpenAiChatCompletions => format!("{}/chat/completions", self.base_url),
            JudgeApi::AnthropicMessages => format!("{}/messages", self.base_url),
        }
    }
}
