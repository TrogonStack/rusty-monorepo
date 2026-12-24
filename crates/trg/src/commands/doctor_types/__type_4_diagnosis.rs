#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Every subject one `doctor` run looked at.
///
/// A config declaring several backends is one an operator is midway through
/// setting up, which is exactly when checking them one at a time is the least
/// useful thing to be asked to do.
#[derive(Debug, Clone, Serialize)]
pub struct Diagnosis {
    pub backends: Vec<Report>,
}

impl Diagnosis {
    pub fn is_healthy(&self) -> bool {
        self.backends.iter().all(Report::is_healthy)
    }

    pub fn exit_code(&self) -> ExitCode {
        ExitCode::from_success(self.is_healthy())
    }

    pub fn to_text(&self) -> String {
        let mut out = self.backends.iter().map(Report::to_text).collect::<Vec<_>>().join("\n");

        if self.backends.len() > 1 {
            let failed = self.backends.iter().filter(|r| !r.is_healthy()).count();
            out.push_str(&format!(
                "\n{} backends checked, {failed} failed\n",
                self.backends.len()
            ));
        }

        out
    }
}
