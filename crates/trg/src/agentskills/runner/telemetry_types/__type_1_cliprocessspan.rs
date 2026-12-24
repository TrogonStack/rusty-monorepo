#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One child process `trg` runs for an attempt, as an OTel CLI client span named for
/// its executable.
pub(crate) struct CliProcessSpan(pub(super) tracing::Span);

impl CliProcessSpan {
    pub(crate) fn start(executable: &str) -> Self {
        Self(tracing::info_span!(
            "cli process",
            "otel.name" = executable,
            "otel.kind" = "client",
            "otel.status_code" = Empty,
            { PROCESS_EXECUTABLE_NAME } = executable,
            { PROCESS_PID } = Empty,
            { PROCESS_EXIT_CODE } = Empty,
            { ERROR_TYPE } = Empty,
        ))
    }

    pub(crate) fn span(&self) -> &tracing::Span {
        &self.0
    }

    pub(crate) fn spawned(&self, pid: u32) {
        self.0.record(PROCESS_PID, i64::from(pid));
    }

    pub(crate) fn exited(&self, code: Option<i32>) {
        if let Some(code) = code {
            self.0.record(PROCESS_EXIT_CODE, code);
        }
        if let Some(failure) = FailureType::of_exit(code) {
            record_error(&self.0, failure);
        }
    }

    pub(crate) fn failed(&self, failure: FailureType) {
        record_error(&self.0, failure);
    }
}
