/// An `owner/repo` or `owner/repo@skill` entry that exempts a source from the audit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditExclusion(String);

impl AuditExclusion {
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// An entry without a skill covers the whole repository; one with a skill
    /// covers only that skill, or every skill when it names `*`.
    pub fn covers(&self, owner_repo: &str, skill: Option<&str>) -> bool {
        let entry = self.0.to_lowercase();
        let repo = owner_repo.trim().to_lowercase();
        match entry.split_once('@') {
            None => entry == repo,
            Some((entry_repo, entry_skill)) => {
                entry_repo == repo
                    && skill.is_some_and(|skill| entry_skill == "*" || entry_skill == skill.trim().to_lowercase())
            }
        }
    }
}
