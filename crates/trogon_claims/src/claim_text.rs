use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

#[derive(Clone, Debug)]
enum Storage {
    Static(&'static str),
    Shared(Arc<str>),
    #[cfg(feature = "json")]
    Quoted(Arc<str>),
}

#[derive(Clone)]
pub struct ClaimText(Storage);

impl ClaimText {
    pub(crate) const fn literal(text: &'static str) -> Self {
        Self(Storage::Static(text))
    }

    #[cfg(feature = "json")]
    pub(crate) fn from_json_string(raw: &Arc<str>) -> Option<Self> {
        if !raw.starts_with('"') || !raw.ends_with('"') || raw.len() < 2 || raw.contains('\\') {
            return None;
        }
        Some(Self(Storage::Quoted(Arc::clone(raw))))
    }

    pub fn as_str(&self) -> &str {
        match &self.0 {
            Storage::Static(text) => text,
            Storage::Shared(text) => text,
            #[cfg(feature = "json")]
            Storage::Quoted(text) => &text[1..text.len() - 1],
        }
    }

    pub fn into_string(self) -> String {
        self.as_str().to_owned()
    }
}

impl PartialEq for ClaimText {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for ClaimText {}

impl PartialOrd for ClaimText {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ClaimText {
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl Hash for ClaimText {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl From<String> for ClaimText {
    fn from(value: String) -> Self {
        Self(Storage::Shared(value.into()))
    }
}

impl From<&'static str> for ClaimText {
    fn from(value: &'static str) -> Self {
        Self::literal(value)
    }
}

impl From<Cow<'static, str>> for ClaimText {
    fn from(value: Cow<'static, str>) -> Self {
        match value {
            Cow::Borrowed(text) => Self::from(text),
            Cow::Owned(text) => Self::from(text),
        }
    }
}

impl fmt::Debug for ClaimText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ClaimText").field(&self.as_str()).finish()
    }
}

impl fmt::Display for ClaimText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
