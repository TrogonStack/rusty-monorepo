#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GradeTarget {
    #[default]
    FinalText,
    Transcript,
    AnyOutput,
    File(RelativeSkillPath),
    /// The set of files the run created under `outputs/`, one per line. Backed by
    /// the same index the report itself is built from, so "the agent created a
    /// file called X" is checkable without walking the directory a second time.
    CreatedFiles,
    /// The contents of every file under `outputs/` whose path matches a glob, in
    /// path order and each labelled with the path it came from.
    ///
    /// This narrows `any_output`, it does not widen it: the same tree, restricted
    /// to the files the pattern names. A pattern that matches nothing is a target
    /// that is missing rather than one that is empty.
    Files(GlobPattern),
    /// Every call the run made against its MCP mocks, rendered one per line as
    /// `<server>.<tool> <input>`, the input as compact JSON with object keys in
    /// sorted order. The `expect` violations the mock server also logs are left
    /// out, since a run already reports each one as its own failing assertion.
    ///
    /// This is the only target that grades the request rather than the answer: the
    /// other targets all describe what the agent produced, and this one describes
    /// what it asked for. A run that hosted mocks and called none of them is an
    /// empty target, so `negate` still means what it says; a run that hosted no
    /// mock server at all cannot answer the question either way.
    MockCalls,
}

impl fmt::Display for GradeTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FinalText => f.write_str("final text"),
            Self::Transcript => f.write_str("transcript"),
            Self::AnyOutput => f.write_str("any output file"),
            Self::File(path) => write!(f, "file '{path}'"),
            Self::CreatedFiles => f.write_str("created files"),
            Self::Files(pattern) => write!(f, "output files matching '{pattern}'"),
            Self::MockCalls => f.write_str("mock calls"),
        }
    }
}
