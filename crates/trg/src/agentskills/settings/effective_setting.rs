use super::origin::Origin;

/// One setting as it applies after the layers are combined.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectiveSetting {
    pub value: serde_json::Value,
    pub origin: Origin,
}
