mod constants;
use constants::{MAX_NAME_LEN, UNNAMED};
use std::fmt;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// The folder name a skill is installed under, and the key of its lock entry.
///
/// Only [`SkillName::sanitize`] produces one, so a name read from a lock file cannot
/// traverse out of the skills directory.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct SkillName(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a sanitized skill name; the folder name would be {1:?}")]
pub struct SkillNameError(String, String);

impl SkillName {
    pub fn sanitize(raw: &str) -> Self {
        let normalized: String = raw.to_lowercase().nfc().collect();
        let replaced = non_name_run().replace_all(&normalized, "-");
        let ascii = trim_dots_and_hyphens(&replaced);
        if ascii.bytes().any(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
            return Self(truncate_ascii(ascii));
        }
        let unicode = sanitize_non_ascii(&normalized);
        if !unicode.is_empty() {
            return Self(unicode);
        }
        let fallback = truncate_ascii(ascii);
        Self(if fallback.is_empty() {
            UNNAMED.to_string()
        } else {
            fallback
        })
    }

    pub fn parse(name: &str) -> Result<Self, SkillNameError> {
        let sanitized = Self::sanitize(name);
        if sanitized.0 == name {
            Ok(sanitized)
        } else {
            Err(SkillNameError(name.to_string(), sanitized.0))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SkillName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SkillName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

fn non_name_run() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^a-z0-9._]+").expect("static pattern compiles"))
}

fn non_letter_run() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^\p{L}\p{M}\p{N}]+").expect("static pattern compiles"))
}

fn leading_marks() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(^|-)[\p{M}-]+").expect("static pattern compiles"))
}

fn trim_dots_and_hyphens(value: &str) -> &str {
    value.trim_matches(|c| c == '.' || c == '-')
}

fn truncate_ascii(value: &str) -> String {
    value.chars().take(MAX_NAME_LEN).collect()
}

fn sanitize_non_ascii(normalized: &str) -> String {
    let hyphenated = non_letter_run().replace_all(normalized, "-");
    let cleaned = leading_marks().replace_all(&hyphenated, "$1");
    let mut result = String::new();
    let mut bytes = 0;
    for grapheme in cleaned.graphemes(true) {
        bytes += grapheme.len();
        if bytes > MAX_NAME_LEN {
            break;
        }
        result.push_str(grapheme);
    }
    result.trim_end_matches('-').to_string()
}

#[cfg(test)]
#[path = "skill_name_tests.rs"]
mod tests;
