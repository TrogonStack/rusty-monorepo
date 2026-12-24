use thiserror::Error;

use super::skill_name::SkillName;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum UpstreamConversionError {
    #[error("skill {name:?} has the source type {source_type:?}, which trg.lock does not know")]
    UnknownSourceType { name: String, source_type: String },

    #[error("skills {first:?} and {second:?} would both be installed as {folder}")]
    SameFolder {
        first: String,
        second: String,
        folder: SkillName,
    },
}
