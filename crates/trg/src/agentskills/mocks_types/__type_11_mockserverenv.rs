#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Variables written into each mock server's `env` block, so a harness that starts the
/// server with a cleared environment still hands it the trace it belongs to.
///
/// Empty unless a trace is active, which keeps the generated config byte for byte what it
/// was before tracing existed. The exporter settings that let a mock server reach the
/// collector are added only when the operator forwards telemetry, the same switch that
/// lets the harness reach it. Exporter headers and other credential-shaped variables (an
/// mTLS `CLIENT_KEY`, for instance) routinely carry secrets, so they are held apart and
/// only ever reach the owner-only config a harness is handed, never the record a report
/// keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MockServerEnv {
    pub(super) recorded: BTreeMap<String, String>,
    pub(super) credentials: BTreeMap<String, String>,
}

impl MockServerEnv {
    pub fn none() -> Self {
        Self::default()
    }

    /// The current span's trace context, plus this process's OTLP exporter settings when
    /// the operator forwards telemetry.
    pub fn from_current_trace(forwarding: TelemetryForwarding) -> Self {
        Self::from_parts(
            crate::telemetry::propagation::carrier_pairs(),
            std::env::vars(),
            forwarding,
        )
    }

    pub(super) fn from_parts(
        carrier: Vec<(String, String)>,
        process_env: impl IntoIterator<Item = (String, String)>,
        forwarding: TelemetryForwarding,
    ) -> Self {
        if carrier.is_empty() {
            return Self::none();
        }
        let mut env = Self {
            recorded: carrier.into_iter().collect(),
            credentials: BTreeMap::new(),
        };
        if forwarding == TelemetryForwarding::Off {
            return env;
        }
        let selected_items = process_env.into_iter().filter(|(key, _)| key.starts_with("OTEL_"));
        for (key, value) in selected_items {
            if is_exporter_header_var(&key) || is_secret_env_key(&key) {
                env.credentials.insert(key, value);
            } else if !key.ends_with("HEADERS") {
                env.recorded.entry(key).or_insert(value);
            }
        }
        env
    }

    pub fn is_empty(&self) -> bool {
        self.recorded.is_empty() && self.credentials.is_empty()
    }

    pub(super) fn handed(&self) -> BTreeMap<String, String> {
        let mut env = self.recorded.clone();
        env.extend(self.credentials.clone());
        env
    }
}
