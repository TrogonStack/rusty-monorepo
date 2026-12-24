#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where an address was written, so an error can point at it and offer the
/// fix in the spelling that place uses.
///
/// Carried as a value rather than formatted into the message at the throw
/// site, because the same resolution runs over two config tables and over the
/// `trg secret` flags, and only the caller knows which of them it is walking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VarSite {
    Table {
        table: String,
        name: String,
    },
    /// The `trg secret` address flags, where the remedy is another invocation
    /// rather than an edit, and so is spelled with flags rather than as TOML.
    Flags,
}

impl VarSite {
    pub fn mcp_var(server: &str, name: &str) -> Self {
        Self::Table {
            table: format!("[mcp.servers.{server}.vars]"),
            name: name.to_string(),
        }
    }

    pub fn mcp_serve_token() -> Self {
        Self::Table {
            table: "[mcp.serve]".to_string(),
            name: "token".to_string(),
        }
    }

    pub fn exec_env(entry: &str, name: &str) -> Self {
        Self::Table {
            table: format!("[exec.{entry}.env]"),
            name: name.to_string(),
        }
    }

    /// The one address list of a `[secrets.vars.<name>]` table.
    pub fn named_secret(name: &str) -> Self {
        Self::Table {
            table: format!("[secrets.vars.{name}]"),
            name: "secret".to_string(),
        }
    }

    /// One side of a `[secrets.mirrors.<name>]` table.
    pub fn mirror(name: &str, side: &str) -> Self {
        Self::Table {
            table: format!("[secrets.mirrors.{name}]"),
            name: side.to_string(),
        }
    }

    /// One `--fallback` of `trg secret get`, which is written as the same
    /// inline table a config would hold, so its errors are spelled as TOML too.
    pub fn fallback_flag(position: usize) -> Self {
        Self::Table {
            table: "--fallback".to_string(),
            name: format!("#{position}"),
        }
    }
}

impl fmt::Display for VarSite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Table { table, name } => write!(f, "{table} {name}"),
            Self::Flags => f.write_str("this invocation"),
        }
    }
}
