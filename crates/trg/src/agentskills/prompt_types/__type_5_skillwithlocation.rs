#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

pub struct SkillWithLocation {
    pub properties: SkillProperties,
    pub location: Option<String>,
}
