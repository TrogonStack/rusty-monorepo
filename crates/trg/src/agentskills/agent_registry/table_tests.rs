use super::*;
use crate::agentskills::agent_registry::machine::Machine;
use crate::agentskills::agent_registry::platform::Platform;
use crate::agentskills::agent_registry::skills_scope::SkillsScope;
use crate::agentskills::agent_registry::testutil::{env_of, machine, FakeFs, CWD};
use std::path::Path;

const LINUX: &str = include_str!("testdata/paths_linux.txt");
const MACOS: &str = include_str!("testdata/paths_macos.txt");
const WINDOWS: &str = include_str!("testdata/paths_windows.txt");

fn render(platform: Platform) -> String {
    let env = env_of(&[("APPDATA", "/env/appdata"), ("LOCALAPPDATA", "/env/local")]);
    let fs = FakeFs::default();
    let machine: Machine<'_> = machine(&env, &fs, platform);
    let root = Path::new(CWD);
    let mut out = String::new();
    for spec in &AGENTS {
        let global = spec
            .skills_dir(&machine, SkillsScope::Global, root)
            .map_or_else(|| "-".to_string(), |p| p.display().to_string());
        let project = spec
            .skills_dir(&machine, SkillsScope::Project, root)
            .map_or_else(|| "-".to_string(), |p| p.display().to_string());
        let legacy_project: Vec<String> = spec.legacy_project_dirs.iter().map(|dir| dir.to_string()).collect();
        let legacy_global: Vec<String> = spec
            .legacy_global_dirs
            .iter()
            .map(|root| root.resolve(&machine).display().to_string())
            .collect();
        out.push_str(&format!(
            "{} | {} | project={} | global={} | legacy_project=[{}] | legacy_global=[{}]\n",
            spec.slug,
            spec.display_name,
            project,
            global,
            legacy_project.join(", "),
            legacy_global.join(", "),
        ));
    }
    out
}

#[test]
fn linux_paths_are_pinned() {
    assert_eq!(render(Platform::Linux), LINUX);
}

#[test]
fn macos_paths_are_pinned() {
    assert_eq!(render(Platform::MacOs), MACOS);
}

#[test]
fn windows_paths_are_pinned() {
    assert_eq!(render(Platform::Windows), WINDOWS);
}

#[test]
fn only_hermes_and_reasonix_differ_on_windows() {
    let differing: Vec<&str> = LINUX
        .lines()
        .zip(WINDOWS.lines())
        .filter(|(a, b)| a != b)
        .filter_map(|(a, _)| a.split(' ').next())
        .collect();
    assert_eq!(differing, vec!["hermes-agent", "reasonix"]);
    assert_eq!(LINUX, MACOS);
}

#[test]
fn table_has_one_entry_per_id() {
    assert_eq!(AGENTS.len(), AGENT_COUNT);
}
