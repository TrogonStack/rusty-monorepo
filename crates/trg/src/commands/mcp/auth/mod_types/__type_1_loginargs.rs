#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Args, Debug, Clone)]
pub struct LoginArgs {
    /// Server name as it appears under `[mcp.servers.<name>]`.
    #[arg(long)]
    pub server: String,

    /// Output format. The authorize URL and the browser prompt go to stderr
    /// under either one; `json` prints only the outcome of the flow.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub output_format: OutputFormat,

    /// Discard whatever is stored and run the flow again, even when the stored
    /// credentials still work.
    #[arg(long)]
    pub force: bool,
}

impl LoginArgs {
    pub(super) fn reuse(&self) -> Reuse {
        if self.force {
            Reuse::Discard
        } else {
            Reuse::Verify
        }
    }
}
