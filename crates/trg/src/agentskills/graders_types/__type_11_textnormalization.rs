#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether a text grader compares text as the run wrote it, or folded first.
///
/// Folding is the default because a model that writes `2.1.0-M1` with a
/// non-breaking hyphen, or quotes a phrase in curly quotes, has still written
/// what the case asked for, and a check that fails on the typography reports
/// the font rather than the skill. Folding applies NFKC, then maps the hyphen
/// and dash variants to `-` and the curly quotes to their ASCII forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, JsonSchema)]
#[schemars(schema_with = "text_normalization_schema")]
pub enum TextNormalization {
    #[default]
    Folded,
    Exact,
}

impl TextNormalization {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// For substring search, where a line break the model wrapped a phrase at is
    /// no different from the space the case wrote, so whitespace runs collapse.
    pub fn for_search<'a>(self, text: &'a str) -> Cow<'a, str> {
        match self {
            Self::Exact => Cow::Borrowed(text),
            Self::Folded => {
                let mut folded = String::with_capacity(text.len());
                let mut in_whitespace = false;
                for c in fold_characters(text) {
                    if c.is_whitespace() {
                        if !in_whitespace {
                            folded.push(' ');
                        }
                        in_whitespace = true;
                    } else {
                        folded.push(c);
                        in_whitespace = false;
                    }
                }
                unchanged_or_owned(text, folded)
            }
        }
    }

    /// What a `contains` or `identifier` grader should compare with, given the
    /// text it looks for. A needle that itself carries a character folding would
    /// rewrite, such as an em dash, is asking about that character, so folding
    /// both sides would turn "must not contain an em dash" into "must not
    /// contain a hyphen". Such a needle is matched exactly.
    pub fn for_needle(self, needle: &str) -> Self {
        match self {
            Self::Folded if !fold_characters(needle).eq(needle.chars()) => Self::Exact,
            other => other,
        }
    }

    /// For regex, where a pattern may anchor on line breaks, so whitespace is
    /// left as written.
    pub fn for_pattern<'a>(self, text: &'a str) -> Cow<'a, str> {
        match self {
            Self::Exact => Cow::Borrowed(text),
            Self::Folded => unchanged_or_owned(text, fold_characters(text).collect()),
        }
    }
}

impl Serialize for TextNormalization {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_bool(matches!(self, Self::Folded))
    }
}

impl<'de> Deserialize<'de> for TextNormalization {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        Ok(match bool::deserialize(deserializer)? {
            true => Self::Folded,
            false => Self::Exact,
        })
    }
}
