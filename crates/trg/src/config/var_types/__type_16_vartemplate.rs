#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A value declaration for `url` or a header.
///
/// Accepts either a single `Segment` (a TOML string or a `{ var = "name" }` table) or
/// an array of segments to be concatenated in order. Inline `{ env = "..." }` is not
/// accepted here — declare it in `vars` first and reference it by name.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum VarTemplate {
    Segments(Vec<Segment>),
    Single(Segment),
}

impl VarTemplate {
    /// The template as written, each reference shown as `${name}`. Nothing is
    /// looked up, so no value from `vars` or a secrets backend can appear in it.
    pub fn unexpanded(&self) -> String {
        let piece = |segment: &Segment| match segment {
            Segment::Literal(text) => text.clone(),
            Segment::Ref(VarRef { var }) => format!("${{{var}}}"),
        };
        match self {
            VarTemplate::Single(segment) => piece(segment),
            VarTemplate::Segments(segments) => segments.iter().map(piece).collect(),
        }
    }

    pub fn resolve(&self, vars: &HashMap<String, String>) -> Result<String, VarResolveError> {
        match self {
            VarTemplate::Single(s) => s.resolve(vars),
            VarTemplate::Segments(segs) => {
                let mut out = String::new();
                for s in segs {
                    out.push_str(&s.resolve(vars)?);
                }
                Ok(out)
            }
        }
    }
}
