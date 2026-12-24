#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One `[git.ssh.signers.<name>]` table as the file spelled it.
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct RawSigner {
    pub public_key: PublicKey,
    pub signer: RawPrimaryAddress,
}
