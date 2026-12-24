use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DismissedPrompts {
    #[serde(default, rename = "findSkillsPrompt", skip_serializing_if = "Option::is_none")]
    pub find_skills_prompt: Option<bool>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}
