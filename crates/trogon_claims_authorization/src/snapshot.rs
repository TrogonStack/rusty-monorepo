/// The state required for one evaluation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Snapshot<'a, V> {
    /// Read the latest available state.
    Fresh,
    /// Use the revision granted by the first check in this evaluation.
    Exact(&'a V),
}
