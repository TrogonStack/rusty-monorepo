use std::time::Duration;

pub const AGENT_IDS: [&str; 78] = [
    "aider-desk",
    "amp",
    "antigravity",
    "antigravity-cli",
    "astrbot",
    "autohand-code",
    "augment",
    "bob",
    "claude-code",
    "openclaw",
    "cline",
    "codearts-agent",
    "codebuddy",
    "codemaker",
    "codestudio",
    "codex",
    "command-code",
    "continue",
    "cortex",
    "crush",
    "cursor",
    "deepagents",
    "devin",
    "dexto",
    "droid",
    "eve",
    "firebender",
    "forgecode",
    "fx",
    "gemini-cli",
    "github-copilot",
    "goose",
    "grok",
    "hermes-agent",
    "inference-sh",
    "jazz",
    "junie",
    "kilo",
    "kimchi",
    "kimi-code-cli",
    "kiro-cli",
    "kode",
    "lingma",
    "loaf",
    "mcpjam",
    "minimax-code",
    "mistral-vibe",
    "moxby",
    "mux",
    "opencode",
    "openhands",
    "ona",
    "pi",
    "posit-assistant",
    "qoder",
    "qoder-cn",
    "qwen-code",
    "replit",
    "reasonix",
    "rovodev",
    "roo",
    "sarvam-code",
    "tabnine-cli",
    "terramind",
    "tinycloud",
    "trae",
    "trae-cn",
    "warp",
    "windsurf",
    "zed",
    "zcode",
    "zencoder",
    "zenflow",
    "neovate",
    "pochi",
    "promptscript",
    "adal",
    "universal",
];

pub const MAX_CONFIG_FILE_BYTES: u64 = 262_144;

pub const MAX_INDEX_BYTES: u64 = 64 * 1024 * 1024;

pub const DEFAULT_MAX_INDEX_SIZE: &str = "1MiB";

pub const PROJECT_CONFIG_DIR: &str = ".config/trg";

pub const CONFIG_FILE_NAME: &str = "config.toml";

pub const SKILLS_TABLE: &str = "skills";

pub const LOCK_TIMEOUT: Duration = Duration::from_secs(10);

pub const LOCK_STALE_AFTER: Duration = Duration::from_secs(5);

pub const LOCK_POLL: Duration = Duration::from_millis(50);

pub const TOP_LEVEL: [&str; 13] = [
    "scope",
    "mode",
    "lockfile",
    "gitignore",
    "audit",
    "full_depth",
    "include_internal",
    "exclude",
    "duplicates",
    "symlinks",
    "git",
    "agents",
    "well_known",
];

pub const GLOBAL: &str = r#"# Skills settings for every project on this machine.
# Only the global config can set scope, audit and git.

[skills]
# scope = "project"      # 'project' or 'global'
# mode = "auto"          # 'auto', 'symlink', or 'copy'
# gitignore = "auto"     # 'auto', 'always', or false
# exclude = []           # skill names or glob patterns to leave out

# [skills.audit]
# enabled = true
# exclude = []           # owner/repo or owner/repo@skill

# [skills.git]
# submodules = "same-host"   # 'same-host' or 'all'

# [skills.agents]
# include = []
# exclude = []
# default = []

# [skills.well_known]
# max_index_size = "1MiB"
"#;

pub const LOCAL: &str = r#"# Skills settings for this project.
# Set scope, audit and git in the global config only.

[skills]
# mode = "auto"          # 'auto', 'symlink', or 'copy'
# lockfile = true
# gitignore = "auto"     # 'auto', 'always', or false
# full_depth = false
# include_internal = false
# exclude = []           # skill names or glob patterns to leave out
# duplicates = "first"   # 'first' or 'error'
# symlinks = "follow"    # 'follow' or 'reject'

# [skills.agents]
# include = []
# exclude = []
# default = []

# [skills.well_known]
# max_index_size = "1MiB"
"#;
