#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What `?attribute=` asks `op read` for in place of the field's value, across
/// the attributes 1Password documents for fields and for file attachments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpAttribute {
    Type,
    Value,
    Id,
    Purpose,
    Otp,
    Content,
    Size,
    Name,
}

impl OpAttribute {
    pub(super) fn parse(raw: &str) -> Option<Self> {
        Some(match raw {
            "type" => Self::Type,
            "value" => Self::Value,
            "id" => Self::Id,
            "purpose" => Self::Purpose,
            "otp" => Self::Otp,
            "content" => Self::Content,
            "size" => Self::Size,
            "name" => Self::Name,
            _ => return None,
        })
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Value => "value",
            Self::Id => "id",
            Self::Purpose => "purpose",
            Self::Otp => "otp",
            Self::Content => "content",
            Self::Size => "size",
            Self::Name => "name",
        }
    }
}
