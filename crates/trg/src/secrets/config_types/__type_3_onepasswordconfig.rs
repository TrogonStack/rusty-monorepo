#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct OnePasswordConfig {
    /// Which signed-in `op` account this backend reads from.
    ///
    /// Required, because a vault name is unique only within an account and
    /// `op`'s own default is machine-local state rather than something this
    /// config says. See the module docs on [`super::super::onepassword`].
    pub account: OpAccount,
}
