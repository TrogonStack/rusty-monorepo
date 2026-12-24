#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq)]
pub enum StepKind {
    Chat {
        /// The model `trg` asked the harness for, absent when the harness chose.
        request_model: Option<String>,
        /// The model the harness's stream says answered.
        response_model: Option<String>,
        response_id: Option<String>,
        usage: TurnUsage,
    },
    Tool {
        name: String,
        call_id: String,
        arguments: Option<String>,
        result: Option<String>,
    },
}
