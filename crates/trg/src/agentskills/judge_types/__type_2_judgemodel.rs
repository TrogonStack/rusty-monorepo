#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A judge model identifier that is known to be non-blank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgeModel(pub(super) String);

impl JudgeModel {
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        if value.trim().is_empty() {
            return None;
        }
        Some(Self(value))
    }

    /// The model to judge with: the flag when one was passed, and the environment
    /// otherwise.
    ///
    /// The endpoint and the credential already come from the environment when no flag
    /// names them, and the model is the remaining reason a judged pass needs a second
    /// flag on every invocation. It is read here rather than defaulted to a built-in
    /// identifier because a model name compiled into a release outlives the model.
    pub fn resolve_from(env: &impl JudgeEnv, flag: Option<&str>) -> Option<Self> {
        flag.and_then(Self::new)
            .or_else(|| env.non_empty(MODEL_ENV).and_then(Self::new))
    }

    pub fn resolve(flag: Option<&str>) -> Option<Self> {
        Self::resolve_from(&ProcessEnv, flag)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for JudgeModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
