#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Default)]
pub struct ThresholdConfig {
    pub min_pass_rate: Option<f64>,
    pub min_case_score: Option<f64>,
    pub max_tokens: Option<u64>,
    pub max_input_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub max_duration_ms: Option<u64>,
    pub baseline: Option<PathBuf>,
}
