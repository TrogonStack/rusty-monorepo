use super::*;
use crate::agentskills::agent_registry::platform::Platform;
use crate::agentskills::agent_registry::testutil::{env_of, machine, FakeFs, CWD};
use std::path::Path;

const SLUGS: &str = include_str!("testdata/agent_slugs.txt");

#[test]
fn ids_follow_upstream_order_and_are_dense() {
    let expected: Vec<&str> = SLUGS.lines().collect();
    let actual: Vec<&str> = AgentId::all().map(AgentId::slug).collect();
    assert_eq!(actual, expected);
    assert_eq!(expected.len(), 78);
    for (index, spec) in AGENTS.iter().enumerate() {
        assert_eq!(spec.id as usize, index, "{}", spec.slug);
    }
}

#[test]
fn from_slug_is_an_exact_match_over_known_ids() {
    assert_eq!(AgentId::from_slug("claude-code"), Some(AgentId::ClaudeCode));
    for bogus in ["constructor", "__proto__", "kimi-cli", "Claude-Code", "", "toString"] {
        assert_eq!(AgentId::from_slug(bogus), None, "{bogus}");
    }
}

#[test]
fn universal_agents_are_those_using_the_canonical_project_dir() {
    for spec in &AGENTS {
        assert_eq!(spec.is_universal(), spec.project_skills_dir == ".agents/skills");
    }
    assert!(AgentId::Codex.spec().is_universal());
    assert!(!AgentId::ClaudeCode.spec().is_universal());
    assert!(!non_universal_agents().contains(&AgentId::Codex));
    assert!(non_universal_agents().contains(&AgentId::Forgecode));
}

#[test]
fn universal_listing_hides_replit_and_the_universal_agent() {
    let listed = universal_agents();
    assert!(!listed.contains(&AgentId::Replit));
    assert!(!listed.contains(&AgentId::Universal));
    assert!(listed.contains(&AgentId::Codex));
    assert!(listed.contains(&AgentId::Antigravity));
}

#[test]
fn visible_universal_agents_exclude_unprompted_ones() {
    let visible = visible_universal_agents();
    assert!(visible.contains(&AgentId::Amp));
    assert!(visible.contains(&AgentId::Codex));
    assert!(!visible.contains(&AgentId::Antigravity));
    assert!(!visible.contains(&AgentId::Grok));
    assert!(!visible.contains(&AgentId::Replit));
}

#[test]
fn global_support_matches_upstream() {
    let unsupported: Vec<AgentId> = AgentId::all()
        .filter(|agent| !agent.spec().supports_global_install())
        .collect();
    assert_eq!(unsupported, vec![AgentId::Eve, AgentId::Replit, AgentId::Promptscript]);
}

#[test]
fn only_some_agents_stop_reading_the_canonical_dir_globally() {
    let not_canonical: Vec<AgentId> = AgentId::all()
        .filter(|agent| agent.spec().is_universal() && agent.spec().supports_global_install())
        .filter(|agent| !agent.spec().reads_canonical_globally())
        .collect();
    assert_eq!(
        not_canonical,
        vec![
            AgentId::Antigravity,
            AgentId::Openclaw,
            AgentId::Cortex,
            AgentId::HermesAgent,
            AgentId::Ona
        ]
    );
    assert!(!AgentId::Replit.spec().reads_canonical_globally());
    assert!(AgentId::Universal.spec().reads_canonical_globally());
    assert!(AgentId::Forgecode.spec().reads_canonical_globally());
    assert!(AgentId::Jazz.spec().reads_canonical_globally());
    assert!(!AgentId::ClaudeCode.spec().reads_canonical_globally());
}

#[test]
fn use_command_agents_are_claude_codex_and_sarvam() {
    assert_eq!(
        use_supported_agents(),
        vec![AgentId::ClaudeCode, AgentId::Codex, AgentId::SarvamCode]
    );
    assert_eq!(AgentId::ClaudeCode.spec().use_command, Some("claude"));
}

#[test]
fn eve_is_the_only_agent_with_project_exclusive_traits() {
    assert_eq!(subagent_agents(), vec![AgentId::Eve]);
    assert_eq!(own_canonical_agents(), vec![AgentId::Eve]);
    assert!(AgentId::Eve.spec().project_exclusive);
    assert!(AgentId::Eve.spec().supports_flat_markdown_skill);
}

#[test]
fn only_claude_code_creates_its_project_dir_by_default() {
    let creators: Vec<AgentId> = AgentId::all()
        .filter(|agent| agent.spec().creates_project_dir_by_default)
        .collect();
    assert_eq!(creators, vec![AgentId::ClaudeCode]);
    let excluded: Vec<AgentId> = AgentId::all()
        .filter(|agent| agent.spec().excluded_from_find_skills)
        .collect();
    assert_eq!(excluded, vec![AgentId::Replit]);
}

#[test]
fn default_selection_is_claude_opencode_codex_grok() {
    assert_eq!(
        DEFAULT_SELECTED_AGENTS,
        [AgentId::ClaudeCode, AgentId::Opencode, AgentId::Codex, AgentId::Grok]
    );
    assert_eq!(UNIVERSAL_AGENT.slug(), "universal");
}

#[test]
fn project_skill_dirs_are_the_sorted_union_without_bare_skills() {
    let dirs = project_skill_dirs();
    let mut sorted = dirs.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(dirs, sorted);
    assert!(dirs.contains(&".agents/skills"));
    assert!(dirs.contains(&".kilocode/skills"));
    assert!(dirs.contains(&"agent/skills"));
    assert!(dirs.contains(&"data/skills"));
    assert!(!dirs.contains(&"skills"));
}

#[test]
fn base_dir_uses_the_canonical_dir_for_agents_that_read_it() {
    let env = env_of(&[]);
    let fs = FakeFs::default();
    let machine = machine(&env, &fs, Platform::Linux);
    let root = Path::new(CWD);
    assert_eq!(
        AgentId::Codex.spec().base_dir(&machine, SkillsScope::Project, root),
        Path::new("/work/app/.agents/skills")
    );
    assert_eq!(
        AgentId::Forgecode.spec().base_dir(&machine, SkillsScope::Project, root),
        Path::new("/work/app/.forge/skills")
    );
    assert_eq!(
        AgentId::Forgecode.spec().base_dir(&machine, SkillsScope::Global, root),
        Path::new("/home/u/.agents/skills")
    );
    assert_eq!(
        AgentId::Jazz.spec().base_dir(&machine, SkillsScope::Project, root),
        Path::new("/work/app/.jazz/skills")
    );
    assert_eq!(
        AgentId::Jazz.spec().base_dir(&machine, SkillsScope::Global, root),
        Path::new("/home/u/.agents/skills")
    );
    for agent in [AgentId::Cortex, AgentId::HermesAgent, AgentId::Ona, AgentId::Openclaw] {
        let global = agent.spec().base_dir(&machine, SkillsScope::Global, root);
        assert_ne!(global, Path::new("/home/u/.agents/skills"), "{}", agent.slug());
    }
    assert_eq!(
        AgentId::Eve.spec().base_dir(&machine, SkillsScope::Global, root),
        Path::new("/home/u/agent/skills")
    );
}

#[test]
fn claude_code_global_dir_follows_the_config_dir_variable() {
    let fs = FakeFs::default();
    let plain = env_of(&[]);
    assert_eq!(
        AgentId::ClaudeCode
            .spec()
            .global_dir(&machine(&plain, &fs, Platform::Linux)),
        Some(Path::new("/home/u/.claude/skills").to_path_buf())
    );
    let custom = env_of(&[("CLAUDE_CONFIG_DIR", "/custom/claude")]);
    assert_eq!(
        AgentId::ClaudeCode
            .spec()
            .global_dir(&machine(&custom, &fs, Platform::Linux)),
        Some(Path::new("/custom/claude/skills").to_path_buf())
    );
}

#[test]
fn universal_agent_global_dir_honours_xdg_config_home() {
    let fs = FakeFs::default();
    let plain = env_of(&[]);
    assert_eq!(
        AgentId::Universal
            .spec()
            .global_dir(&machine(&plain, &fs, Platform::Linux)),
        Some(Path::new("/home/u/.config/agents/skills").to_path_buf())
    );
    let xdg = env_of(&[("XDG_CONFIG_HOME", " /xdg ")]);
    assert_eq!(
        AgentId::Universal
            .spec()
            .global_dir(&machine(&xdg, &fs, Platform::Linux)),
        Some(Path::new("/xdg/agents/skills").to_path_buf())
    );
}

#[test]
fn project_only_agents_have_no_global_dir() {
    let env = env_of(&[]);
    let fs = FakeFs::default();
    let machine = machine(&env, &fs, Platform::Linux);
    for agent in [AgentId::Eve, AgentId::Replit, AgentId::Promptscript] {
        assert_eq!(agent.spec().global_dir(&machine), None);
    }
    let map = skills_dir_map(&machine, SkillsScope::Global, Path::new(CWD));
    assert_eq!(map.len(), 75);
    let project = skills_dir_map(&machine, SkillsScope::Project, Path::new(CWD));
    assert_eq!(project.len(), 78);
}

#[test]
fn legacy_project_dirs_match_upstream_samples() {
    assert_eq!(
        AgentId::Kilo.spec().legacy_project_dirs,
        [".kilo/skills", ".kilocode/skills"]
    );
    assert_eq!(AgentId::GithubCopilot.spec().legacy_project_dirs, [".github/skills"]);
    assert_eq!(AgentId::QoderCn.spec().legacy_project_dirs, [".qoder/skills"]);
    assert_eq!(AgentId::Droid.spec().legacy_project_dirs, [".factory/skills"]);
    assert!(AgentId::Cursor.spec().legacy_project_dirs.is_empty());
}

#[test]
fn migratable_dirs_exclude_active_dirs() {
    let env = env_of(&[]);
    let fs = FakeFs::default();
    let machine = machine(&env, &fs, Platform::Linux);
    let project = migratable_legacy_skills_dirs(&machine, SkillsScope::Project, Path::new(CWD));
    assert!(project.contains(&Path::new("/work/app/.kilocode/skills").to_path_buf()));
    assert!(!project.contains(&Path::new("/work/app/.agents/skills").to_path_buf()));
    assert!(!project.contains(&Path::new("/work/app/.trae/skills").to_path_buf()));
    let global = migratable_legacy_skills_dirs(&machine, SkillsScope::Global, Path::new(CWD));
    assert!(global.contains(&Path::new("/home/u/.codex/skills").to_path_buf()));
    assert!(global.contains(&Path::new("/home/u/.config/agents/skills").to_path_buf()));
    assert!(!global.contains(&Path::new("/home/u/.agents/skills").to_path_buf()));
    let mut sorted = global.clone();
    sorted.sort();
    assert_eq!(global, sorted);
}

#[test]
fn detect_installed_lists_agents_in_table_order() {
    let env = env_of(&[]);
    let fs = FakeFs::with_dirs(&["/home/u/.cursor", "/home/u/.claude", "/home/u/.aider-desk"]);
    let machine = machine(&env, &fs, Platform::Linux);
    assert_eq!(
        detect_installed(&machine, Path::new(CWD)),
        vec![AgentId::AiderDesk, AgentId::ClaudeCode, AgentId::Cursor]
    );
}

#[test]
fn eve_subagents_are_sorted_directory_names() {
    let env = env_of(&[]);
    let fs = FakeFs::with_dirs(&[
        "/work/app/agent/subagents",
        "/work/app/agent/subagents/zeta",
        "/work/app/agent/subagents/alpha",
    ]);
    fs.add_file("/work/app/agent/subagents/notes.md", "x");
    let present = machine(&env, &fs, Platform::Linux);
    assert_eq!(eve_subagents(&present, Path::new(CWD)), vec!["alpha", "zeta"]);
    let empty = FakeFs::default();
    let empty_machine = machine(&env, &empty, Platform::Linux);
    assert!(eve_subagents(&empty_machine, Path::new(CWD)).is_empty());
}
