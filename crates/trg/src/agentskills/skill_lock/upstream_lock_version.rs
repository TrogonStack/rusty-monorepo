#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamLockVersion {
    /// Hashes were locale dependent and unframed.
    V1,
    V2,
}
