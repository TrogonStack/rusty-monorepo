use crate::agentskills::settings::suggest::closest;

const CANDIDATES: [&str; 4] = ["claude-code", "cursor", "codex", "cline"];

#[test]
fn a_substring_either_way_is_a_suggestion() {
    assert_eq!(closest("claude", &CANDIDATES), ["claude-code"]);
    assert_eq!(closest("cursor-agent", &CANDIDATES), ["cursor"]);
}

#[test]
fn a_typo_within_two_edits_is_a_suggestion() {
    assert_eq!(closest("claud-code", &CANDIDATES), ["claude-code"]);
    assert_eq!(closest("cursr", &CANDIDATES), ["cursor"]);
}

#[test]
fn very_short_or_far_input_gets_nothing() {
    assert!(closest("cu", &CANDIDATES).is_empty());
    assert!(closest("zzzzzz", &CANDIDATES).is_empty());
}

#[test]
fn more_than_three_matches_is_noise() {
    assert!(closest("co", &CANDIDATES).is_empty());
    assert!(closest("c", &["ca", "cb", "cc", "cd"]).is_empty());
    assert!(closest("code", &["code-a", "code-b", "code-c", "code-d"]).is_empty());
}
