#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The grading method a pass chose, and only the settings that method uses.
///
/// A record shaped as a flat bag of optional fields lets a script grader's `command`
/// and an LLM judge's `provider` and `model` sit side by side, empty rather than
/// absent, on a pass that used neither. Tagging the choice keeps each field with the
/// only mode it means anything for. `Auto` carries its judge as an option rather than
/// a bare `Llm`-shaped record: an auto pass over a suite of typed graders never
/// resolves one, and that absence has to read as absent, not as a judge whose fields
/// happen to be empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum GraderChoice {
    Auto {
        #[serde(skip_serializing_if = "Option::is_none")]
        judge: Option<JudgeSettings>,
    },
    None,
    Llm {
        #[serde(flatten)]
        judge: JudgeSettings,
    },
    Script {
        #[serde(skip_serializing_if = "Option::is_none")]
        command: Option<String>,
    },
}
