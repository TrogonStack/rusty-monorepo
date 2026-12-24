#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

pub struct EvalPromptInput<'a> {
    pub scenario: ScenarioKind,
    pub eval: &'a EvalCase,
    pub skill_md: Option<&'a str>,
}
