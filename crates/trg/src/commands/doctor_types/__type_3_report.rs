#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Everything one `doctor` run found.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub backend: String,
    pub kind: &'static str,
    /// Where this backend puts things, in one line.
    pub target: String,
    pub checks: Vec<Check>,
}

impl Report {
    pub fn is_healthy(&self) -> bool {
        !self.checks.iter().any(|c| matches!(c.outcome, Outcome::Failed { .. }))
    }

    pub fn exit_code(&self) -> ExitCode {
        ExitCode::from_success(self.is_healthy())
    }

    /// Aligned so the outcomes read down a column, since the whole point is to
    /// find the one line that is not `ok`.
    pub fn to_text(&self) -> String {
        let mut out = format!("backend  {} ({})\ntarget   {}\n", self.backend, self.kind, self.target);

        for check in &self.checks {
            out.push_str(&format!("\n  {:<8} {:<14} ", check.outcome.label(), check.name));
            match &check.outcome {
                Outcome::Passed { detail } => out.push_str(detail),
                Outcome::Skipped { because } => out.push_str(because),
                Outcome::Failed { detail, remedy } => {
                    out.push_str(detail);
                    out.push_str(&format!("\n  {:<8} {:<14} {remedy}", "", ""));
                }
            }
        }

        out.push('\n');
        out
    }
}
