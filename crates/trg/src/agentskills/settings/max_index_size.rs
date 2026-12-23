use super::constants::{DEFAULT_MAX_INDEX_SIZE, MAX_INDEX_BYTES};

/// The largest well-known skills index a fetch accepts, kept in the spelling
/// it was written in so `get` shows what was set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaxIndexSize {
    spelling: Spelling,
    bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Spelling {
    Integer(i64),
    Text(String),
}

impl MaxIndexSize {
    pub const EXPECTED: &'static str = "a positive byte size up to 64MiB (e.g. 8MiB, 512KiB, or 2097152)";

    pub fn from_toml(value: &toml::Value) -> Option<Self> {
        match value {
            toml::Value::Integer(number) => Self::from_integer(*number),
            toml::Value::String(text) => Self::from_text(text),
            _ => None,
        }
    }

    /// What `config set` accepts: digits alone are bytes, stored as a number.
    pub fn from_input(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit()) {
            return trimmed.parse().ok().and_then(Self::from_integer);
        }
        Self::from_text(trimmed)
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn to_json(&self) -> serde_json::Value {
        match &self.spelling {
            Spelling::Integer(number) => serde_json::Value::from(*number),
            Spelling::Text(text) => serde_json::Value::from(text.as_str()),
        }
    }

    pub fn to_edit_value(&self) -> toml_edit::Value {
        match &self.spelling {
            Spelling::Integer(number) => (*number).into(),
            Spelling::Text(text) => text.as_str().into(),
        }
    }

    fn from_integer(number: i64) -> Option<Self> {
        let bytes = u64::try_from(number)
            .ok()
            .filter(|bytes| (1..=MAX_INDEX_BYTES).contains(bytes))?;
        Some(Self {
            spelling: Spelling::Integer(number),
            bytes,
        })
    }

    fn from_text(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        let bytes = parse_bytes(trimmed)?;
        Some(Self {
            spelling: Spelling::Text(trimmed.to_string()),
            bytes,
        })
    }
}

impl Default for MaxIndexSize {
    fn default() -> Self {
        Self::from_text(DEFAULT_MAX_INDEX_SIZE).unwrap_or(Self {
            spelling: Spelling::Integer(1_048_576),
            bytes: 1_048_576,
        })
    }
}

fn multiplier(unit: &str) -> Option<u64> {
    Some(match unit {
        "" | "b" => 1,
        "kb" => 1_000,
        "kib" => 1_024,
        "mb" => 1_000_000,
        "mib" => 1_048_576,
        "gb" => 1_000_000_000,
        "gib" => 1_073_741_824,
        _ => return None,
    })
}

fn parse_bytes(text: &str) -> Option<u64> {
    let digits_end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    if digits_end == 0 {
        return None;
    }
    let mut number_end = digits_end;
    let mut fractional = false;
    if text[digits_end..].starts_with('.') {
        let after = &text[digits_end + 1..];
        let fraction_len = after.find(|c: char| !c.is_ascii_digit()).unwrap_or(after.len());
        if fraction_len == 0 {
            return None;
        }
        number_end = digits_end + 1 + fraction_len;
        fractional = true;
    }
    let unit = text[number_end..].trim_start().to_lowercase();
    if !unit.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let multiplier = multiplier(&unit)?;
    if fractional && multiplier == 1 {
        return None;
    }
    let amount: f64 = text[..number_end].parse().ok()?;
    let bytes = (amount * multiplier as f64).floor();
    if bytes < 1.0 || bytes > MAX_INDEX_BYTES as f64 {
        return None;
    }
    Some(bytes as u64)
}
