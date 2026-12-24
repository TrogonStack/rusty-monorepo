//! Which of a suite's cases one run covers.
//!
//! A suite grows, and a full pass over it costs a model call per case per scenario per
//! attempt. Running one case while iterating on it, or only the cases a change could have
//! affected, is the difference between an eval that gets run and one that does not.

use clap::ValueEnum;
use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::evals::{EvalCase, EvalError, EvalSplit, Result};

use super::validation::ValidationError;

/// The `--split` flag's own alphabet, which adds `all` to `EvalSplit`'s two values
/// because "narrow to nothing in particular" has to be sayable and `EvalSplit` itself
/// has no such case: a case in a manifest is always train or test, never both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, ValueEnum)]
pub enum SplitArg {
    Train,
    Test,
    #[default]
    All,
}

impl SplitArg {
    /// What this flag value narrows the selection to, or `None` for no narrowing.
    pub fn narrowing(self) -> Option<EvalSplit> {
        match self {
            Self::Train => Some(EvalSplit::Train),
            Self::Test => Some(EvalSplit::Test),
            Self::All => None,
        }
    }
}

#[path = "case_selection_types/__type_1_casepattern.rs"]
mod __type_1_casepattern;
pub use self::__type_1_casepattern::CasePattern;

#[path = "case_selection_types/__type_2_casetag.rs"]
mod __type_2_casetag;
pub use self::__type_2_casetag::CaseTag;

#[path = "case_selection_types/__type_3_caseselection.rs"]
mod __type_3_caseselection;
pub use self::__type_3_caseselection::CaseSelection;

#[path = "case_selection_types/__type_4_declaredevalcase.rs"]
mod __type_4_declaredevalcase;
pub use self::__type_4_declaredevalcase::DeclaredEvalCase;

#[path = "case_selection_types/__type_5_caseselectionrecord.rs"]
mod __type_5_caseselectionrecord;
pub use self::__type_5_caseselectionrecord::CaseSelectionRecord;

fn selection_error(field: &str, message: impl Into<String>) -> EvalError {
    EvalError::Validation(ValidationError::for_field(field, message).into())
}

#[cfg(test)]
#[path = "case_selection_tests.rs"]
mod tests;
