#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Default)]
pub struct CompareOptions {
    pub pairs: Vec<ScenarioPair>,
    pub judge: JudgeKind,
    pub judge_provider: JudgeProvider,
    pub judge_model: Option<String>,
    pub judge_command: Option<String>,
    pub emit_comparison_json: bool,
}
