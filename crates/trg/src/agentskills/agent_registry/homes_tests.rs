use crate::agentskills::agent_registry::agent_id::AgentId;
use crate::agentskills::agent_registry::platform::Platform;
use crate::agentskills::agent_registry::testutil::{env_of, machine, FakeFs};
use std::path::Path;

fn global(agent: AgentId, env: &[(&str, &str)], dirs: &[&str], platform: Platform) -> String {
    let env = env_of(env);
    let fs = FakeFs::with_dirs(dirs);
    agent
        .spec()
        .global_dir(&machine(&env, &fs, platform))
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

#[test]
fn openclaw_prefers_the_first_existing_legacy_dir() {
    let none = global(AgentId::Openclaw, &[], &[], Platform::Linux);
    assert_eq!(none, "/home/u/.openclaw/skills");
    let clawdbot = global(AgentId::Openclaw, &[], &["/home/u/.clawdbot"], Platform::Linux);
    assert_eq!(clawdbot, "/home/u/.clawdbot/skills");
    let moltbot = global(AgentId::Openclaw, &[], &["/home/u/.moltbot"], Platform::Linux);
    assert_eq!(moltbot, "/home/u/.moltbot/skills");
    let both = global(
        AgentId::Openclaw,
        &[],
        &["/home/u/.moltbot", "/home/u/.openclaw"],
        Platform::Linux,
    );
    assert_eq!(both, "/home/u/.openclaw/skills");
}

#[test]
fn openclaw_state_dir_and_home_overrides() {
    let state = global(
        AgentId::Openclaw,
        &[("OPENCLAW_STATE_DIR", " /srv/claw ")],
        &["/home/u/.clawdbot"],
        Platform::Linux,
    );
    assert_eq!(state, "/srv/claw/skills");
    let tilde = global(
        AgentId::Openclaw,
        &[("OPENCLAW_STATE_DIR", "~/state")],
        &[],
        Platform::Linux,
    );
    assert_eq!(tilde, "/home/u/state/skills");
    let home = global(
        AgentId::Openclaw,
        &[("OPENCLAW_HOME", "/alt")],
        &["/alt/.moltbot"],
        Platform::Linux,
    );
    assert_eq!(home, "/alt/.moltbot/skills");
    let relative = global(AgentId::Openclaw, &[("OPENCLAW_HOME", "rel")], &[], Platform::Linux);
    assert_eq!(relative, "/work/app/rel/.openclaw/skills");
    for literal in ["undefined", "null"] {
        let ignored = global(AgentId::Openclaw, &[("OPENCLAW_HOME", literal)], &[], Platform::Linux);
        assert_eq!(ignored, "/home/u/.openclaw/skills");
    }
}

#[test]
fn hermes_defaults_per_platform() {
    assert_eq!(
        global(AgentId::HermesAgent, &[], &[], Platform::Linux),
        "/home/u/.hermes/skills"
    );
    assert_eq!(
        global(AgentId::HermesAgent, &[], &[], Platform::MacOs),
        "/home/u/.hermes/skills"
    );
    assert_eq!(
        global(
            AgentId::HermesAgent,
            &[("HERMES_DATA_DIR_SUFFIX", "-dev")],
            &[],
            Platform::Linux
        ),
        "/home/u/.hermes-dev/skills"
    );
    assert_eq!(
        global(AgentId::HermesAgent, &[], &[], Platform::Windows),
        "/home/u/AppData/Local/hermes/skills"
    );
    assert_eq!(
        global(
            AgentId::HermesAgent,
            &[("LOCALAPPDATA", "/c/Local"), ("HERMES_DATA_DIR_SUFFIX", "2")],
            &[],
            Platform::Windows
        ),
        "/c/Local/hermes2/skills"
    );
}

#[test]
fn hermes_home_expands_variables_then_tilde() {
    let env = &[
        ("HERMES_HOME", "$ROOT/h/${SUB}/$MISSING/~x"),
        ("ROOT", "/r"),
        ("SUB", "s"),
    ];
    assert_eq!(
        global(AgentId::HermesAgent, env, &[], Platform::Linux),
        "/r/h/s/$MISSING/~x/skills"
    );
    let tilde = &[("HERMES_HOME", "~/.h")];
    assert_eq!(
        global(AgentId::HermesAgent, tilde, &[], Platform::Linux),
        "/home/u/.h/skills"
    );
    let other_user = &[("HERMES_HOME", "~bob/h")];
    assert_eq!(
        global(AgentId::HermesAgent, other_user, &[], Platform::Linux),
        "~bob/h/skills"
    );
    let percent = &[("HERMES_HOME", "%BASE%/x"), ("BASE", "/b")];
    assert_eq!(
        global(AgentId::HermesAgent, percent, &[], Platform::Windows),
        "/b/x/skills"
    );
    assert_eq!(
        global(AgentId::HermesAgent, percent, &[], Platform::Linux),
        "%BASE%/x/skills"
    );
}

#[test]
fn reasonix_home_overrides_and_windows_roaming() {
    let machine_for = |env: &[(&str, &str)], platform| {
        let env = env_of(env);
        let fs = FakeFs::default();
        machine(&env, &fs, platform).reasonix_home()
    };
    assert_eq!(machine_for(&[], Platform::Linux), Path::new("/home/u/.reasonix"));
    assert_eq!(
        machine_for(&[], Platform::Windows),
        Path::new("/home/u/AppData/Roaming/reasonix")
    );
    assert_eq!(
        machine_for(&[("APPDATA", "/ad")], Platform::Windows),
        Path::new("/ad/reasonix")
    );
    assert_eq!(
        machine_for(&[("REASONIX_HOME", " /rx "), ("APPDATA", "/ad")], Platform::Windows),
        Path::new("/rx")
    );
}

#[test]
fn qwen_home_is_untrimmed_and_resolved_against_the_working_dir() {
    let qwen = |env: &[(&str, &str)]| {
        let env = env_of(env);
        let fs = FakeFs::default();
        machine(&env, &fs, Platform::Linux).qwen_home()
    };
    assert_eq!(qwen(&[]), Path::new("/home/u/.qwen"));
    assert_eq!(qwen(&[("QWEN_HOME", "")]), Path::new("/home/u/.qwen"));
    assert_eq!(qwen(&[("QWEN_HOME", "~/q")]), Path::new("/home/u/q"));
    assert_eq!(qwen(&[("QWEN_HOME", "rel/q")]), Path::new("/work/app/rel/q"));
    assert_eq!(qwen(&[("QWEN_HOME", " ")]), Path::new("/work/app/ "));
    assert_eq!(qwen(&[("QWEN_HOME", "$HOME/q")]), Path::new("/work/app/$HOME/q"));
}

#[test]
fn eve_requires_an_agent_dir_and_the_eve_dependency() {
    let env = env_of(&[]);
    let check = |manifest: Option<&str>, dirs: &[&str]| {
        let fs = FakeFs::with_dirs(dirs);
        if let Some(manifest) = manifest {
            fs.add_file("/work/app/package.json", manifest);
        }
        machine(&env, &fs, Platform::Linux).eve_project_present(Path::new("/work/app"))
    };
    let dirs = ["/work/app/agent"];
    assert!(check(Some(r#"{"dependencies":{"eve":"^1"}}"#), &dirs));
    assert!(check(Some(r#"{"devDependencies":{"eve":"latest"}}"#), &dirs));
    assert!(!check(Some(r#"{"dependencies":{"eve":""}}"#), &dirs));
    assert!(!check(Some(r#"{"dependencies":{"other":"1"}}"#), &dirs));
    assert!(!check(Some("not json"), &dirs));
    assert!(!check(None, &dirs));
    assert!(!check(Some(r#"{"dependencies":{"eve":"1"}}"#), &[]));
}
