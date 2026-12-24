use super::*;

const VALID: [&str; 6] = ["claude-code", "codex", "cursor", "cline", "continue", "gemini-cli"];

#[test]
fn short_names_never_suggest() {
    assert!(closest_agents("co", &VALID).is_empty());
    assert!(closest_agents("--", &VALID).is_empty());
}

#[test]
fn substring_matches_in_either_direction() {
    assert_eq!(closest_agents("claude", &VALID), vec!["claude-code"]);
    assert_eq!(closest_agents("Claude_Code_Pro", &VALID), vec!["claude-code"]);
}

#[test]
fn edit_distance_applies_only_when_no_substring_matches() {
    assert_eq!(closest_agents("codx", &VALID), vec!["codex"]);
    assert!(closest_agents("cod", &["claude-code"]).len() <= 1);
    assert!(closest_agents("zzzzzz", &VALID).is_empty());
}

#[test]
fn more_than_three_matches_suggest_nothing() {
    assert!(closest_agents("cli", &["a-cli", "b-cli", "c-cli", "d-cli"]).is_empty());
    assert_eq!(closest_agents("cli", &["a-cli", "b-cli", "c-cli"]).len(), 3);
}
