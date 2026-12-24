use crate::agentskills::settings::edit_error::EditError;
use crate::agentskills::settings::key::ConfigKey;
use crate::agentskills::settings::setting_input::{parse_value, resolve_key};

fn values(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn shown(key: ConfigKey, input: &[&str]) -> String {
    parse_value(key, &values(input)).unwrap().to_string().trim().to_string()
}

fn message(key: ConfigKey, input: &[&str]) -> String {
    parse_value(key, &values(input)).unwrap_err().to_string()
}

#[test]
fn an_unknown_key_names_the_nearest_ones() {
    let error = resolve_key("modee").unwrap_err();
    let EditError::UnknownKey { key, suggestions } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(key, "modee");
    assert_eq!(suggestions, &["mode".to_string()]);
    assert_eq!(error.to_string(), "Unknown config key: modee");
    assert!(error.fix().unwrap().contains("Did you mean mode?"));
    assert!(error.fix().unwrap().contains("Valid keys:"));
}

#[test]
fn every_key_has_a_dotted_snake_case_name_that_parses_back() {
    for key in ConfigKey::ALL {
        assert_eq!(ConfigKey::parse(key.name()), Some(key));
    }
    assert_eq!(ConfigKey::parse("fullDepth"), None);
    assert_eq!(ConfigKey::displayed().count(), 16);
}

#[test]
fn global_only_keys_are_scope_audit_and_git() {
    let global_only: Vec<&str> = ConfigKey::ALL
        .into_iter()
        .filter(|k| k.is_global_only())
        .map(ConfigKey::name)
        .collect();
    assert_eq!(
        global_only,
        ["scope", "audit", "audit.enabled", "audit.exclude", "git.submodules"]
    );
}

#[test]
fn enum_keys_take_exactly_one_known_value() {
    assert_eq!(shown(ConfigKey::Mode, &["copy"]), "\"copy\"");
    assert_eq!(
        message(ConfigKey::Mode, &["hard"]),
        "mode must be 'auto', 'symlink', or 'copy'"
    );
    assert_eq!(message(ConfigKey::Mode, &["copy", "auto"]), "mode takes a single value");
    assert_eq!(
        message(ConfigKey::Duplicates, &["x"]),
        "duplicates must be 'first' or 'error'"
    );
    assert_eq!(message(ConfigKey::Scope, &["x"]), "scope must be 'project' or 'global'");
    assert_eq!(
        message(ConfigKey::Symlinks, &["x"]),
        "symlinks must be 'follow' or 'reject'"
    );
    assert_eq!(
        message(ConfigKey::GitSubmodules, &["x"]),
        "git.submodules must be 'same-host' or 'all'"
    );
}

#[test]
fn a_missing_value_is_its_own_error() {
    assert_eq!(message(ConfigKey::Mode, &[]), "mode requires a value");
}

#[test]
fn booleans_accept_the_usual_spellings() {
    for yes in ["true", "TRUE", "1", "yes", "Yes"] {
        assert_eq!(shown(ConfigKey::Lockfile, &[yes]), "true", "{yes}");
    }
    for no in ["false", "0", "no", "NO"] {
        assert_eq!(shown(ConfigKey::FullDepth, &[no]), "false", "{no}");
    }
    assert_eq!(
        message(ConfigKey::Lockfile, &["maybe"]),
        "lockfile must be 'true' or 'false'"
    );
    assert_eq!(shown(ConfigKey::Audit, &["false"]), "false");
    assert_eq!(shown(ConfigKey::AuditEnabled, &["yes"]), "true");
}

#[test]
fn gitignore_maps_its_aliases() {
    assert_eq!(shown(ConfigKey::Gitignore, &["auto"]), "\"auto\"");
    assert_eq!(shown(ConfigKey::Gitignore, &["true"]), "\"auto\"");
    assert_eq!(shown(ConfigKey::Gitignore, &["always"]), "\"always\"");
    assert_eq!(shown(ConfigKey::Gitignore, &["false"]), "false");
    assert_eq!(shown(ConfigKey::Gitignore, &["never"]), "false");
    assert_eq!(
        message(ConfigKey::Gitignore, &["x"]),
        "gitignore must be 'auto', 'always', true, or false"
    );
}

#[test]
fn audit_exclusions_split_on_commas_and_spaces_and_deduplicate() {
    assert_eq!(
        shown(ConfigKey::AuditExclude, &["a/b, c/d@s", "a/b"]),
        "[\"a/b\", \"c/d@s\"]"
    );
    assert_eq!(
        message(ConfigKey::AuditExclude, &[" , "]),
        "audit.exclude requires one or more owner/repo or owner/repo@skill entries"
    );
}

#[test]
fn exclude_patterns_keep_braces_whole() {
    assert_eq!(shown(ConfigKey::Exclude, &["{a,b},c", "c"]), "[\"{a,b}\", \"c\"]");
    assert_eq!(
        message(ConfigKey::Exclude, &[","]),
        "exclude requires one or more skill names or glob patterns"
    );
}

#[test]
fn agents_are_validated_with_suggestions() {
    assert_eq!(
        shown(ConfigKey::AgentsInclude, &["amp,codex", "amp"]),
        "[\"amp\", \"codex\"]"
    );
    let error = parse_value(ConfigKey::AgentsDefault, &values(&["amp", "claud-code"])).unwrap_err();
    assert_eq!(error.to_string(), "Invalid agents: claud-code");
    let fix = error.fix().unwrap();
    assert!(fix.starts_with("Did you mean claude-code?"), "{fix}");
    assert!(fix.contains("Valid agents:"), "{fix}");
    assert_eq!(
        message(ConfigKey::AgentsExclude, &[""]),
        "agents.exclude requires one or more valid agent ids"
    );
}

#[test]
fn the_index_size_is_stored_as_a_number_when_only_digits_are_given() {
    assert_eq!(shown(ConfigKey::WellKnownMaxIndexSize, &["2097152"]), "2097152");
    assert_eq!(shown(ConfigKey::WellKnownMaxIndexSize, &["8MiB"]), "\"8MiB\"");
    assert_eq!(
        message(ConfigKey::WellKnownMaxIndexSize, &["huge"]),
        "well_known.max_index_size must be a positive byte size up to 64MiB (e.g. 8MiB, 512KiB, or 2097152)"
    );
}
