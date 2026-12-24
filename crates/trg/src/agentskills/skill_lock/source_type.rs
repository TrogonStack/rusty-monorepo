use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceType {
    #[serde(rename = "github")]
    Github,
    #[serde(rename = "gitlab")]
    Gitlab,
    #[serde(rename = "git")]
    Git,
    #[serde(rename = "local")]
    Local,
    #[serde(rename = "well-known")]
    WellKnown,
    #[serde(rename = "download")]
    Download,
    #[serde(rename = "node_modules")]
    NodeModules,
}

impl SourceType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::Gitlab => "gitlab",
            Self::Git => "git",
            Self::Local => "local",
            Self::WellKnown => "well-known",
            Self::Download => "download",
            Self::NodeModules => "node_modules",
        }
    }
}

impl SourceType {
    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::Github,
            Self::Gitlab,
            Self::Git,
            Self::Local,
            Self::WellKnown,
            Self::Download,
            Self::NodeModules,
        ]
        .into_iter()
        .find(|source_type| source_type.as_str() == value)
    }
}
