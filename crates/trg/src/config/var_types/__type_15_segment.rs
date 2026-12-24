#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One piece of a `VarTemplate`: a literal string or a `{ var = "name" }` reference.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Segment {
    Literal(String),
    Ref(VarRef),
}

impl Segment {
    pub fn resolve(&self, vars: &HashMap<String, String>) -> Result<String, VarResolveError> {
        match self {
            Segment::Literal(s) => Ok(s.clone()),
            Segment::Ref(VarRef { var }) => vars
                .get(var)
                .cloned()
                .ok_or_else(|| VarResolveError::UndefinedVar(var.clone())),
        }
    }
}
