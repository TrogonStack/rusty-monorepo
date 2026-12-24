use std::path::Path;

use crate::agentskills::agent_registry::agent_id::AgentId;
use crate::agentskills::settings::config_scope::ConfigScope;
use crate::agentskills::settings::gitignore_mode::GitignoreMode;
use crate::agentskills::settings::install_mode::InstallMode;
use crate::agentskills::settings::install_scope::InstallScope;
use crate::agentskills::settings::key::ConfigKey;
use crate::agentskills::settings::layer::SettingsLayer;
use crate::agentskills::settings::origin::Origin;
use crate::agentskills::settings::skills_settings::SkillsSettings;
use crate::agentskills::settings::warning::ConfigWarning;

fn parse(text: &str, scope: ConfigScope) -> (SettingsLayer, Vec<ConfigWarning>) {
    let table: toml::Table = toml::from_str(text).unwrap();
    SettingsLayer::parse(&table, scope, Path::new("/cfg.toml"))
}

fn codes(warnings: &[ConfigWarning]) -> Vec<&'static str> {
    warnings.iter().map(ConfigWarning::code).collect()
}

#[test]
fn a_complete_global_table_defines_every_key() {
    let (layer, warnings) = parse(
        r#"
scope = "global"
mode = "symlink"
lockfile = false
gitignore = "always"
full_depth = true
include_internal = true
exclude = ["a", "b*"]
duplicates = "error"
symlinks = "reject"

[audit]
enabled = false
exclude = ["o/r", "o/r@s"]

[git]
submodules = "all"

[agents]
include = ["amp"]
exclude = ["cursor"]
default = ["codex"]

[well_known]
max_index_size = "8MiB"
"#,
        ConfigScope::Global,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    for key in ConfigKey::ALL {
        if key != ConfigKey::Audit {
            assert!(layer.defines(key), "{key} was not read");
        }
    }
}

#[test]
fn every_key_rejects_a_value_of_the_wrong_kind_and_says_what_it_expected() {
    let cases = [
        ("scope = 1", "scope", "'project' or 'global'"),
        ("mode = \"hard\"", "mode", "'auto', 'symlink', or 'copy'"),
        ("lockfile = \"yes\"", "lockfile", "a boolean (true or false)"),
        (
            "gitignore = \"sometimes\"",
            "gitignore",
            "'auto', 'always', true, or false",
        ),
        ("full_depth = 1", "full_depth", "a boolean (true or false)"),
        (
            "include_internal = \"x\"",
            "include_internal",
            "a boolean (true or false)",
        ),
        ("exclude = [\"\"]", "exclude", "an array of non-empty strings"),
        ("exclude = \"a\"", "exclude", "an array of non-empty strings"),
        ("duplicates = \"last\"", "duplicates", "'first' or 'error'"),
        ("symlinks = \"skip\"", "symlinks", "'follow' or 'reject'"),
        (
            "audit = \"on\"",
            "audit",
            "a boolean or a table with enabled and exclude",
        ),
        (
            "[audit]\nenabled = \"on\"",
            "audit.enabled",
            "a boolean (true or false)",
        ),
        (
            "[audit]\nexclude = [1]",
            "audit.exclude",
            "an array of non-empty strings",
        ),
        ("[git]\nsubmodules = \"none\"", "git.submodules", "'same-host' or 'all'"),
        ("git = 1", "git", "a table with submodules"),
        (
            "[agents]\ninclude = \"amp\"",
            "agents.include",
            "an array of valid agent ids",
        ),
        ("agents = true", "agents", "a table with include, exclude, and default"),
        (
            "[well_known]\nmax_index_size = \"0\"",
            "well_known.max_index_size",
            "a positive byte size up to 64MiB (e.g. 8MiB, 512KiB, or 2097152)",
        ),
        ("well_known = 3", "well_known", "a table with max_index_size"),
    ];
    for (text, key, expected) in cases {
        let (layer, warnings) = parse(text, ConfigScope::Global);
        assert_eq!(layer, SettingsLayer::default(), "{text} was applied");
        assert_eq!(
            warnings,
            vec![ConfigWarning::InvalidValue {
                path: "/cfg.toml".into(),
                key: key.to_string(),
                expected: expected.to_string(),
            }],
            "{text}"
        );
    }
}

#[test]
fn an_invalid_value_is_skipped_and_the_rest_of_the_file_still_applies() {
    let (layer, warnings) = parse("mode = \"bad\"\nlockfile = false", ConfigScope::Local);
    assert_eq!(codes(&warnings), ["SKILLS_CONFIG_INVALID_VALUE"]);
    assert_eq!(layer.lockfile, Some(false));
    assert_eq!(layer.mode, None);
}

#[test]
fn the_project_file_may_not_set_global_only_keys() {
    let (layer, warnings) = parse(
        "scope = \"global\"\naudit = false\nmode = \"copy\"\n[git]\nsubmodules = \"all\"",
        ConfigScope::Local,
    );
    assert_eq!(layer.mode, Some(InstallMode::Copy));
    assert_eq!(layer.scope, None);
    assert_eq!(layer.audit_enabled, None);
    assert_eq!(layer.git_submodules, None);
    assert_eq!(codes(&warnings), ["SKILLS_CONFIG_LOCAL_KEY_IGNORED"; 3]);
    let fixes: Vec<String> = warnings.iter().filter_map(ConfigWarning::fix).collect();
    assert!(
        fixes.contains(&"Run: trg ai skills config set -g scope <value>".to_string()),
        "{fixes:?}"
    );
}

#[test]
fn unknown_keys_warn_and_suggest_the_nearest_one() {
    let (_, warnings) = parse("lockfil = true\n[audit]\nenabeld = true", ConfigScope::Global);
    assert_eq!(codes(&warnings), ["SKILLS_CONFIG_UNKNOWN_KEY"; 2]);
    let suggested = warnings.iter().filter_map(ConfigWarning::fix).collect::<Vec<_>>();
    assert!(suggested[0].contains("audit.enabled"), "{suggested:?}");
    assert!(suggested[1].contains("lockfile"), "{suggested:?}");
    assert!(warnings[0].message().contains("audit.enabeld"), "{warnings:?}");
}

#[test]
fn one_unknown_agent_drops_the_whole_list_and_suggests_a_real_one() {
    let (layer, warnings) = parse("[agents]\ninclude = [\"amp\", \"claud-code\"]", ConfigScope::Global);
    assert_eq!(layer.agents_include, None);
    let [ConfigWarning::InvalidAgents {
        invalid, suggestions, ..
    }] = warnings.as_slice()
    else {
        panic!("{warnings:?}");
    };
    assert_eq!(invalid, &["claud-code".to_string()]);
    assert_eq!(suggestions, &["claude-code".to_string()]);
}

#[test]
fn agent_lists_are_deduplicated_in_order() {
    let (layer, _) = parse(
        "[agents]\ndefault = [\"codex\", \"amp\", \"codex\"]",
        ConfigScope::Global,
    );
    assert_eq!(
        layer.agents_default,
        Some(vec![
            AgentId::from_slug("codex").unwrap(),
            AgentId::from_slug("amp").unwrap()
        ])
    );
}

#[test]
fn gitignore_accepts_booleans_as_well_as_words() {
    assert_eq!(
        parse("gitignore = true", ConfigScope::Local).0.gitignore,
        Some(GitignoreMode::Auto)
    );
    assert_eq!(
        parse("gitignore = false", ConfigScope::Local).0.gitignore,
        Some(GitignoreMode::Off)
    );
    assert_eq!(
        parse("gitignore = \"always\"", ConfigScope::Local).0.gitignore,
        Some(GitignoreMode::Always)
    );
}

#[test]
fn audit_may_be_a_flag_or_a_table() {
    assert_eq!(parse("audit = false", ConfigScope::Global).0.audit_enabled, Some(false));
    let (layer, _) = parse("[audit]\nexclude = [\"o/r\"]", ConfigScope::Global);
    assert_eq!(layer.audit_enabled, None);
    assert_eq!(layer.audit_exclude.unwrap().len(), 1);
}

#[test]
fn nothing_set_means_the_documented_defaults() {
    let settings = SkillsSettings::default();
    assert_eq!(settings.scope(), InstallScope::Project);
    assert_eq!(settings.mode(), InstallMode::Auto);
    assert!(settings.lockfile());
    assert_eq!(settings.gitignore(), GitignoreMode::Auto);
    assert!(settings.audit_enabled());
    assert!(settings.audit_exclude().is_empty());
    assert!(!settings.full_depth());
    assert!(!settings.include_internal());
    assert!(settings.exclude().is_empty());
    assert_eq!(settings.well_known_max_index_size().bytes(), 1_048_576);
    for key in ConfigKey::ALL {
        assert_eq!(settings.origin(key), Origin::Default);
    }
}

#[test]
fn the_project_layer_overrides_the_global_one_key_by_key() {
    let (global, _) = parse(
        "mode = \"symlink\"\nlockfile = false\nexclude = [\"a\", \"b\"]\n[audit]\nenabled = false\nexclude = [\"o/r\"]",
        ConfigScope::Global,
    );
    let (local, _) = parse("mode = \"copy\"\nexclude = [\"c\"]", ConfigScope::Local);
    let settings = SkillsSettings::new(Some(local), Some(global));

    assert_eq!(settings.mode(), InstallMode::Copy);
    assert_eq!(settings.origin(ConfigKey::Mode), Origin::File(ConfigScope::Local));
    assert!(!settings.lockfile());
    assert_eq!(settings.origin(ConfigKey::Lockfile), Origin::File(ConfigScope::Global));
    let excluded: Vec<String> = settings.exclude().iter().map(|p| p.as_str().to_string()).collect();
    assert_eq!(excluded, ["c"], "a list is replaced, not merged");
    assert!(!settings.audit_enabled());
    assert_eq!(
        settings.origin(ConfigKey::AuditEnabled),
        Origin::File(ConfigScope::Global)
    );
}

#[test]
fn bare_audit_collapses_to_a_flag_until_exclusions_exist() {
    let (flag, _) = parse("audit = false", ConfigScope::Global);
    let settings = SkillsSettings::new(None, Some(flag));
    assert_eq!(
        settings.effective(ConfigKey::Audit).value,
        serde_json::Value::Bool(false)
    );

    let (table, _) = parse("[audit]\nenabled = true\nexclude = [\"o/r\"]", ConfigScope::Global);
    let settings = SkillsSettings::new(None, Some(table));
    assert_eq!(
        settings.effective(ConfigKey::Audit).value,
        serde_json::from_str::<serde_json::Value>(r#"{"enabled":true,"exclude":["o/r"]}"#).unwrap()
    );
}
