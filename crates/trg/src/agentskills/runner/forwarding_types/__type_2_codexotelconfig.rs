#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The `[otel]` table a codex run is given, rendered from the same standard `OTEL_*`
/// variables `trg` itself reads.
#[derive(Debug, Clone, PartialEq)]
pub struct CodexOtelConfig {
    pub(super) rendered: String,
    pub(super) exports_traces: bool,
}

impl CodexOtelConfig {
    /// `None` when the host configures no OTLP endpoint for any signal, so a run is
    /// never handed an `[otel]` table that points nowhere.
    pub fn render(host: &BTreeMap<String, String>, content: ContentCapture) -> Option<Self> {
        let section = CodexOtelSection {
            log_user_prompt: (content != ContentCapture::NoContent).then_some(true),
            exporter: OtlpSignal::Logs.codex_exporter(host),
            trace_exporter: OtlpSignal::Traces.codex_exporter(host),
            metrics_exporter: OtlpSignal::Metrics.codex_exporter(host),
        };
        if section.exporter.is_none() && section.trace_exporter.is_none() && section.metrics_exporter.is_none() {
            return None;
        }
        let exports_traces = section.trace_exporter.is_some();
        toml::to_string(&CodexOtelDocument { otel: section })
            .ok()
            .map(|rendered| Self {
                rendered,
                exports_traces,
            })
    }

    pub fn as_str(&self) -> &str {
        &self.rendered
    }

    /// Whether codex will export spans of its own once given this table.
    pub fn exports_traces(&self) -> bool {
        self.exports_traces
    }
}
