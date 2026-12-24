#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The directories the operator has already said yes to.
///
/// Missing, unreadable and malformed all read as "nothing is trusted yet", because the
/// only thing this file can do by failing to load is ask a question again.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrustStore {
    pub(super) trusted: BTreeSet<PathBuf>,
    #[serde(skip)]
    pub(super) unsaved: bool,
}

impl TrustStore {
    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn load() -> Self {
        Self::load_from(&store_path())
    }

    pub fn trusts(&self, skill_dir: &Path) -> bool {
        self.trusted.contains(&canonical(skill_dir))
    }

    pub fn record(&mut self, skill_dir: &Path) {
        self.unsaved |= self.trusted.insert(canonical(skill_dir));
    }

    pub fn has_an_answer_nobody_wrote_down(&self) -> bool {
        self.unsaved
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)
    }
}
