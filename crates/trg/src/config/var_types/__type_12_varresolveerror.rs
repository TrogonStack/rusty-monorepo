#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum VarResolveError {
    #[error("environment variable `{0}` is required but unset")]
    MissingEnv(String),

    #[error("undefined variable `{0}` referenced; declare it in `[mcp.servers.<name>.vars]`")]
    UndefinedVar(String),

    #[error("secret {0} was resolved before it was read")]
    SecretNotFetched(SecretRead),

    #[error("`[secrets.backends.{0}]` cannot take its own address from a secrets backend")]
    SecretInDeclaration(String),
}
