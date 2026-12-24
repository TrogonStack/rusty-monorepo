use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallMode {
    Copy,
}

impl InstallMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Copy => "copy",
        }
    }
}
