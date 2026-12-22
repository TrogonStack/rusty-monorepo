use rustc_session::Session;

#[derive(Clone, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct PolicyConfig {
    profile: Profile,
    semconv_crates: Vec<String>,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            profile: Profile::default(),
            semconv_crates: vec!["trogon_semconv".to_owned()],
        }
    }
}

#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Profile {
    #[default]
    Trogon,
    /// Keep generated telemetry policy while leaving Trogon-specific adapter
    /// rules disabled.
    Telemetry,
    Portable,
}

impl PolicyConfig {
    pub(crate) fn load(sess: &Session) -> Self {
        match dylint_linting::config::<Self>("trogon_dylint_lints") {
            Ok(config) => config.unwrap_or_default(),
            Err(error) => {
                let detail = error
                    .to_string()
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                sess.dcx()
                    .fatal(format!("invalid trogon_dylint_lints configuration: {detail}"))
            }
        }
    }

    pub(crate) fn uses_trogon_adapters(&self) -> bool {
        matches!(self.profile, Profile::Trogon)
    }

    pub(crate) fn uses_telemetry_adapters(&self) -> bool {
        matches!(self.profile, Profile::Trogon | Profile::Telemetry)
    }

    pub(crate) fn semconv_crates(&self) -> &[String] {
        &self.semconv_crates
    }
}

#[cfg(test)]
mod tests {
    use super::PolicyConfig;

    #[test]
    fn defaults_to_trogon_semconv() {
        let config = PolicyConfig::default();

        assert_eq!(config.semconv_crates(), ["trogon_semconv"]);
        assert!(config.uses_trogon_adapters());
    }

    #[test]
    fn loads_configured_semconv_crates() {
        let config: PolicyConfig =
            serde_json::from_str(r#"{"profile":"telemetry","semconv_crates":["trogon_atlas_semconv"]}"#)
                .expect("telemetry policy configuration should deserialize");

        assert_eq!(config.semconv_crates(), ["trogon_atlas_semconv"]);
        assert!(config.uses_telemetry_adapters());
        assert!(!config.uses_trogon_adapters());
    }
}
