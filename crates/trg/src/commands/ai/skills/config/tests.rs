use clap::Parser;

use crate::cli::Cli;

fn parses(args: &[&str]) -> bool {
    let mut full = vec!["trg", "ai", "skills", "config"];
    full.extend_from_slice(args);
    Cli::try_parse_from(full).is_ok()
}

#[test]
fn every_subcommand_and_alias_parses() {
    for args in [
        &[][..],
        &["list"],
        &["ls"],
        &["get", "mode"],
        &["set", "mode", "copy"],
        &["unset", "mode"],
        &["rm", "mode"],
        &["delete", "mode"],
        &["init"],
        &["init", "--force", "--global"],
        &["edit", "-l"],
        &["validate"],
        &["check"],
        &["path"],
        &["--output-format", "json"],
        &["ls", "--output-format", "json"],
    ] {
        assert!(parses(args), "{args:?} should parse");
    }
}

#[test]
fn local_and_global_conflict() {
    assert!(!parses(&["list", "-l", "-g"]));
    assert!(!parses(&["set", "--local", "--global", "mode", "copy"]));
}

#[test]
fn a_json_alias_is_not_offered() {
    assert!(!parses(&["list", "--json"]));
}
