use serde_json::Value;

/// A value on one line, the way `config list` shows it.
pub fn inline(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) if items.is_empty() => "[]".to_string(),
        Value::Array(items) => items.iter().map(inline).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

/// A value for a script to read: a list one item per line, a table as JSON.
pub fn lines(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => vec![text.clone()],
        Value::Array(items) => items.iter().map(inline).collect(),
        Value::Object(_) => vec![serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())],
        other => vec![other.to_string()],
    }
}

/// A table's entries as `a.b = value`, depth first.
pub fn flatten(prefix: &str, value: &Value, into: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (name, child) in map {
                let path = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}.{name}")
                };
                flatten(&path, child, into);
            }
        }
        other => into.push((prefix.to_string(), other.clone())),
    }
}
