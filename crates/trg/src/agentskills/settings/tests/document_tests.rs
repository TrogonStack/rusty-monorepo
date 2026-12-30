use std::path::Path;

use crate::agentskills::settings::config_document::ConfigDocument;
use crate::agentskills::settings::config_scope::ConfigScope;
use crate::agentskills::settings::key::ConfigKey;
use crate::agentskills::settings::setting_input::parse_value;
use crate::agentskills::settings::template::starter;

fn document(text: &str) -> ConfigDocument {
    ConfigDocument::parse(text, Path::new("/cfg.toml")).unwrap()
}

fn set(document: &mut ConfigDocument, key: ConfigKey, input: &[&str]) {
    let values: Vec<String> = input.iter().map(|v| v.to_string()).collect();
    document.set(key, parse_value(key, &values).unwrap());
}

#[test]
fn setting_a_value_keeps_comments_and_other_tables() {
    let mut doc = document(
        "# my servers\n[mcp.servers.a]\nurl = \"https://x\" # keep\n\n[skills]\n# pick a mode\nmode = \"auto\" # trailing\nlockfile = true\n",
    );
    set(&mut doc, ConfigKey::Mode, &["copy"]);
    assert_eq!(
        doc.render(),
        "# my servers\n[mcp.servers.a]\nurl = \"https://x\" # keep\n\n[skills]\n# pick a mode\nmode = \"copy\" # trailing\nlockfile = true\n"
    );
}

#[test]
fn setting_into_an_empty_file_creates_the_skills_table() {
    let mut doc = document("");
    set(&mut doc, ConfigKey::Lockfile, &["false"]);
    assert_eq!(doc.render(), "[skills]\nlockfile = false\n");
}

#[test]
fn nested_keys_get_their_own_table() {
    let mut doc = document("[skills]\nmode = \"auto\"\n");
    set(&mut doc, ConfigKey::AgentsDefault, &["amp,codex"]);
    set(&mut doc, ConfigKey::WellKnownMaxIndexSize, &["8MiB"]);
    let rendered = doc.render();
    let parsed: toml::Table = toml::from_str(&rendered).unwrap();
    assert_eq!(parsed["skills"]["agents"]["default"].as_array().unwrap().len(), 2);
    assert_eq!(parsed["skills"]["well_known"]["max_index_size"].as_str(), Some("8MiB"));
    assert!(rendered.contains("[skills.agents]"), "{rendered}");
}

#[test]
fn a_boolean_audit_becomes_a_table_when_a_sub_key_is_set() {
    let mut doc = document("[skills]\naudit = false\n");
    set(&mut doc, ConfigKey::AuditExclude, &["o/r"]);
    let parsed: toml::Table = toml::from_str(&doc.render()).unwrap();
    assert_eq!(parsed["skills"]["audit"]["enabled"].as_bool(), Some(false));
    assert_eq!(parsed["skills"]["audit"]["exclude"][0].as_str(), Some("o/r"));
}

#[test]
fn setting_the_bare_audit_flag_replaces_a_table() {
    let mut doc = document("[skills.audit]\nenabled = true\nexclude = [\"o/r\"]\n");
    set(&mut doc, ConfigKey::Audit, &["false"]);
    let parsed: toml::Table = toml::from_str(&doc.render()).unwrap();
    assert_eq!(parsed["skills"]["audit"].as_bool(), Some(false));
}

#[test]
fn an_inline_skills_table_is_edited_in_place() {
    let mut doc = document("skills = { mode = \"auto\" }\n");
    set(&mut doc, ConfigKey::Mode, &["copy"]);
    let parsed: toml::Table = toml::from_str(&doc.render()).unwrap();
    assert_eq!(parsed["skills"]["mode"].as_str(), Some("copy"));
}

#[test]
fn unsetting_removes_only_that_key_and_reports_whether_it_was_there() {
    let mut doc = document("[skills]\n# c\nmode = \"copy\"\nlockfile = false\n");
    assert!(doc.unset(ConfigKey::Mode));
    assert!(!doc.unset(ConfigKey::Mode));
    assert_eq!(doc.render(), "[skills]\nlockfile = false\n");
    assert!(!document("").unset(ConfigKey::Mode));
}

#[test]
fn unsetting_the_last_key_of_a_sub_table_removes_the_table() {
    let mut doc = document("[skills]\nmode = \"copy\"\n\n[skills.agents]\ndefault = [\"amp\"]\n");
    assert!(doc.unset(ConfigKey::AgentsDefault));
    assert!(!doc.render().contains("agents"), "{}", doc.render());
    assert!(doc.render().contains("mode"));
}

#[test]
fn unsetting_a_sub_key_keeps_its_siblings() {
    let mut doc = document("[skills.agents]\ninclude = [\"amp\"]\ndefault = [\"codex\"]\n");
    assert!(doc.unset(ConfigKey::AgentsDefault));
    assert!(doc.render().contains("include"));
}

#[test]
fn audit_enabled_on_a_boolean_audit_removes_the_flag() {
    let mut doc = document("[skills]\naudit = false\n");
    assert!(doc.unset(ConfigKey::AuditEnabled));
    assert!(!doc.render().contains("audit"));
}

#[test]
fn audit_exclude_on_a_boolean_audit_is_not_set() {
    let mut doc = document("[skills]\naudit = false\n");
    assert!(!doc.unset(ConfigKey::AuditExclude));
    assert!(doc.render().contains("audit = false"));
}

#[test]
fn a_file_that_is_not_toml_is_a_parse_error_naming_it() {
    let error = ConfigDocument::parse("[skills\n", Path::new("/cfg.toml"))
        .err()
        .unwrap();
    assert!(error.to_string().contains("/cfg.toml"), "{error}");
    assert_eq!(error.code(), "SKILLS_CONFIG_PARSE_ERROR");
}

#[test]
fn replacing_the_skills_table_leaves_other_tables_alone() {
    let doc = document("[mcp.servers.a]\nurl = \"u\"\n\n[skills]\nmode = \"copy\"\n");
    let rendered = doc.render_with_skills_from(starter(ConfigScope::Global));
    assert!(rendered.contains("[mcp.servers.a]"));
    assert!(!rendered.contains("mode = \"copy\""));
    assert!(rendered.contains("# scope = "));
}

#[test]
fn both_starter_files_are_valid_and_set_nothing() {
    for scope in [ConfigScope::Local, ConfigScope::Global] {
        let parsed: toml::Table = toml::from_str(starter(scope)).unwrap();
        assert!(parsed["skills"].as_table().unwrap().is_empty());
    }
    assert!(starter(ConfigScope::Global).contains("Only the global config can set scope, audit and git."));
    assert!(starter(ConfigScope::Local).contains("Set scope, audit and git in the global config only."));
}
