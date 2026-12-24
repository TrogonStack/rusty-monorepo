#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The `[git]` table.
#[derive(Debug, Default, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct GitSection {
    #[serde(default)]
    pub ssh: GitSshSection,
}

impl GitSection {
    /// Every declared signer, checked against the declared secrets backends.
    ///
    /// Run at config load for the same reason as the mirrors: a signer that
    /// could never sign is a config error wherever the file is read.
    pub fn resolve(&self, secrets: &SecretsSection) -> Result<Signers, SignerConfigError> {
        let mut resolved: Vec<Signer> = Vec::new();
        for (name, raw) in &self.ssh.signers {
            if let Some(first) = resolved.iter().find(|s| s.public_key == raw.public_key) {
                return Err(SignerConfigError::DuplicateKey {
                    first: first.name.clone(),
                    second: name.clone(),
                });
            }
            let primary = resolve_address(name, secrets, &RawAddress::from(&raw.signer))?;
            let fallbacks = match &raw.signer.fallbacks {
                None => Vec::new(),
                Some(list) if list.is_empty() => {
                    return Err(SignerConfigError::EmptyFallbacks { signer: name.clone() })
                }
                Some(list) => list
                    .iter()
                    .map(|address| resolve_address(name, secrets, address))
                    .collect::<Result<_, _>>()?,
            };
            resolved.push(Signer {
                name: name.clone(),
                public_key: raw.public_key.clone(),
                primary,
                fallbacks,
            });
        }
        Ok(Signers(resolved))
    }
}
