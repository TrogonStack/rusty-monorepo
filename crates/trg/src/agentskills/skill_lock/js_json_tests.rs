use super::*;

const GLOBAL_INPUT: &str = "{\"version\": 3, \"skills\": {\"10\": {\"source\": \"o/r\", \"sourceType\": \"git\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"\", \"installedAt\": \"i\", \"updatedAt\": \"u\"}, \"9\": {\"source\": \"o/r\", \"sourceType\": \"git\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"\", \"installedAt\": \"i\", \"updatedAt\": \"u\", \"ref\": \"main\", \"skillPath\": \"skills/9/SKILL.md\"}, \"007\": {\"source\": \"o/r\", \"sourceType\": \"git\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"\", \"installedAt\": \"i\", \"updatedAt\": \"u\"}, \"4294967294\": {\"source\": \"o/r\", \"sourceType\": \"git\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"\", \"installedAt\": \"i\", \"updatedAt\": \"u\"}, \"4294967295\": {\"source\": \"o/r\", \"sourceType\": \"git\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"\", \"installedAt\": \"i\", \"updatedAt\": \"u\"}, \"B\": {\"source\": \"o/r\", \"sourceType\": \"well-known\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"\", \"installedAt\": \"i\", \"updatedAt\": \"u\"}, \"a\": {\"source\": \"q\\\"uote\\\\\", \"sourceType\": \"git\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"\", \"installedAt\": \"i\", \"updatedAt\": \"u\", \"skillName\": \"tab\\there\\nnl\\u0001\\u007f\\u2028\"}, \"\\ud83d\\ude00\": {\"source\": \"o/r\", \"sourceType\": \"git\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"\", \"installedAt\": \"i\", \"updatedAt\": \"u\"}, \"\\uffff\": {\"source\": \"o/r\", \"sourceType\": \"git\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"\", \"installedAt\": \"i\", \"updatedAt\": \"u\"}, \"\\u00e9\": {\"source\": \"o/r\", \"sourceType\": \"git\", \"sourceUrl\": \"g\", \"skillFolderHash\": \"\", \"installedAt\": \"i\", \"updatedAt\": \"u\"}}, \"dismissed\": {\"findSkillsPrompt\": true}, \"lastSelectedAgents\": [\"claude-code\", \"cursor\"], \"lastSelectedScope\": \"global\"}";
const GLOBAL_GOLDEN: &str = "{\n  \"dismissed\": {\n    \"findSkillsPrompt\": true\n  },\n  \"lastSelectedAgents\": [\n    \"claude-code\",\n    \"cursor\"\n  ],\n  \"lastSelectedScope\": \"global\",\n  \"skills\": {\n    \"9\": {\n      \"installedAt\": \"i\",\n      \"ref\": \"main\",\n      \"skillFolderHash\": \"\",\n      \"skillPath\": \"skills/9/SKILL.md\",\n      \"source\": \"o/r\",\n      \"sourceType\": \"git\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"u\"\n    },\n    \"10\": {\n      \"installedAt\": \"i\",\n      \"skillFolderHash\": \"\",\n      \"source\": \"o/r\",\n      \"sourceType\": \"git\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"u\"\n    },\n    \"4294967294\": {\n      \"installedAt\": \"i\",\n      \"skillFolderHash\": \"\",\n      \"source\": \"o/r\",\n      \"sourceType\": \"git\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"u\"\n    },\n    \"007\": {\n      \"installedAt\": \"i\",\n      \"skillFolderHash\": \"\",\n      \"source\": \"o/r\",\n      \"sourceType\": \"git\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"u\"\n    },\n    \"4294967295\": {\n      \"installedAt\": \"i\",\n      \"skillFolderHash\": \"\",\n      \"source\": \"o/r\",\n      \"sourceType\": \"git\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"u\"\n    },\n    \"B\": {\n      \"installedAt\": \"i\",\n      \"skillFolderHash\": \"\",\n      \"source\": \"o/r\",\n      \"sourceType\": \"well-known\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"u\"\n    },\n    \"a\": {\n      \"installedAt\": \"i\",\n      \"skillFolderHash\": \"\",\n      \"skillName\": \"tab\\there\\nnl\\u0001\u{7f}\u{2028}\",\n      \"source\": \"q\\\"uote\\\\\",\n      \"sourceType\": \"git\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"u\"\n    },\n    \"\u{e9}\": {\n      \"installedAt\": \"i\",\n      \"skillFolderHash\": \"\",\n      \"source\": \"o/r\",\n      \"sourceType\": \"git\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"u\"\n    },\n    \"\u{1f600}\": {\n      \"installedAt\": \"i\",\n      \"skillFolderHash\": \"\",\n      \"source\": \"o/r\",\n      \"sourceType\": \"git\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"u\"\n    },\n    \"\u{ffff}\": {\n      \"installedAt\": \"i\",\n      \"skillFolderHash\": \"\",\n      \"source\": \"o/r\",\n      \"sourceType\": \"git\",\n      \"sourceUrl\": \"g\",\n      \"updatedAt\": \"u\"\n    }\n  },\n  \"version\": 3\n}\n";
const MISC_INPUT: &str = "{\"b\": [], \"a\": {}, \"n\": [1, -2, 0, true, false, null], \"s\": \"x\\u2028y\\b\\f\\r\\t\\u001f\\\"\\\\/\", \"z\": {\"\\u00e9\": 1, \"\\ud83d\\ude00\": 2, \"\\uffff\": 3, \"A\": 4, \"a\": 5, \"1\": 6, \"01\": 7, \"-1\": 8, \"1.5\": 9}}";
const MISC_GOLDEN: &str = "{\n  \"a\": {},\n  \"b\": [],\n  \"n\": [\n    1,\n    -2,\n    0,\n    true,\n    false,\n    null\n  ],\n  \"s\": \"x\u{2028}y\\b\\f\\r\\t\\u001f\\\"\\\\/\",\n  \"z\": {\n    \"1\": 6,\n    \"-1\": 8,\n    \"01\": 7,\n    \"1.5\": 9,\n    \"A\": 4,\n    \"a\": 5,\n    \"\u{e9}\": 1,\n    \"\u{1f600}\": 2,\n    \"\u{ffff}\": 3\n  }\n}\n";

fn stringify(input: &str) -> String {
    stringify_lock(&serde_json::from_str::<Value>(input).unwrap())
}

#[test]
fn a_global_lock_matches_the_reference_bytes() {
    assert_eq!(
        stringify(GLOBAL_INPUT),
        GLOBAL_GOLDEN,
        "integer-like keys first, then utf-16 order"
    );
}

#[test]
fn escapes_empty_containers_and_odd_keys_match_the_reference() {
    assert_eq!(
        stringify(MISC_INPUT),
        MISC_GOLDEN,
        "string escapes, empty containers, key ordering"
    );
}

#[test]
fn output_ends_with_one_newline() {
    assert_eq!(stringify("{}"), "{}\n", "empty object");
    assert_eq!(stringify("[1]"), "[\n  1\n]\n", "array");
}

#[test]
fn numbers_print_the_way_javascript_does() {
    assert_eq!(
        stringify("[1.0, 1e21, 1.5, -0.0, 100000000000000000000]"),
        "[\n  1,\n  1e+21,\n  1.5,\n  0,\n  100000000000000000000\n]\n",
        "javascript number formatting"
    );
}
