#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Every `tools/call` a run made against its mocks, rendered one call per line as
/// `<server>.<tool> <input>` with the input as compact JSON.
///
/// Rendered rather than handed over as the raw log, because the log is a serde encoding:
/// a pattern written against it would be answering questions about field order and
/// whitespace as much as about the call the agent made. The rendering is the documented
/// surface a case writes its patterns against, so it stays stable while the log format is
/// free to grow fields.
///
/// `violations` are left out. A run already reports each one as its own failing assertion,
/// and repeating them here would let one mismatch fail a case twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedMockCalls(pub(super) String);

impl RenderedMockCalls {
    /// Reads the call log a run left behind. `Ok(None)` only where no log exists at all,
    /// which is a run no mock server ever came up for rather than a run that called nothing.
    ///
    /// Every other error is handed back rather than folded into that answer. A log that is
    /// there but unreadable is a broken artifact, and reporting it as an absent one would
    /// say the harness never offered the control, which is a different claim and the one
    /// that quietly drops the check out of the score.
    pub fn read(path: &Path) -> io::Result<Option<Self>> {
        match fs::read_to_string(path) {
            Ok(contents) => Ok(Some(Self::render(&contents))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// A line the log cannot be read back from is kept and marked rather than dropped: two
    /// mock servers append to the same file, so an interleaved write is possible, and a
    /// call that silently disappears reads to a grader as a call the agent never made.
    pub(super) fn render(contents: &str) -> Self {
        let lines: Vec<String> = contents
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| match serde_json::from_str::<MockCallLogEntry>(line) {
                Ok(entry) => format!(
                    "{}.{} {}",
                    entry.server,
                    entry.tool,
                    serde_json::to_string(&entry.input).unwrap_or_else(|_| "null".to_string())
                ),
                Err(_) => format!("<unparsed> {}", line.trim()),
            })
            .collect();
        Self(lines.join("\n"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_text(self) -> String {
        self.0
    }
}
