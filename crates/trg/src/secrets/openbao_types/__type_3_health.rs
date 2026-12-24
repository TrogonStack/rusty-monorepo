#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The part of `sys/health` this crate reads.
///
/// The three flags are required, unlike the version metadata elsewhere, because
/// they are what makes a body a health report at all. Defaulting them lets any
/// JSON object parse as one, so an `addr` pointed at something that is not
/// OpenBao reads back as an OpenBao that was never initialized, and the report
/// then tells the operator to initialize whatever is actually listening there.
/// `version` only decorates the summary, so a deployment that omits it is still
/// worth reporting on.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Health {
    pub initialized: bool,
    pub sealed: bool,
    pub standby: bool,
    #[serde(default)]
    pub version: String,
}

impl Health {
    /// One line an operator can read, in the order that matters: an
    /// uninitialized or sealed instance cannot serve anything, and a standby
    /// serves only after forwarding.
    pub fn summary(&self) -> String {
        let state = if !self.initialized {
            "uninitialized"
        } else if self.sealed {
            "sealed"
        } else if self.standby {
            "unsealed, standby"
        } else {
            "unsealed, active"
        };

        if self.version.is_empty() {
            state.to_string()
        } else {
            format!("{state} (OpenBao {})", self.version)
        }
    }

    /// Whether the instance can serve a request right now.
    pub fn is_serving(&self) -> bool {
        self.initialized && !self.sealed
    }
}
