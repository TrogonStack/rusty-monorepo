#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How one entry of a harness config home is carried into an isolated run.
///
/// A file that is credentials and nothing else can be handed over whole. A harness that
/// keeps its login in the same file as its settings cannot: permissions, approval mode,
/// and model selection live there too, and those are exactly what an isolated run is
/// supposed to hold still, so only the members that carry the login are copied across.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum AuthEntry {
    Whole(&'static str),
    Reduced {
        file: &'static str,
        keep: &'static [&'static str],
    },
}

impl AuthEntry {
    pub(super) fn file(self) -> &'static str {
        match self {
            Self::Whole(file) | Self::Reduced { file, .. } => file,
        }
    }

    /// Anything unrecognized is left behind rather than carried across, so a harness that
    /// moves its login somewhere else fails to authenticate instead of quietly handing the
    /// run the operator's settings again.
    pub(super) fn carry(self, source: &Path, destination: &Path) -> std::io::Result<()> {
        match self {
            Self::Whole(_) => std::os::unix::fs::symlink(source, destination),
            Self::Reduced { keep, .. } => {
                let Ok(serde_json::Value::Object(members)) =
                    serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(source)?)
                else {
                    return Ok(());
                };
                let kept: serde_json::Map<String, serde_json::Value> = keep
                    .iter()
                    .filter_map(|name| members.get_key_value(*name))
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect();
                std::fs::write(destination, serde_json::Value::Object(kept).to_string())
            }
        }
    }
}
