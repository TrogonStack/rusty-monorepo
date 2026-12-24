#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug)]
pub struct CapturedProcess {
    pub stdout: Vec<u8>,
    /// When each line of `stdout` arrived.
    pub stdout_timeline: StdoutTimeline,
    pub started_at: SystemTime,
    pub pid: u32,
    pub stderr: Vec<u8>,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    /// The cap the harness went past, when one of the run's caps is what stopped it.
    pub cap_reached: Option<RunCap>,
    /// When the harness was seen exiting, or was killed at its time limit or a cap.
    pub ended_at: SystemTime,
    pub duration_ms: u64,
}
