use super::agent_id::AgentId;
use super::agent_spec::AgentSpec;
use super::constants::AGENT_COUNT;
use super::probe::Probe;
use super::skills_root::SkillsRoot;
use super::universal_visibility::UniversalVisibility;

pub static AGENTS: [AgentSpec; AGENT_COUNT] = [
    AgentSpec::new(AgentId::AiderDesk, "aider-desk", "AiderDesk", ".aider-desk/skills")
        .global(SkillsRoot::Home(".aider-desk/skills"))
        .detect(&[Probe::Home(".aider-desk")]),
    AgentSpec::new(AgentId::Amp, "amp", "Amp", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_global(&[SkillsRoot::ConfigHome("agents/skills")])
        .detect(&[Probe::ConfigHome("amp")]),
    AgentSpec::new(AgentId::Antigravity, "antigravity", "Antigravity", ".agents/skills")
        .global(SkillsRoot::Home(".gemini/config/skills"))
        .detect(&[
            Probe::Home(".gemini/antigravity"),
            Probe::Home(".gemini/antigravity-ide"),
            Probe::Home(".gemini/config/skills"),
            Probe::Home(".gemini/config/config.json"),
        ])
        .global_ignores_canonical()
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(
        AgentId::AntigravityCli,
        "antigravity-cli",
        "Antigravity CLI",
        ".agents/skills",
    )
    .global(SkillsRoot::Home(".agents/skills"))
    .legacy_global(&[SkillsRoot::Home(".gemini/config/skills")])
    .detect(&[Probe::Home(".gemini/antigravity-cli")])
    .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Astrbot, "astrbot", "AstrBot", "data/skills")
        .global(SkillsRoot::Home(".astrbot/data/skills"))
        .detect(&[
            Probe::EnvSet("ASTRBOT_ROOT"),
            Probe::Home(".astrbot"),
            Probe::Project("astrbot"),
            Probe::Project("data/plugins"),
        ])
        .project_markers(&[Probe::Project("astrbot"), Probe::Project("data/plugins")]),
    AgentSpec::new(
        AgentId::AutohandCode,
        "autohand-code",
        "Autohand Code CLI",
        ".agents/skills",
    )
    .global(SkillsRoot::Home(".agents/skills"))
    .legacy_project(&[".autohand/skills"])
    .legacy_global(&[SkillsRoot::EnvHomeSkills {
        var: "AUTOHAND_HOME",
        fallback: ".autohand",
    }])
    .detect(&[Probe::EnvHome {
        var: "AUTOHAND_HOME",
        fallback: ".autohand",
    }])
    .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Augment, "augment", "Augment", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".augment/skills"])
        .legacy_global(&[SkillsRoot::Home(".augment/skills")])
        .detect(&[Probe::Home(".augment")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Bob, "bob", "IBM Bob", ".bob/skills")
        .global(SkillsRoot::Home(".bob/skills"))
        .detect(&[Probe::Home(".bob")]),
    AgentSpec::new(AgentId::ClaudeCode, "claude-code", "Claude Code", ".claude/skills")
        .global(SkillsRoot::EnvHomeSkills {
            var: "CLAUDE_CONFIG_DIR",
            fallback: ".claude",
        })
        .detect(&[Probe::EnvHome {
            var: "CLAUDE_CONFIG_DIR",
            fallback: ".claude",
        }])
        .creates_project_dir_by_default()
        .use_command("claude"),
    AgentSpec::new(AgentId::Openclaw, "openclaw", "OpenClaw", ".agents/skills")
        .global(SkillsRoot::OpenClaw)
        .detect(&[Probe::OpenClawRoot])
        .global_ignores_canonical()
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Cline, "cline", "Cline", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".cline/skills"])
        .legacy_global(&[SkillsRoot::Home(".cline/skills")])
        .detect(&[Probe::Home(".cline")]),
    AgentSpec::new(
        AgentId::CodeartsAgent,
        "codearts-agent",
        "CodeArts Agent",
        ".codeartsdoer/skills",
    )
    .global(SkillsRoot::Home(".codeartsdoer/skills"))
    .detect(&[Probe::Home(".codeartsdoer")]),
    AgentSpec::new(AgentId::Codebuddy, "codebuddy", "CodeBuddy", ".codebuddy/skills")
        .global(SkillsRoot::Home(".codebuddy/skills"))
        .detect(&[Probe::Project(".codebuddy"), Probe::Home(".codebuddy")]),
    AgentSpec::new(AgentId::Codemaker, "codemaker", "Codemaker", ".codemaker/skills")
        .global(SkillsRoot::Home(".codemaker/skills"))
        .detect(&[Probe::Home(".codemaker")]),
    AgentSpec::new(AgentId::Codestudio, "codestudio", "Code Studio", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".codestudio/skills"])
        .legacy_global(&[SkillsRoot::Home(".codestudio/skills")])
        .detect(&[Probe::Home(".codestudio")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Codex, "codex", "Codex", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".codex/skills"])
        .legacy_global(&[SkillsRoot::EnvHomeSkills {
            var: "CODEX_HOME",
            fallback: ".codex",
        }])
        .detect(&[
            Probe::EnvHome {
                var: "CODEX_HOME",
                fallback: ".codex",
            },
            Probe::Absolute("/etc/codex"),
        ])
        .use_command("codex"),
    AgentSpec::new(AgentId::CommandCode, "command-code", "Command Code", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".commandcode/skills"])
        .legacy_global(&[SkillsRoot::Home(".commandcode/skills")])
        .detect(&[Probe::Home(".commandcode")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Continue, "continue", "Continue", ".continue/skills")
        .global(SkillsRoot::Home(".continue/skills"))
        .detect(&[Probe::Project(".continue"), Probe::Home(".continue")]),
    AgentSpec::new(AgentId::Cortex, "cortex", "Cortex Code", ".agents/skills")
        .global(SkillsRoot::Home(".snowflake/cortex/skills"))
        .legacy_project(&[".cortex/skills"])
        .detect(&[Probe::Home(".snowflake/cortex")])
        .global_ignores_canonical()
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Crush, "crush", "Crush", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".crush/skills"])
        .legacy_global(&[SkillsRoot::Home(".config/crush/skills")])
        .detect(&[Probe::Home(".config/crush")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Cursor, "cursor", "Cursor", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_global(&[SkillsRoot::Home(".cursor/skills")])
        .detect(&[Probe::Home(".cursor")]),
    AgentSpec::new(AgentId::Deepagents, "deepagents", "Deep Agents", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_global(&[SkillsRoot::Home(".deepagents/agent/skills")])
        .detect(&[Probe::Home(".deepagents")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Devin, "devin", "Devin for Terminal", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".devin/skills"])
        .legacy_global(&[SkillsRoot::ConfigHome("devin/skills")])
        .detect(&[Probe::ConfigHome("devin")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Dexto, "dexto", "Dexto", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .detect(&[Probe::Home(".dexto")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Droid, "droid", "Droid", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".factory/skills"])
        .legacy_global(&[SkillsRoot::Home(".factory/skills")])
        .detect(&[Probe::Home(".factory")]),
    AgentSpec::new(AgentId::Eve, "eve", "Eve", "agent/skills")
        .detect(&[Probe::EveProject])
        .project_markers(&[Probe::EveProject])
        .eve_traits(),
    AgentSpec::new(AgentId::Firebender, "firebender", "Firebender", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_global(&[SkillsRoot::Home(".firebender/skills")])
        .detect(&[Probe::Home(".firebender")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Forgecode, "forgecode", "ForgeCode", ".forge/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_global(&[SkillsRoot::Home(".forge/skills")])
        .detect(&[Probe::Home(".forge")]),
    AgentSpec::new(AgentId::Fx, "fx", "fx", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .detect(&[Probe::Home(".fx")]),
    AgentSpec::new(AgentId::GeminiCli, "gemini-cli", "Gemini CLI", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_global(&[SkillsRoot::Home(".gemini/skills")])
        .detect(&[Probe::Home(".gemini")]),
    AgentSpec::new(
        AgentId::GithubCopilot,
        "github-copilot",
        "GitHub Copilot",
        ".agents/skills",
    )
    .global(SkillsRoot::Home(".agents/skills"))
    .legacy_project(&[".github/skills"])
    .legacy_global(&[SkillsRoot::Home(".copilot/skills")])
    .detect(&[Probe::Home(".copilot")]),
    AgentSpec::new(AgentId::Goose, "goose", "Goose", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".goose/skills"])
        .legacy_global(&[SkillsRoot::ConfigHome("goose/skills")])
        .detect(&[Probe::ConfigHome("goose")]),
    AgentSpec::new(AgentId::Grok, "grok", "Grok Build", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".grok/skills"])
        .legacy_global(&[SkillsRoot::EnvHomeSkills {
            var: "GROK_HOME",
            fallback: ".grok",
        }])
        .detect(&[Probe::EnvHome {
            var: "GROK_HOME",
            fallback: ".grok",
        }])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::HermesAgent, "hermes-agent", "Hermes Agent", ".agents/skills")
        .global(SkillsRoot::Hermes)
        .legacy_project(&[".hermes/skills"])
        .detect(&[Probe::HermesHome])
        .global_ignores_canonical()
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(
        AgentId::InferenceSh,
        "inference-sh",
        "inference.sh",
        ".inferencesh/skills",
    )
    .global(SkillsRoot::Home(".inferencesh/skills"))
    .detect(&[Probe::Home(".inferencesh")]),
    AgentSpec::new(AgentId::Jazz, "jazz", "Jazz", ".jazz/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_global(&[SkillsRoot::Home(".jazz/skills")])
        .detect(&[Probe::Home(".jazz"), Probe::Project(".jazz")]),
    AgentSpec::new(AgentId::Junie, "junie", "Junie", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".junie/skills"])
        .legacy_global(&[SkillsRoot::Home(".junie/skills")])
        .detect(&[Probe::Home(".junie")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Kilo, "kilo", "Kilo Code", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".kilo/skills", ".kilocode/skills"])
        .legacy_global(&[SkillsRoot::Home(".kilo/skills"), SkillsRoot::Home(".kilocode/skills")])
        .detect(&[Probe::Home(".kilo"), Probe::Home(".kilocode")]),
    AgentSpec::new(AgentId::Kimchi, "kimchi", "Kimchi", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".kimchi/skills"])
        .legacy_global(&[SkillsRoot::Home(".config/kimchi/harness/skills")])
        .detect(&[Probe::Home(".config/kimchi")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::KimiCodeCli, "kimi-code-cli", "Kimi Code CLI", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .detect(&[Probe::Home(".kimi-code"), Probe::Home(".kimi")]),
    AgentSpec::new(AgentId::KiroCli, "kiro-cli", "Kiro CLI", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".kiro/skills"])
        .legacy_global(&[SkillsRoot::Home(".kiro/skills")])
        .detect(&[Probe::Home(".kiro")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Kode, "kode", "Kode", ".kode/skills")
        .global(SkillsRoot::Home(".kode/skills"))
        .detect(&[Probe::Home(".kode")]),
    AgentSpec::new(AgentId::Lingma, "lingma", "Lingma", ".lingma/skills")
        .global(SkillsRoot::Home(".lingma/skills"))
        .detect(&[Probe::Home(".lingma")]),
    AgentSpec::new(AgentId::Loaf, "loaf", "Loaf", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .detect(&[Probe::Home(".loaf")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Mcpjam, "mcpjam", "MCPJam", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".mcpjam/skills"])
        .legacy_global(&[SkillsRoot::Home(".mcpjam/skills")])
        .detect(&[Probe::Home(".mcpjam")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::MinimaxCode, "minimax-code", "MiniMax Code", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".minimax/skills"])
        .legacy_global(&[SkillsRoot::Home(".minimax/skills")])
        .detect(&[
            Probe::Home(".minimax"),
            Probe::Absolute("/Applications/MiniMax Code.app"),
        ])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::MistralVibe, "mistral-vibe", "Mistral Vibe", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".vibe/skills"])
        .legacy_global(&[SkillsRoot::EnvHomeSkills {
            var: "VIBE_HOME",
            fallback: ".vibe",
        }])
        .detect(&[Probe::EnvHome {
            var: "VIBE_HOME",
            fallback: ".vibe",
        }])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Moxby, "moxby", "Moxby", ".moxby/skills")
        .global(SkillsRoot::Home(".moxby/skills"))
        .detect(&[Probe::Home(".moxby")]),
    AgentSpec::new(AgentId::Mux, "mux", "Mux", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".mux/skills"])
        .legacy_global(&[SkillsRoot::Home(".mux/skills")])
        .detect(&[Probe::Home(".mux")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Opencode, "opencode", "OpenCode", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".opencode/skills"])
        .legacy_global(&[SkillsRoot::ConfigHome("opencode/skills")])
        .detect(&[Probe::ConfigHome("opencode")]),
    AgentSpec::new(AgentId::Openhands, "openhands", "OpenHands", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".openhands/skills"])
        .legacy_global(&[SkillsRoot::Home(".openhands/skills")])
        .detect(&[Probe::Home(".openhands")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Ona, "ona", "Ona", ".agents/skills")
        .global(SkillsRoot::Home(".ona/skills"))
        .legacy_project(&[".ona/skills"])
        .detect(&[Probe::Home(".ona")])
        .global_ignores_canonical()
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Pi, "pi", "Pi", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".pi/skills"])
        .legacy_global(&[SkillsRoot::Home(".pi/agent/skills")])
        .detect(&[Probe::Home(".pi/agent")]),
    AgentSpec::new(
        AgentId::PositAssistant,
        "posit-assistant",
        "Posit Assistant",
        ".agents/skills",
    )
    .global(SkillsRoot::Home(".agents/skills"))
    .legacy_project(&[".posit/assistant/skills"])
    .legacy_global(&[SkillsRoot::Home(".posit/assistant/skills")])
    .detect(&[Probe::Home(".posit/assistant"), Probe::Home(".positai")])
    .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Qoder, "qoder", "Qoder", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".qoder/skills"])
        .legacy_global(&[SkillsRoot::Home(".qoder/skills")])
        .detect(&[Probe::Home(".qoder")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::QoderCn, "qoder-cn", "Qoder CN", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".qoder/skills"])
        .legacy_global(&[SkillsRoot::Home(".qoder-cn/skills")])
        .detect(&[Probe::Home(".qoder-cn")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::QwenCode, "qwen-code", "Qwen Code", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".qwen/skills"])
        .legacy_global(&[SkillsRoot::Qwen])
        .detect(&[Probe::QwenHome])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Replit, "replit", "Replit", ".agents/skills")
        .legacy_global(&[SkillsRoot::ConfigHome("agents/skills")])
        .detect(&[Probe::Project(".replit")])
        .universal_visibility(UniversalVisibility::Hidden)
        .excluded_from_find_skills(),
    AgentSpec::new(AgentId::Reasonix, "reasonix", "Reasonix", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".reasonix/skills"])
        .legacy_global(&[SkillsRoot::Reasonix])
        .detect(&[Probe::ReasonixHome])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Rovodev, "rovodev", "Rovo Dev", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".rovodev/skills"])
        .legacy_global(&[SkillsRoot::Home(".rovodev/skills")])
        .detect(&[Probe::Home(".rovo"), Probe::Home(".rovodev")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Roo, "roo", "Roo Code", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".roo/skills"])
        .legacy_global(&[SkillsRoot::Home(".roo/skills")])
        .detect(&[Probe::Home(".roo")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::SarvamCode, "sarvam-code", "Sarvam Code", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .detect(&[Probe::EnvHome {
            var: "SARVAM_HOME",
            fallback: ".sarvam",
        }])
        .universal_visibility(UniversalVisibility::ListedOnly)
        .use_command("sarvam-code"),
    AgentSpec::new(AgentId::TabnineCli, "tabnine-cli", "Tabnine CLI", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".tabnine/agent/skills"])
        .legacy_global(&[SkillsRoot::Home(".tabnine/agent/skills")])
        .detect(&[Probe::Home(".tabnine")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Terramind, "terramind", "Terramind", ".terramind/skills")
        .global(SkillsRoot::Home(".terramind/skills"))
        .detect(&[Probe::Home(".terramind")]),
    AgentSpec::new(AgentId::Tinycloud, "tinycloud", "Tinycloud", ".tinycloud/skills")
        .global(SkillsRoot::Home(".tinycloud/skills"))
        .detect(&[Probe::Home(".tinycloud")]),
    AgentSpec::new(AgentId::Trae, "trae", "Trae", ".trae/skills")
        .global(SkillsRoot::Home(".trae/skills"))
        .detect(&[Probe::Home(".trae")]),
    AgentSpec::new(AgentId::TraeCn, "trae-cn", "Trae CN", ".trae/skills")
        .global(SkillsRoot::Home(".trae-cn/skills"))
        .detect(&[Probe::Home(".trae-cn")]),
    AgentSpec::new(AgentId::Warp, "warp", "Warp", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .detect(&[Probe::Home(".warp")]),
    AgentSpec::new(AgentId::Windsurf, "windsurf", "Windsurf", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".windsurf/skills"])
        .legacy_global(&[SkillsRoot::Home(".codeium/windsurf/skills")])
        .detect(&[Probe::Home(".codeium/windsurf")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Zed, "zed", "Zed", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .detect(&[
            Probe::ConfigHome("zed"),
            Probe::EnvDir {
                var: "APPDATA",
                child: "Zed",
            },
            Probe::EnvDir {
                var: "FLATPAK_XDG_CONFIG_HOME",
                child: "zed",
            },
        ]),
    AgentSpec::new(AgentId::Zcode, "zcode", "ZCode", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".zcode/skills"])
        .legacy_global(&[SkillsRoot::Home(".zcode/skills")])
        .detect(&[Probe::Home(".zcode"), Probe::Absolute("/Applications/ZCode.app")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Zencoder, "zencoder", "Zencoder", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".zencoder/skills"])
        .legacy_global(&[SkillsRoot::Home(".zencoder/skills")])
        .detect(&[Probe::Home(".zencoder")]),
    AgentSpec::new(AgentId::Zenflow, "zenflow", "Zenflow", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".zencoder/skills"])
        .legacy_global(&[SkillsRoot::Home(".zencoder/skills")])
        .detect(&[Probe::Home(".zencoder")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Neovate, "neovate", "Neovate", ".neovate/skills")
        .global(SkillsRoot::Home(".neovate/skills"))
        .detect(&[Probe::Home(".neovate")]),
    AgentSpec::new(AgentId::Pochi, "pochi", "Pochi", ".agents/skills")
        .global(SkillsRoot::Home(".agents/skills"))
        .legacy_project(&[".pochi/skills"])
        .legacy_global(&[SkillsRoot::Home(".pochi/skills")])
        .detect(&[Probe::Home(".pochi")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Promptscript, "promptscript", "PromptScript", ".agents/skills")
        .detect(&[Probe::Project(".promptscript"), Probe::Project("promptscript.yaml")])
        .universal_visibility(UniversalVisibility::ListedOnly),
    AgentSpec::new(AgentId::Adal, "adal", "AdaL", ".adal/skills")
        .global(SkillsRoot::Home(".adal/skills"))
        .detect(&[Probe::Home(".adal")]),
    AgentSpec::new(AgentId::Universal, "universal", "Universal", ".agents/skills")
        .global(SkillsRoot::ConfigHome("agents/skills"))
        .detect(&[])
        .universal_visibility(UniversalVisibility::Hidden),
];

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
