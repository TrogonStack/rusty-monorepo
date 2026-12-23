use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HashScope {
    #[default]
    Folder,
    SkillFile,
}

impl HashScope {
    pub fn is_folder(&self) -> bool {
        matches!(self, Self::Folder)
    }
}
