#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One `chat` or `execute_tool` span, rebuilt.
#[derive(Debug, Clone, PartialEq)]
pub struct HarnessStep {
    pub kind: StepKind,
    pub start: SystemTime,
    pub end: SystemTime,
    pub failure: Option<StepFailure>,
}

impl HarnessStep {
    pub fn name(&self) -> String {
        match &self.kind {
            StepKind::Chat {
                request_model,
                response_model,
                ..
            } => match request_model.as_ref().or(response_model.as_ref()) {
                Some(model) => format!("{} {model}", gen_ai_operation_name::CHAT),
                None => gen_ai_operation_name::CHAT.to_string(),
            },
            StepKind::Tool { name, .. } => format!("{} {name}", gen_ai_operation_name::EXECUTE_TOOL),
        }
    }

    pub fn is_tool(&self) -> bool {
        matches!(self.kind, StepKind::Tool { .. })
    }

    pub fn duration_secs(&self) -> f64 {
        self.end
            .duration_since(self.start)
            .map(|elapsed| elapsed.as_secs_f64())
            .unwrap_or_default()
    }
}
