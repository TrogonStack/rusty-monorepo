#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Args)]
pub struct SignArgs {
    /// The `ssh-keygen` arguments, passed through as given
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, value_name = "SSH_KEYGEN_ARGS")]
    pub args: Vec<OsString>,
}
