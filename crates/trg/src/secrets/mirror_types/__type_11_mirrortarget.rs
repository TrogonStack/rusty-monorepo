#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One place a mirror writes, already checked to be one `trg` can write to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MirrorTarget {
    Value(ValueTarget),
    Secret(SecretTarget),
    Transit(TransitTarget),
}

impl MirrorTarget {
    pub fn backend(&self) -> &str {
        match self {
            Self::Value(t) => t.var.backend(),
            Self::Secret(t) => t.var.backend(),
            Self::Transit(t) => &t.backend,
        }
    }

    /// The address, for machine-readable output.
    pub fn address(&self) -> String {
        match self {
            Self::Value(t) => t.var.to_string(),
            Self::Secret(t) => t.var.to_string(),
            Self::Transit(t) => format!(
                "Transit key `{}` (mount `{}`) from backend `{}`",
                t.key.as_str(),
                t.mount.as_str(),
                t.backend
            ),
        }
    }

    /// `<path>#<key> (<backend>)`, for a line of output that already says
    /// which mirror it is about.
    pub fn describe(&self) -> String {
        match self {
            Self::Value(t) => format!("{}#{} ({})", t.path, t.key, t.var.backend()),
            Self::Secret(t) => format!("{} ({})", t.secret, t.var.backend()),
            Self::Transit(t) => format!("{}/keys/{} ({})", t.mount.as_str(), t.key.as_str(), t.backend),
        }
    }
}
