#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The public key a `-f` argument names, and the file it was read from.
#[derive(Debug, Clone)]
pub struct KeyFile {
    pub(super) path: PathBuf,
    pub(super) key: PublicKey,
}

impl KeyFile {
    pub fn read(path: &Path) -> Result<Self, KeyFileError> {
        let sibling = sibling_of(path);
        if path.extension().is_none_or(|ext| ext != "pub") && sibling.is_file() {
            return Self::read_public(sibling);
        }
        let text = std::fs::read_to_string(path).map_err(|source| KeyFileError::Unreadable {
            path: path.to_path_buf(),
            source,
        })?;
        match first_key_line(&text).map(PublicKey::parse) {
            Some(Ok(key)) => Ok(Self {
                path: path.to_path_buf(),
                key,
            }),
            Some(Err(cause @ PublicKeyError::Unsupported(_))) => Err(KeyFileError::Invalid {
                path: path.to_path_buf(),
                cause,
            }),
            Some(Err(_)) | None => Self::read_public(sibling),
        }
    }

    pub(super) fn read_public(path: PathBuf) -> Result<Self, KeyFileError> {
        let text = std::fs::read_to_string(&path).map_err(|source| KeyFileError::Unreadable {
            path: path.clone(),
            source,
        })?;
        let key = first_key_line(&text)
            .ok_or(PublicKeyError::Shape)
            .and_then(PublicKey::parse)
            .map_err(|cause| KeyFileError::Invalid {
                path: path.clone(),
                cause,
            })?;
        Ok(Self { path, key })
    }

    pub fn key(&self) -> &PublicKey {
        &self.key
    }

    /// A file that holds exactly this public key, which `ssh-keygen` can be
    /// pointed at.
    pub fn path(&self) -> &Path {
        &self.path
    }
}
