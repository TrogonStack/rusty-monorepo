#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A pattern a case's id is matched against, in full.
///
/// A glob rather than a regular expression, because that is what a case id looks like:
/// `analyze-*` is what an operator reaches for, and a partial match would make
/// `analyze-sales` select `analyze-sales-by-region` too.
#[derive(Debug, Clone)]
pub struct CasePattern {
    pub(super) source: String,
    pub(super) matcher: Regex,
}

impl CasePattern {
    pub fn parse(source: &str) -> Result<Self> {
        let source = source.trim();
        if source.is_empty() {
            return Err(selection_error("case", "a case pattern cannot be empty"));
        }
        let mut expression = String::from("^");
        for character in source.chars() {
            match character {
                '*' => expression.push_str(".*"),
                '?' => expression.push('.'),
                literal => expression.push_str(&regex::escape(literal.encode_utf8(&mut [0u8; 4]))),
            }
        }
        expression.push('$');
        let matcher = Regex::new(&expression)
            .map_err(|error| selection_error("case", format!("pattern '{source}' is not usable: {error}")))?;
        Ok(Self {
            source: source.to_string(),
            matcher,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.source
    }

    pub(super) fn matches(&self, case_id: &str) -> bool {
        self.matcher.is_match(case_id)
    }
}
