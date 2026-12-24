#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone)]
pub struct ReportBundle {
    pub report_id: String,
    pub skill_name: String,
    pub document: ReportDocument,
    pub workspace_dirs: Vec<String>,
}
