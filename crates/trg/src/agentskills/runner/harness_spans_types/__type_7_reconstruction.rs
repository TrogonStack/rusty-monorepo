#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reconstruction {
    pub steps: Vec<HarnessStep>,
    pub summary: HarnessSummary,
}

impl Reconstruction {
    pub fn tool_calls(&self) -> usize {
        self.steps.iter().filter(|step| step.is_tool()).count()
    }

    pub fn inference_calls(&self) -> usize {
        self.steps.len() - self.tool_calls()
    }
}
