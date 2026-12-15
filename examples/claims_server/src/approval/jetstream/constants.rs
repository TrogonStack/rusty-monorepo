use std::time::Duration;

pub(super) const STREAM: &str = "CLAIMS_APPROVALS";
pub(super) const SUBJECT: &str = "example.document.approved.v2";
pub(super) const DURABLE: &str = "approval_projector";
pub(super) const MAX_BYTES: i64 = 16 * 1024 * 1024;
pub(super) const DEADLINE: Duration = Duration::from_secs(5);
pub(super) const ACK_WAIT: Duration = Duration::from_secs(6);
