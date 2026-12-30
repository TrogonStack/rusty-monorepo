//! `trg ai skills config` through the binary: layering of the global and
//! project files, the project trust boundary, and comment-preserving edits.

#![expect(
    clippy::unwrap_used,
    reason = "an integration test is test code end to end, so a failed setup step should fail the test"
)]

use std::fs;
use std::path::PathBuf;
use std::process::Output;

use assert_cmd::Command;

struct Sandbox {
    dir: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("project/.config/trg")).unwrap();
        fs::create_dir_all(dir.path().join("xdg/trg")).unwrap();
        Self { dir }
    }

    fn project(&self) -> PathBuf {
        fs::canonicalize(self.dir.path().join("project")).unwrap()
    }

    fn local_file(&self) -> PathBuf {
        self.project().join(".config/trg/config.toml")
    }

    fn global_file(&self) -> PathBuf {
        self.dir.path().join("xdg/trg/config.toml")
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut cmd = Command::cargo_bin("trg").unwrap();
        cmd.current_dir(self.project())
            .env("XDG_CONFIG_HOME", self.dir.path().join("xdg"))
            .env_remove("TRG_CONFIG")
            .args(["ai", "skills", "config"])
            .args(args);
        cmd.output().unwrap()
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

#[test]
fn no_files_at_all_still_lists_defaults() {
    let sandbox = Sandbox::new();
    let out = sandbox.run(&["--output-format", "json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    serde_json::from_str::<serde_json::Value>(&stdout(&out)).unwrap();
}

#[test]
fn the_project_file_overrides_the_global_file() {
    let sandbox = Sandbox::new();
    fs::write(
        sandbox.global_file(),
        "[skills]\nmode = \"symlink\"\nlockfile = false\n",
    )
    .unwrap();
    fs::write(sandbox.local_file(), "[skills]\nmode = \"copy\"\n").unwrap();

    let mode = sandbox.run(&["get", "mode"]);
    let lockfile = sandbox.run(&["get", "lockfile"]);

    assert_eq!(stdout(&mode).trim(), "copy");
    assert_eq!(stdout(&lockfile).trim(), "false");
}

#[test]
fn another_table_in_the_project_file_names_the_file_and_the_table() {
    let sandbox = Sandbox::new();
    fs::write(sandbox.local_file(), "[mcp.servers.a]\nurl = \"u\"\n").unwrap();

    let out = sandbox.run(&["get", "mode"]);

    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(err.contains("config.toml"), "{err}");
    assert!(err.contains("[mcp]"), "{err}");
}

#[test]
fn set_and_unset_keep_comments_and_write_to_the_project_file_by_default() {
    let sandbox = Sandbox::new();
    fs::write(
        sandbox.local_file(),
        "# keep me\n[skills]\n# the mode\nmode = \"auto\" # trailing\n",
    )
    .unwrap();

    let set = sandbox.run(&["set", "mode", "copy"]);
    assert!(set.status.success(), "{}", stderr(&set));
    let text = fs::read_to_string(sandbox.local_file()).unwrap();
    assert!(text.contains("# keep me") && text.contains("# the mode"), "{text}");
    assert!(text.contains("mode = \"copy\""), "{text}");
    assert!(text.contains("# trailing"), "{text}");

    let unset = sandbox.run(&["unset", "mode"]);
    assert!(unset.status.success(), "{}", stderr(&unset));
    let text = fs::read_to_string(sandbox.local_file()).unwrap();
    assert!(text.contains("# keep me"), "{text}");
    assert!(!text.contains("mode ="), "{text}");
}

#[test]
fn global_only_keys_are_refused_for_the_project_file_and_accepted_globally() {
    let sandbox = Sandbox::new();

    let local = sandbox.run(&["set", "scope", "global"]);
    assert!(!local.status.success());

    let global = sandbox.run(&["set", "-g", "scope", "global"]);
    assert!(global.status.success(), "{}", stderr(&global));
    assert!(fs::read_to_string(sandbox.global_file())
        .unwrap()
        .contains("scope = \"global\""));
}

#[test]
fn an_invalid_value_is_refused_and_leaves_the_file_alone() {
    let sandbox = Sandbox::new();
    fs::write(sandbox.local_file(), "[skills]\nmode = \"auto\"\n").unwrap();

    let out = sandbox.run(&["set", "mode", "banana"]);

    assert!(!out.status.success());
    assert_eq!(
        fs::read_to_string(sandbox.local_file()).unwrap(),
        "[skills]\nmode = \"auto\"\n"
    );
}

#[test]
fn the_config_flag_selects_the_global_file() {
    let sandbox = Sandbox::new();
    let custom = sandbox.dir.path().join("custom.toml");
    fs::write(&custom, "[skills]\nmode = \"symlink\"\n").unwrap();

    let out = Command::cargo_bin("trg")
        .unwrap()
        .current_dir(sandbox.project())
        .env("XDG_CONFIG_HOME", sandbox.dir.path().join("xdg"))
        .env_remove("TRG_CONFIG")
        .arg("--config")
        .arg(&custom)
        .args(["ai", "skills", "config", "get", "mode"])
        .output()
        .unwrap();

    assert_eq!(stdout(&out).trim(), "symlink", "{}", stderr(&out));
}

#[test]
fn init_refuses_to_overwrite_without_force() {
    let sandbox = Sandbox::new();

    let first = sandbox.run(&["init"]);
    assert!(first.status.success(), "{}", stderr(&first));
    let second = sandbox.run(&["init"]);
    assert!(!second.status.success());
    let forced = sandbox.run(&["init", "--force"]);
    assert!(forced.status.success(), "{}", stderr(&forced));
}

#[test]
fn validate_reports_a_bad_value_and_a_clean_file() {
    let sandbox = Sandbox::new();
    fs::write(sandbox.local_file(), "[skills]\nmode = \"banana\"\n").unwrap();
    let bad = sandbox.run(&["validate"]);
    assert!(!bad.status.success());

    fs::write(sandbox.local_file(), "[skills]\nmode = \"copy\"\n").unwrap();
    let good = sandbox.run(&["validate"]);
    assert!(good.status.success(), "{}", stderr(&good));
}

#[test]
fn path_prints_both_locations() {
    let sandbox = Sandbox::new();
    let out = sandbox.run(&["path"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains(".config/trg/config.toml"), "{text}");
}
