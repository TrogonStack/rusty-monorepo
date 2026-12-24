#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// An SSH public key, compared by type and key material alone.
///
/// The comment is left out on purpose: the same key is routinely written with a
/// different comment in each place it is kept, and that must not make it a
/// different key. Only Ed25519 and RSA are representable, so a key of any other
/// type is refused when it is read instead of when it is first asked to sign.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum PublicKey {
    Ed25519([u8; ED25519_KEY_LEN]),
    Rsa(RsaPublicKey),
}

impl PublicKey {
    /// A line as `authorized_keys` and `.pub` files write it.
    pub fn parse(line: &str) -> Result<Self, PublicKeyError> {
        let mut fields = line.split_whitespace();
        let (Some(declared), Some(encoded)) = (fields.next(), fields.next()) else {
            return Err(PublicKeyError::Shape);
        };
        if declared != ED25519 && declared != RSA {
            return Err(PublicKeyError::Unsupported(declared.to_string()));
        }
        let blob = BASE64.decode(encoded).map_err(PublicKeyError::Encoding)?;
        let mut rest = blob.as_slice();
        let found = read_string(&mut rest).ok_or(PublicKeyError::Blob("truncated"))?;
        if found != declared.as_bytes() {
            return Err(PublicKeyError::Unsupported(String::from_utf8_lossy(found).into_owned()));
        }
        let key = if declared == ED25519 {
            let key = read_string(&mut rest).ok_or(PublicKeyError::Blob("truncated"))?;
            Self::from_ed25519_bytes(key)?
        } else {
            let exponent = read_string(&mut rest).ok_or(PublicKeyError::Blob("truncated"))?;
            let modulus = read_string(&mut rest).ok_or(PublicKeyError::Blob("truncated"))?;
            Self::Rsa(RsaPublicKey::new(exponent, modulus)?)
        };
        if !rest.is_empty() {
            return Err(PublicKeyError::Blob("trailing bytes"));
        }
        Ok(key)
    }

    pub fn from_ed25519_bytes(bytes: &[u8]) -> Result<Self, PublicKeyError> {
        let key = <[u8; ED25519_KEY_LEN]>::try_from(bytes).or(Err(PublicKeyError::Blob("wrong key length")))?;
        Ok(Self::Ed25519(key))
    }

    /// The key type as it is written in a `.pub` file and in the blob.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Ed25519(_) => ED25519,
            Self::Rsa(_) => RSA,
        }
    }

    /// The wire form SSHSIG embeds: the type, then the key.
    pub fn blob(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_string(&mut out, self.type_name().as_bytes());
        match self {
            Self::Ed25519(key) => put_string(&mut out, key),
            Self::Rsa(key) => {
                put_mpint(&mut out, key.exponent());
                put_mpint(&mut out, key.modulus());
            }
        }
        out
    }

    /// `<type> <base64>`, with no comment.
    pub fn to_line(&self) -> String {
        format!("{} {}", self.type_name(), BASE64.encode(self.blob()))
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({})", self.to_line())
    }
}

impl TryFrom<String> for PublicKey {
    type Error = PublicKeyError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl<'de> Deserialize<'de> for PublicKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}
