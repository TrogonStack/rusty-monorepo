use super::choice::Choice;

/// Whether installs add their files to `.gitignore`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitignoreMode {
    Auto,
    Always,
    Off,
}

impl GitignoreMode {
    pub const EXPECTED: &'static str = "'auto', 'always', true, or false";

    pub fn from_toml(value: &toml::Value) -> Option<Self> {
        match value {
            toml::Value::String(text) => match text.as_str() {
                "auto" => Some(Self::Auto),
                "always" => Some(Self::Always),
                _ => None,
            },
            toml::Value::Boolean(true) => Some(Self::Auto),
            toml::Value::Boolean(false) => Some(Self::Off),
            _ => None,
        }
    }

    /// What `config set` accepts on the command line.
    pub fn from_input(text: &str) -> Option<Self> {
        match text.to_lowercase().as_str() {
            "auto" | "true" => Some(Self::Auto),
            "always" => Some(Self::Always),
            "false" | "never" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn to_json(self) -> serde_json::Value {
        match self {
            Self::Auto => serde_json::Value::from("auto"),
            Self::Always => serde_json::Value::from("always"),
            Self::Off => serde_json::Value::Bool(false),
        }
    }

    pub fn to_edit_value(self) -> toml_edit::Value {
        match self {
            Self::Auto => "auto".into(),
            Self::Always => "always".into(),
            Self::Off => false.into(),
        }
    }
}

impl Choice for GitignoreMode {
    const ALL: &'static [Self] = &[Self::Auto, Self::Always];

    fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Always => "always",
            Self::Off => "false",
        }
    }
}
