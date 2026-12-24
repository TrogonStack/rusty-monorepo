#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq)]
pub struct ImprovementBundleOutput {
    pub output_dir: PathBuf,
    pub markdown_path: PathBuf,
    pub json_path: PathBuf,
    pub document: ImprovementBundleDocument,
}
