#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A case the suite declared, with the split it belongs to.
///
/// A run narrowed by `--split train` never produces a run for a `test`-split case it
/// excludes, so this is the only record of that case's split a later reader (drift
/// detection, the held-out section) can consult without re-reading the suite off disk,
/// which may no longer have the case at all.
///
/// `split` is `None` when reading a `report.json` an older build wrote as a bare list of
/// case ids, before a declared case recorded its split at all. Such a case must never be
/// counted as train or test: guessing wrong here is indistinguishable from a real answer,
/// so callers that need to know whether a case is safe to reveal treat an unknown split the
/// same as a test split, and callers that count test cases do not count it as one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DeclaredEvalCase {
    pub id: String,
    pub split: Option<EvalSplit>,
}

impl<'de> Deserialize<'de> for DeclaredEvalCase {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            LegacyId(String),
            Current {
                id: String,
                #[serde(default)]
                split: Option<EvalSplit>,
            },
        }

        Ok(match Repr::deserialize(deserializer)? {
            Repr::LegacyId(id) => DeclaredEvalCase { id, split: None },
            Repr::Current { id, split } => DeclaredEvalCase { id, split },
        })
    }
}
