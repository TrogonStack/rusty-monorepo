#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A validated sign request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignRequest {
    pub namespace: Namespace,
    pub key_file: PathBuf,
    pub options: SignOptions,
    pub files: Vec<PathBuf>,
}

impl SignRequest {
    pub fn new(
        namespace: Option<String>,
        key_file: Option<PathBuf>,
        options: Vec<String>,
        files: Vec<PathBuf>,
    ) -> Result<Self, RequestError> {
        let namespace = Namespace::new(namespace.ok_or(RequestError::MissingNamespace)?)
            .map_err(|EmptyNamespaceError| RequestError::MissingNamespace)?;
        let key_file = key_file.ok_or(RequestError::MissingKey)?;
        if files.is_empty() {
            return Err(RequestError::MissingFile);
        }
        Ok(Self {
            namespace,
            key_file,
            options: SignOptions::parse(options)?,
            files,
        })
    }
}
