#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Why no token could be presented.
///
/// Every one of these is a failure to *obtain* a credential, as opposed to one
/// the instance looked at and refused, so they carry no secret path: nothing
/// was addressed and nothing was denied.
///
/// The recovery advice lives in [`TokenError::remedy`] rather than in these
/// messages, so the report that has a place for it can put it there and the
/// one that does not can append it.
#[derive(Debug, thiserror::Error)]
pub enum TokenError {
    #[error("could not read the token file at `{}`", path.display())]
    Unreadable {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// A token file another user can read is a live credential leak, and
    /// silently using it would hide that.
    #[error("the token file at `{}` is readable by other users (mode {mode:04o})", path.display())]
    LooseMode { path: PathBuf, mode: u32 },

    #[error("the token file at `{}` is empty", path.display())]
    Empty { path: PathBuf },

    #[error(transparent)]
    Var(#[from] VarResolveError),
}

impl TokenError {
    /// This error and the chain under it, on one line.
    ///
    /// These name what failed and leave why to a `#[source]`, so a caller that
    /// printed only the outer message would say a token file could not be read
    /// without saying whether it was absent, unreadable, or something else.
    pub fn report(&self) -> String {
        let mut out = self.to_string();
        let mut cause = std::error::Error::source(self);
        while let Some(e) = cause {
            out.push_str(&format!(": {e}"));
            cause = e.source();
        }
        out
    }

    /// What to do about it, phrased as a command where there is one.
    pub fn remedy(&self) -> String {
        match self {
            TokenError::Unreadable { .. } | TokenError::Empty { .. } => "run `bao login` to write one".to_string(),
            TokenError::LooseMode { path, .. } => format!("run `chmod 600 {}`", path.display()),
            TokenError::Var(_) => "set the variable the config names".to_string(),
        }
    }
}
