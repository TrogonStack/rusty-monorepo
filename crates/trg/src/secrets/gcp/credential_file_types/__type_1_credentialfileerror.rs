#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum CredentialFileError {
    #[error("{CREDENTIAL_FILE_OVERRIDE} names `{}`, which could not be read: {cause}", path.display())]
    Unreadable {
        path: PathBuf,
        #[source]
        cause: std::io::Error,
    },

    #[error("{CREDENTIAL_FILE_OVERRIDE} names `{}`, which is larger than {CREDENTIAL_FILE_SIZE_LIMIT} bytes and so not a credential file", path.display())]
    TooLarge { path: PathBuf },

    #[error("{CREDENTIAL_FILE_OVERRIDE} names `{}`, which is not a JSON credential file: {cause}", path.display())]
    NotJson {
        path: PathBuf,
        #[source]
        cause: serde_json::Error,
    },

    #[error(
        "{CREDENTIAL_FILE_OVERRIDE} names `{}`, which names no principal `trg` can check against account `{account}` ({why}); use a service account key, or an external_account file that sets service_account_impersonation_url, or unset it and store the credential with `gcloud auth login --cred-file` for `{account}`",
        path.display()
    )]
    NoPrincipal {
        path: PathBuf,
        account: String,
        why: &'static str,
    },

    #[error(
        "{CREDENTIAL_FILE_OVERRIDE} names `{}`, a credential for `{principal}`, but the configured account is `{account}`; unset it, or fix `account` to match",
        path.display()
    )]
    Mismatch {
        path: PathBuf,
        principal: String,
        account: String,
    },
}
