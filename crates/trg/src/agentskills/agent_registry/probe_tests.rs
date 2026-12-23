use crate::agentskills::agent_registry::agent_id::AgentId;
use crate::agentskills::agent_registry::platform::Platform;
use crate::agentskills::agent_registry::testutil::{env_of, machine, FakeFs, CWD};
use std::path::Path;

fn installed(agent: AgentId, env: &[(&str, &str)], dirs: &[&str], platform: Platform) -> bool {
    let env = env_of(env);
    let fs = FakeFs::with_dirs(dirs);
    agent.spec().is_installed(&machine(&env, &fs, platform), Path::new(CWD))
}

fn linux(agent: AgentId, dirs: &[&str]) -> bool {
    installed(agent, &[], dirs, Platform::Linux)
}

#[test]
fn simple_home_marker_agents() {
    assert!(linux(AgentId::Cursor, &["/home/u/.cursor"]));
    assert!(!linux(AgentId::Cursor, &["/work/app/.cursor"]));
    assert!(linux(AgentId::Pi, &["/home/u/.pi/agent"]));
    assert!(!linux(AgentId::Pi, &["/home/u/.pi"]));
    assert!(linux(AgentId::Windsurf, &["/home/u/.codeium/windsurf"]));
    assert!(linux(AgentId::Cortex, &["/home/u/.snowflake/cortex"]));
    assert!(linux(AgentId::Crush, &["/home/u/.config/crush"]));
}

#[test]
fn universal_agent_is_never_detected() {
    assert!(!linux(
        AgentId::Universal,
        &["/home/u/.agents", "/home/u/.config/agents"]
    ));
}

#[test]
fn antigravity_detects_four_locations_but_not_gemini_skills() {
    for dir in [
        "/home/u/.gemini/antigravity",
        "/home/u/.gemini/antigravity-ide",
        "/home/u/.gemini/config/skills",
        "/home/u/.gemini/config/config.json",
    ] {
        assert!(linux(AgentId::Antigravity, &[dir]), "{dir}");
    }
    assert!(!linux(AgentId::Antigravity, &["/home/u/.gemini/skills"]));
    assert!(linux(AgentId::AntigravityCli, &["/home/u/.gemini/antigravity-cli"]));
}

#[test]
fn xdg_based_agents_follow_the_config_home() {
    assert!(linux(AgentId::Opencode, &["/home/u/.config/opencode"]));
    assert!(!installed(
        AgentId::Opencode,
        &[("XDG_CONFIG_HOME", "/x")],
        &["/home/u/.config/opencode"],
        Platform::Linux
    ));
    assert!(installed(
        AgentId::Goose,
        &[("XDG_CONFIG_HOME", "/x")],
        &["/x/goose"],
        Platform::Linux
    ));
    assert!(linux(AgentId::Amp, &["/home/u/.config/amp"]));
    assert!(linux(AgentId::Devin, &["/home/u/.config/devin"]));
}

#[test]
fn crush_and_kimchi_ignore_xdg() {
    let xdg = &[("XDG_CONFIG_HOME", "/x")];
    assert!(installed(
        AgentId::Kimchi,
        xdg,
        &["/home/u/.config/kimchi"],
        Platform::Linux
    ));
    assert!(!installed(AgentId::Kimchi, xdg, &["/x/kimchi"], Platform::Linux));
    assert!(installed(
        AgentId::Crush,
        xdg,
        &["/home/u/.config/crush"],
        Platform::Linux
    ));
}

#[test]
fn zed_checks_config_home_appdata_and_flatpak() {
    assert!(linux(AgentId::Zed, &["/home/u/.config/zed"]));
    assert!(installed(
        AgentId::Zed,
        &[("APPDATA", "/ad")],
        &["/ad/Zed"],
        Platform::Linux
    ));
    assert!(!installed(
        AgentId::Zed,
        &[("APPDATA", " ")],
        &["/Zed"],
        Platform::Linux
    ));
    assert!(installed(
        AgentId::Zed,
        &[("FLATPAK_XDG_CONFIG_HOME", "/fp")],
        &["/fp/zed"],
        Platform::Linux
    ));
    assert!(!linux(AgentId::Zed, &[]));
}

#[test]
fn application_bundle_agents() {
    assert!(linux(AgentId::Zcode, &["/home/u/.zcode"]));
    assert!(linux(AgentId::Zcode, &["/Applications/ZCode.app"]));
    assert!(linux(AgentId::MinimaxCode, &["/Applications/MiniMax Code.app"]));
    assert!(linux(AgentId::MinimaxCode, &["/home/u/.minimax"]));
    assert!(linux(AgentId::PositAssistant, &["/home/u/.posit/assistant"]));
    assert!(linux(AgentId::PositAssistant, &["/home/u/.positai"]));
    assert!(!linux(AgentId::PositAssistant, &["/home/u/.posit"]));
}

#[test]
fn legacy_alias_dirs_still_detect() {
    assert!(linux(AgentId::Kilo, &["/home/u/.kilocode"]));
    assert!(linux(AgentId::Kilo, &["/home/u/.kilo"]));
    assert!(linux(AgentId::Rovodev, &["/home/u/.rovo"]));
    assert!(linux(AgentId::Rovodev, &["/home/u/.rovodev"]));
    assert!(linux(AgentId::KimiCodeCli, &["/home/u/.kimi"]));
    assert!(linux(AgentId::KimiCodeCli, &["/home/u/.kimi-code"]));
}

#[test]
fn project_or_home_agents() {
    for agent in [AgentId::Codebuddy, AgentId::Continue, AgentId::Jazz] {
        let dot = format!(".{}", agent.slug());
        assert!(linux(agent, &[&format!("/work/app/{dot}")]), "{}", agent.slug());
        assert!(linux(agent, &[&format!("/home/u/{dot}")]), "{}", agent.slug());
        assert!(!linux(agent, &[]), "{}", agent.slug());
    }
}

#[test]
fn project_marker_agents() {
    assert!(linux(AgentId::Replit, &["/work/app/.replit"]));
    assert!(!linux(AgentId::Replit, &["/home/u/.replit"]));
    assert!(linux(AgentId::Promptscript, &["/work/app/.promptscript"]));
    assert!(linux(AgentId::Promptscript, &["/work/app/promptscript.yaml"]));
}

#[test]
fn env_home_agents_follow_their_variable() {
    for (agent, var, fallback) in [
        (AgentId::Grok, "GROK_HOME", ".grok"),
        (AgentId::MistralVibe, "VIBE_HOME", ".vibe"),
        (AgentId::SarvamCode, "SARVAM_HOME", ".sarvam"),
        (AgentId::AutohandCode, "AUTOHAND_HOME", ".autohand"),
        (AgentId::ClaudeCode, "CLAUDE_CONFIG_DIR", ".claude"),
        (AgentId::Codex, "CODEX_HOME", ".codex"),
    ] {
        assert!(linux(agent, &[&format!("/home/u/{fallback}")]), "{var}");
        assert!(
            installed(agent, &[(var, "/custom")], &["/custom"], Platform::Linux),
            "{var}"
        );
        assert!(
            !installed(
                agent,
                &[(var, "/custom")],
                &[&format!("/home/u/{fallback}")],
                Platform::Linux
            ),
            "{var}"
        );
    }
    assert!(linux(AgentId::Codex, &["/etc/codex"]));
}

#[test]
fn astrbot_detection_and_project_markers() {
    let astrbot = AgentId::Astrbot.spec();
    let check = |env: &[(&str, &str)], dirs: &[&str]| {
        let env = env_of(env);
        let fs = FakeFs::with_dirs(dirs);
        let machine = machine(&env, &fs, Platform::Linux);
        (
            astrbot.is_installed(&machine, Path::new(CWD)),
            astrbot.has_project_marker(&machine, Path::new(CWD)),
        )
    };
    assert_eq!(check(&[], &[]), (false, Some(false)));
    assert_eq!(check(&[("ASTRBOT_ROOT", " /x ")], &[]), (true, Some(false)));
    assert_eq!(check(&[("ASTRBOT_ROOT", "  ")], &[]), (false, Some(false)));
    assert_eq!(check(&[], &["/home/u/.astrbot"]), (true, Some(false)));
    assert_eq!(check(&[], &["/work/app/astrbot"]), (true, Some(true)));
    assert_eq!(check(&[], &["/work/app/data/plugins"]), (true, Some(true)));
    assert_eq!(check(&[], &["/work/app/data"]), (false, Some(false)));
    assert_eq!(
        AgentId::Cursor.spec().has_project_marker(
            &machine(&env_of(&[]), &FakeFs::default(), Platform::Linux),
            Path::new(CWD)
        ),
        None
    );
}

#[test]
fn active_profile_agents_detect_the_resolved_home() {
    assert!(installed(
        AgentId::Openclaw,
        &[],
        &["/home/u/.moltbot"],
        Platform::Linux
    ));
    assert!(installed(
        AgentId::Openclaw,
        &[("OPENCLAW_STATE_DIR", "/s")],
        &["/s"],
        Platform::Linux
    ));
    assert!(!installed(
        AgentId::Openclaw,
        &[("OPENCLAW_STATE_DIR", "/s")],
        &["/home/u/.openclaw"],
        Platform::Linux
    ));
    assert!(installed(
        AgentId::HermesAgent,
        &[("HERMES_HOME", "/hh")],
        &["/hh"],
        Platform::Linux
    ));
    assert!(!installed(
        AgentId::HermesAgent,
        &[("HERMES_HOME", "/hh")],
        &["/home/u/.hermes"],
        Platform::Linux
    ));
    assert!(installed(
        AgentId::QwenCode,
        &[("QWEN_HOME", "/qq")],
        &["/qq"],
        Platform::Linux
    ));
    assert!(installed(
        AgentId::Reasonix,
        &[],
        &["/home/u/.reasonix"],
        Platform::MacOs
    ));
    assert!(installed(
        AgentId::Reasonix,
        &[("APPDATA", "/ad")],
        &["/ad/reasonix"],
        Platform::Windows
    ));
    assert!(!installed(
        AgentId::Reasonix,
        &[("APPDATA", "/ad")],
        &["/home/u/.reasonix"],
        Platform::Windows
    ));
}

#[test]
fn eve_is_detected_from_the_project_manifest() {
    let env = env_of(&[]);
    let fs = FakeFs::with_dirs(&["/work/app/agent"]);
    fs.add_file("/work/app/package.json", r#"{"dependencies":{"eve":"1"}}"#);
    let machine = machine(&env, &fs, Platform::Linux);
    assert!(AgentId::Eve.spec().is_installed(&machine, Path::new(CWD)));
    assert_eq!(
        AgentId::Eve.spec().has_project_marker(&machine, Path::new(CWD)),
        Some(true)
    );
}
