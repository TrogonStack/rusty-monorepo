#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The part of a suite one run covers.
///
/// Each dimension narrows the selection, so `--case analyze-* --tag smoke` covers the
/// cases named `analyze-*` that are also tagged `smoke`. Within a dimension the values
/// are alternatives, so two `--tag` flags cover a case carrying either one.
#[derive(Debug, Clone, Default)]
pub enum CaseSelection {
    #[default]
    WholeSuite,
    Narrowed {
        patterns: Vec<CasePattern>,
        tags: Vec<CaseTag>,
        split: Option<EvalSplit>,
    },
}

impl CaseSelection {
    pub fn parse(patterns: &[String], tags: &[String], split: Option<EvalSplit>) -> Result<Self> {
        if patterns.is_empty() && tags.is_empty() && split.is_none() {
            return Ok(Self::WholeSuite);
        }
        Ok(Self::Narrowed {
            patterns: patterns.iter().map(|p| CasePattern::parse(p)).collect::<Result<_>>()?,
            tags: tags.iter().map(|t| CaseTag::parse(t)).collect::<Result<_>>()?,
            split,
        })
    }

    pub fn covers(&self, case: &EvalCase) -> bool {
        let Self::Narrowed { patterns, tags, split } = self else {
            return true;
        };
        let named = patterns.is_empty() || patterns.iter().any(|pattern| pattern.matches(case.id.as_str()));
        let tagged = tags.is_empty() || tags.iter().any(|tag| tag.carried_by(case));
        let split_matches = split.is_none_or(|split| split == case.split);
        named && tagged && split_matches
    }

    /// Narrow a suite's cases, refusing a selection that covers none of them.
    ///
    /// An eval run that covers nothing exits successfully with an empty report, which
    /// reads as a suite that found no problems. A mistyped pattern has to say so instead.
    pub fn apply(&self, cases: Vec<EvalCase>) -> Result<Vec<EvalCase>> {
        let Self::Narrowed { .. } = self else {
            return Ok(cases);
        };
        let of = cases.len();
        let covered: Vec<EvalCase> = cases.into_iter().filter(|case| self.covers(case)).collect();
        if covered.is_empty() {
            return Err(selection_error(
                "case",
                format!(
                    "{} matches none of the {of} cases in the suite",
                    self.describe_narrowing()
                ),
            ));
        }
        Ok(covered)
    }

    /// What a report records about a run that covered part of its suite.
    ///
    /// `declared` names the suite the selection was taken from, not just its size,
    /// because a later reader comparing two reports has to tell a case the suite lost
    /// from one this run merely did not select. Each declared case carries its split so a
    /// reader can tell a held-out case that was never selected from one the suite lost,
    /// without having to fall back to the runs a narrowed selection never produced.
    ///
    /// A selection that ends up covering every case the suite declares covered the whole
    /// suite, however it was written, so there is no narrowing to report: the field is
    /// what tells a narrowed report from a full one, and one present on a full run says a
    /// narrowing happened that did not.
    pub fn record(&self, covered: usize, declared: Vec<DeclaredEvalCase>) -> Option<CaseSelectionRecord> {
        let Self::Narrowed { patterns, tags, split } = self else {
            return None;
        };
        if covered == declared.len() {
            return None;
        }
        Some(CaseSelectionRecord {
            cases: patterns.iter().map(|pattern| pattern.as_str().to_string()).collect(),
            tags: tags.iter().map(|tag| tag.as_str().to_string()).collect(),
            split: *split,
            covered,
            declared,
        })
    }

    pub(super) fn describe_narrowing(&self) -> String {
        let Self::Narrowed { patterns, tags, split } = self else {
            return "the whole suite".to_string();
        };
        let mut parts = Vec::new();
        if !patterns.is_empty() {
            parts.push(format!(
                "--case {}",
                patterns
                    .iter()
                    .map(CasePattern::as_str)
                    .collect::<Vec<_>>()
                    .join(", --case ")
            ));
        }
        if !tags.is_empty() {
            parts.push(format!(
                "--tag {}",
                tags.iter().map(CaseTag::as_str).collect::<Vec<_>>().join(", --tag ")
            ));
        }
        if let Some(split) = split {
            parts.push(format!("--split {}", split.as_str()));
        }
        parts.join(" with ")
    }
}
