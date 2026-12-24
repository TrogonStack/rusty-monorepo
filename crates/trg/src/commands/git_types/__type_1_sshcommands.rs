#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Subcommand)]
pub enum SshCommands {
    /// Stand in for `ssh-keygen -Y ...` as git's `gpg.ssh.program`
    ///
    /// Takes the arguments git passes. `-Y sign -n <namespace> -f <key> [-U]
    /// [-O <option>]... <file>...` signs with the `[git.ssh.signers.<name>]`
    /// whose `public_key` is the key in `-f`, writing `<file>.sig`; without
    /// `-Y` the same flags sign too. Every other `-Y` mode is run by the real
    /// `ssh-keygen` with the same arguments.
    Sign(SignArgs),
}
