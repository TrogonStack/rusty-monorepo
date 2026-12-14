use std::sync::Arc;

use crate::claim_text::ClaimText;
use crate::raw_scan::array_elements;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawKind {
    Null,
    Bool,
    Number,
    String,
    Array,
    Object,
}

#[derive(Clone, Debug)]
enum Prepared {
    Escaped(ClaimText),
    Array(Arc<[RawJson]>),
    Raw,
}

#[derive(Clone, Debug)]
pub struct RawJson {
    raw: Arc<str>,
    prepared: Prepared,
}

impl PartialEq for RawJson {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl Eq for RawJson {}

impl RawJson {
    pub(crate) fn from_validated(text: &str) -> Self {
        let mut value = Self::element(text);
        // Projection flattens one level. Leave deeper arrays opaque until requested.
        if let Some(elements) = array_elements(text) {
            value.prepared = Prepared::Array(elements.into_iter().map(Self::element).collect());
        }
        value
    }

    fn element(text: &str) -> Self {
        let prepared = if text.starts_with('"') && text.contains('\\') {
            serde_json::from_str::<String>(text)
                .map(|decoded| Prepared::Escaped(ClaimText::from(decoded)))
                .unwrap_or(Prepared::Raw)
        } else {
            Prepared::Raw
        };
        Self {
            raw: text.into(),
            prepared,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }

    pub fn kind(&self) -> RawKind {
        match self.raw.as_bytes().first() {
            Some(b'"') => RawKind::String,
            Some(b'{') => RawKind::Object,
            Some(b'[') => RawKind::Array,
            Some(b't' | b'f') => RawKind::Bool,
            Some(b'n') => RawKind::Null,
            _ => RawKind::Number,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match &*self.raw {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    pub(crate) fn claim_text(&self) -> Option<ClaimText> {
        match &self.prepared {
            Prepared::Escaped(text) => Some(text.clone()),
            _ => ClaimText::from_json_string(&self.raw),
        }
    }

    pub fn as_string(&self) -> Option<String> {
        self.claim_text().map(ClaimText::into_string)
    }

    pub fn number_text(&self) -> Option<&str> {
        (self.kind() == RawKind::Number).then_some(&*self.raw)
    }

    pub(crate) fn projected_elements(&self) -> Option<&[RawJson]> {
        match &self.prepared {
            Prepared::Array(elements) => Some(elements),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<Vec<RawJson>> {
        if let Some(elements) = self.projected_elements() {
            return Some(elements.to_vec());
        }
        if self.kind() != RawKind::Array {
            return None;
        }
        array_elements(&self.raw).map(|elements| elements.into_iter().map(Self::from_validated).collect())
    }
}
