#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MockDeclaration {
    pub mock_type: MockType,
    #[serde(default)]
    pub expect: BTreeMap<ExpectPath, ExpectConstraint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub body: String,
}

impl MockDeclaration {
    /// Every violation the call's input has against this declaration's `expect` map. An
    /// unmatched path (the input never carries it) is a violation with the received value
    /// reported as `null`, since "absent" and "wrong" are both the mock refusing what it
    /// was told to expect.
    pub fn check_expectations(
        &self,
        server: &ServerName,
        tool: &ToolName,
        input: &serde_json::Value,
    ) -> Vec<MockViolation> {
        let mut violations = Vec::new();
        for (path, constraint) in &self.expect {
            let received = lookup_path(input, path);
            let value = received.unwrap_or(&serde_json::Value::Null);
            if !constraint.matches(value) {
                violations.push(MockViolation {
                    server: server.clone(),
                    tool: tool.clone(),
                    path: path.clone(),
                    constraint: constraint.describe(),
                    received: value.clone(),
                });
            }
        }
        violations
    }
}
