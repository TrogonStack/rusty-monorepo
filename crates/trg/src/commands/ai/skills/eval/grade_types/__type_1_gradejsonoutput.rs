#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What `grade` reports, and what `run --grade` reports for the stage it just
/// ran. One shape, because a caller reading the grade out of a chained run and
/// out of a standalone `grade` is reading the same thing.
#[derive(Serialize)]
pub(crate) struct GradeJsonOutput<'a> {
    pub(super) report_dir: String,
    pub(super) exit_code: ExitCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) grade: Option<&'a GradeReport>,
}

impl<'a> GradeJsonOutput<'a> {
    pub(crate) fn new(report_dir: &Path, exit_code: ExitCode, grade: Option<&'a GradeReport>) -> Self {
        Self {
            report_dir: report_dir.display().to_string(),
            exit_code,
            grade,
        }
    }
}
