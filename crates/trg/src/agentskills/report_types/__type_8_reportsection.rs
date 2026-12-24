#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReportSection {
    pub id: String,
    pub generated_at: String,
    pub iteration: u32,
    pub producer: ProducerSection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner_binary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner_version: Option<String>,
    /// Deliberately does not track `EnvironmentPolicy::default()`. This field was added
    /// after the fact, `scrubbed` was the behaviour at the time, and reading a bundle that
    /// recorded no policy as the strongest one would claim an isolation guarantee the run
    /// never had.
    #[serde(default = "environment_before_it_was_recorded")]
    pub environment: EnvironmentPolicy,
    #[serde(default)]
    pub permission: PermissionOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_tools: Option<ToolGrant>,
    /// Whether each run's harness was handed what it needs to export its own telemetry,
    /// which lets a run reach a collector its environment policy alone would not.
    #[serde(default, skip_serializing_if = "forwarding_is_off")]
    pub telemetry_forwarding: TelemetryForwarding,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ci: Option<CiSection>,
    /// The suite span of the pass that produced this report. Absent when tracing was off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<SpanReference>,
}

impl ReportSection {
    pub fn span_reference(&self) -> Option<&SpanReference> {
        self.trace.as_ref()
    }
}
