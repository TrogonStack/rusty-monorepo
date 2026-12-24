#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The one query parameter a reference may carry. 1Password documents no
/// combination of them, so a second parameter is refused rather than guessed
/// at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpQuery {
    Attribute {
        key: OpAttributeKey,
        attribute: OpAttribute,
    },
    SshFormatOpenssh,
}

impl OpQuery {
    pub(super) fn parse(raw: &str) -> Option<Self> {
        let (key, value) = raw.split_once('=')?;
        match key {
            "attribute" | "attr" => Some(Self::Attribute {
                key: if key == "attr" {
                    OpAttributeKey::Attr
                } else {
                    OpAttributeKey::Attribute
                },
                attribute: OpAttribute::parse(value)?,
            }),
            "ssh-format" if value == "openssh" => Some(Self::SshFormatOpenssh),
            _ => None,
        }
    }
}

impl fmt::Display for OpQuery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Attribute { key, attribute } => write!(f, "{}={}", key.as_str(), attribute.as_str()),
            Self::SshFormatOpenssh => f.write_str("ssh-format=openssh"),
        }
    }
}
