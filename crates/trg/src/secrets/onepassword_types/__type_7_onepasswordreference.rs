#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A 1Password secret reference:
/// `op://<vault>/<item>[/<section>]/<field>[?<query>]`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OnePasswordReference {
    pub(super) item: OnePasswordItem,
    pub(super) section: Option<OpSegment>,
    pub(super) field: OpSegment,
    pub(super) query: Option<OpQuery>,
}

impl OnePasswordReference {
    pub const SCHEME: &'static str = "op://";

    pub fn parse(raw: &str) -> Result<Self, OpReferenceError> {
        let rest = raw
            .strip_prefix(Self::SCHEME)
            .ok_or_else(|| OpReferenceError::Scheme(raw.to_string()))?;

        let (rest, query) = match rest.split_once('?') {
            None => (rest, None),
            Some((rest, query)) => {
                let parsed = OpQuery::parse(query).ok_or_else(|| OpReferenceError::Query {
                    reference: raw.to_string(),
                    query: query.to_string(),
                })?;
                (rest, Some(parsed))
            }
        };

        let segments: Vec<&str> = rest.split('/').collect();
        let (vault, title, section, field) = match segments.as_slice() {
            [vault, title, field] => (*vault, *title, None, *field),
            [vault, title, section, field] => (*vault, *title, Some(*section), *field),
            _ => return Err(OpReferenceError::Shape(raw.to_string())),
        };

        let section = match section {
            None => None,
            Some(section) => Some(OpSegment::parse(section, raw)?),
        };

        Ok(Self {
            item: OnePasswordItem::new(
                OpSegment::parse_argv(vault, raw, OpReferencePart::Vault)?,
                OpSegment::parse_argv(title, raw, OpReferencePart::Item)?,
            ),
            section,
            field: OpSegment::parse(field, raw)?,
            query,
        })
    }

    pub fn item(&self) -> &OnePasswordItem {
        &self.item
    }

    pub fn vault(&self) -> &OpSegment {
        self.item.vault()
    }

    pub fn title(&self) -> &OpSegment {
        self.item.title()
    }

    pub fn section(&self) -> Option<&OpSegment> {
        self.section.as_ref()
    }

    pub fn field(&self) -> &OpSegment {
        &self.field
    }

    /// Set when the value is derived at read time, which only `op read` can
    /// answer: `op item get` returns the stored fields and nothing derived.
    pub fn query(&self) -> Option<&OpQuery> {
        self.query.as_ref()
    }
}

impl fmt::Display for OnePasswordReference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", Self::SCHEME, self.item)?;
        if let Some(section) = &self.section {
            write!(f, "/{section}")?;
        }
        write!(f, "/{}", self.field)?;
        if let Some(query) = &self.query {
            write!(f, "?{query}")?;
        }
        Ok(())
    }
}
