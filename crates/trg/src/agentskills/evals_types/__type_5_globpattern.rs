#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A path relative to the skill directory that may use glob wildcards.
///
/// The supported dialect is deliberately small: `*` matches within one path
/// segment, `**` matches across segments (including zero of them), and `?`
/// matches a single character other than `/`. Character classes and brace
/// alternation (`[`, `]`, `{`, `}`) are rejected outright rather than given a
/// meaning the eval author did not ask for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, JsonSchema)]
pub struct GlobPattern(pub(super) String);

impl GlobPattern {
    pub fn parse(value: impl Into<String>) -> std::result::Result<Self, String> {
        let value = value.into();
        validate_relative_path("pattern", &value)?;
        if let Some(c) = value.chars().find(|c| matches!(c, '[' | ']' | '{' | '}' | '\\')) {
            return Err(format!(
                "pattern '{value}' must not contain '{c}': only *, **, and ? are supported"
            ));
        }
        let normalized = normalize_glob(&value);
        if normalized.is_empty() {
            return Err(format!("pattern '{value}' names no path"));
        }
        Ok(GlobPattern(normalized))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// True when the pattern names an exact path with no wildcard.
    pub fn is_literal(&self) -> bool {
        !self.0.contains(['*', '?'])
    }

    pub fn as_literal_path(&self) -> Option<&Path> {
        self.is_literal().then(|| Path::new(self.0.as_str()))
    }

    /// The same pattern as it reads from inside the output directory.
    ///
    /// `outputs/` is a spelling of that directory, not a path segment that is
    /// always there to walk into: grading resolves the output tree beside the
    /// workspace in one run layout and inside it in another, so a pattern naming
    /// `outputs/` matches nothing at all in the first. Dropping the prefix before
    /// matching against the output tree makes the pattern answer the same way in
    /// both, which is how a literal `outputs/...` path is already resolved.
    pub fn within_outputs(&self) -> Self {
        match self.0.strip_prefix("outputs/") {
            Some(rest) if !rest.is_empty() => Self(rest.to_string()),
            _ => self.clone(),
        }
    }

    /// Compiles the glob into a regex anchored to a full match against a
    /// `/`-separated relative path.
    pub fn compile(&self) -> Regex {
        Regex::new(&format!("^{}$", glob_to_regex_source(&self.0))).expect("glob was validated at construction")
    }
}

impl AsRef<Path> for GlobPattern {
    fn as_ref(&self) -> &Path {
        Path::new(&self.0)
    }
}

impl fmt::Display for GlobPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for GlobPattern {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(value).map_err(de::Error::custom)
    }
}
