#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The reference output a `baseline` grader holds a run against, read off disk
/// while the grader is evaluated rather than when the judge is called.
///
/// Reading it here buys what `schema_validation` buys by opening its schema first:
/// a case naming a reference that is missing or blank is an authoring error the
/// first time it is graded, instead of a run that reads as a regression for as long
/// as the judge happens to agree with it. It also means no judge is ever billed for
/// a comparison that had nothing on the other side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaselineReference {
    pub(super) declared: String,
    pub(super) text: String,
}

impl BaselineReference {
    pub fn read(declared: &RelativeSkillPath, resolved: &Path) -> std::result::Result<Self, String> {
        let text = std::fs::read_to_string(resolved)
            .map_err(|e| format!("baseline reference '{}' cannot be read: {e}", resolved.display()))?;
        if text.trim().is_empty() {
            return Err(format!(
                "baseline reference '{declared}' is blank, and every output is at least as good as nothing"
            ));
        }
        Ok(Self {
            declared: declared.to_string(),
            text,
        })
    }

    pub fn declared(&self) -> &str {
        &self.declared
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}
