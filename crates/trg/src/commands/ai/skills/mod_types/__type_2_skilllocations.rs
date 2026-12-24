#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Skills named by `--skill-dir` and `--skill-file`, in command-line order.
pub struct SkillLocations {
    pub(super) ordered: Vec<PathBuf>,
}

impl SkillLocations {
    pub fn new(ordered: Vec<PathBuf>) -> Self {
        Self { ordered }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Path> {
        self.ordered.iter().map(PathBuf::as_path)
    }
}

impl FromArgMatches for SkillLocations {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        let mut indexed: Vec<(usize, PathBuf)> = Vec::new();
        for id in ["skill_dir", "skill_file"] {
            if let (Some(indices), Some(values)) = (matches.indices_of(id), matches.get_many::<PathBuf>(id)) {
                indexed.extend(indices.zip(values.cloned()));
            }
        }
        indexed.sort_by_key(|(index, _)| *index);
        Ok(Self::new(indexed.into_iter().map(|(_, path)| path).collect()))
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

impl Args for SkillLocations {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        SkillLocationFlags::augment_args(cmd)
    }

    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        SkillLocationFlags::augment_args_for_update(cmd)
    }

    fn group_id() -> Option<clap::Id> {
        SkillLocationFlags::group_id()
    }
}
