# Mirror a secret into another backend

A value you keep in one place, such as a deploy token in 1Password, is often
needed in another, such as an OpenBao instance a server reads from. Copying it
by hand with `trg secret put` works once and then drifts.

A mirror declares the pair, so `trg secret mirror` can bring the target in line
with the source whenever the source changes. The source stays the source of
truth: `trg` only ever writes toward the target.

## Before you start

You need two `[secrets.backends.<name>]` entries: a source `trg` can read, and
a target of kind `keychain`, `openbao`, `aws_secrets_manager` or `gcp_secret_manager`. A `onepassword` backend can be a
source but never a target, because its items are managed in 1Password.

```toml
[secrets.backends.personal]
kind    = "onepassword"
account = "my.1password.com"

[secrets.backends.homelab]
kind        = "openbao"
addr        = "https://bao.example.com:8200"
mount       = "kv"
path_prefix = "trg"
owner       = "alice"
token_file  = "~/.vault-token"
```

## 1. Declare the mirror

Each side is addressed the way a var is, in the vocabulary of its backend:

```toml trg-example=fragment
[secrets.mirrors.github-token]
source = { backend = "personal", ref = "op://Engineering/deploy-key/token" }
targets = [
  { backend = "homelab", path = "exec/github", key = "token" },
]
```

An SSH private key is mirrored in OpenSSH format by ending the reference in
`?ssh-format=openssh`, which 1Password's `op read` documents. The target
receives the OpenSSH text, and the `source` key it records is the reference as
written, query included:

```toml trg-example=fragment
[secrets.mirrors.signing-key]
source = { backend = "personal", ref = "op://Engineering/deploy-key/private key?ssh-format=openssh" }
targets = [
  { backend = "homelab", path = "exec/deploy", key = "ssh_private_key" },
]
```

A mirror is named by the table it is declared under, and `targets` lists every
place the one value goes. Declare as many `[secrets.mirrors.<name>]` tables as
you have values. The file is checked as a whole when it loads, so a mirror that
could never apply is reported with its name before anything is read or
written.

## 2. See what would change

```sh
trg secret mirror
```

```text
would create  github-token -> exec/github#token (homelab)
would create  signing-key -> exec/deploy#ssh_private_key (homelab)
2 targets: 0 up to date, 2 would create, 0 would update, 0 failed; run `trg secret mirror apply` to write
```

Nothing is written without `apply`. Each source is read once, every target
is read, and each target reports one of:

| Status         | Meaning                                                               |
| -------------- | --------------------------------------------------------------------- |
| `would create` | The target holds nothing at that key.                                 |
| `would update` | The target holds a different value.                                   |
| `up to date`   | The target already holds the source's value.                          |
| `failed`       | The target could not be read or checked. The reason follows, indented. |

Values are compared by a fingerprint, and are never printed.

## 3. Write the targets

```sh
trg secret mirror apply
```

```text
created       github-token -> exec/github#token (homelab)
created       signing-key -> exec/deploy#ssh_private_key (homelab)
2 targets: 0 up to date, 2 created, 0 updated, 0 failed
```

To run only some mirrors, name them: `trg secret mirror apply --name signing-key`.
A name that is not declared is an error that lists the declared ones.

A target that is already up to date is not rewritten. After a write, `trg`
reads the target back and fails the target if it does not hold what was
written.

Keys at the target path that the mirror did not write are kept. The mirror
adds one of its own, `source`, holding the reference the value came from, so
whoever finds the entry in the backend can tell where to change it.

A target that fails does not stop the others, of its mirror or of the ones
after it, and the exit code is nonzero if any did. A source that cannot be read
fails every target of its mirror.

## Mirror a secret into AWS Secrets Manager

Create the secret container and its access policy first. Copy its full ARN,
including the six-character suffix. Only the commercial AWS partition
(`arn:aws:secretsmanager:`) is supported. GovCloud and China ARNs are
unsupported.

Set the AWS profile and region explicitly. The AWS SDK for Rust reads the
named profile from your shared AWS configuration. For IAM Identity Center,
sign in for that profile first. For example, `aws sso login --profile deployment`
establishes the cached session. Repeat sign-in when the session expires.
The mirror makes AWS requests directly through the SDK. It does not run
the AWS CLI or an external `credential_process`. The 1Password source
still uses `op`.

Use a UTF-8 string of 1 to 65,536 bytes. A mirror rejects an empty source
or a single line feed (`\n`). It preserves carriage returns and trailing
line feeds. Binary secrets and automatic rotation are outside this workflow.

```toml trg-example=fragment
[secrets.backends.delivery]
kind = "aws_secrets_manager"
profile = "deployment"
region = "us-east-1"

[secrets.mirrors.release-token]
source = { backend = "personal", ref = "op://Engineering/release/token" }
targets = [
  { backend = "delivery", secret = "arn:aws:secretsmanager:us-east-1:123456789012:secret:release-AbCd12" },
]
```

Grant the profile `secretsmanager:DescribeSecret` and
`secretsmanager:GetSecretValue` on that ARN. Apply also needs
`secretsmanager:PutSecretValue`. For a customer-managed KMS key, grant
`kms:Decrypt` for reads and `kms:GenerateDataKey` for writes.

```sh
trg secret mirror --name release-token
trg secret mirror apply --name release-token
trg secret mirror --name release-token
```

Review the first dry run. An empty container should report `would create`.
Stop if an unexpected version exists. Apply compares the complete UTF-8
text with `AWSCURRENT`, including trailing newlines. It writes a new version
only on change and verifies the result. Expect `up to date` on the final
dry run. Serialize rotations because the comparison and write are separate
requests. Use one source field for the entire value, including JSON. A
write replaces the whole payload.

## Mirror a secret into Google Cloud Secret Manager

A `gcp_secret_manager` target is addressed by `secret`, which is the secret id,
and takes no `path` or `key`:

```toml trg-example=fragment
[secrets.mirrors.deploy-token]
source = { backend = "personal", ref = "op://Engineering/deploy-key/token" }
targets = [
  { backend = "gsm", secret = "deploy-token" },
]
```

The secret must already exist. `trg` adds a version to it and never creates
it, because the secret's replication, access and rotation belong to whatever
declares it, so a missing secret is an error, in a dry run too. The
identity needs `secretmanager.versions.access` to compare and
`secretmanager.versions.add` to write. Only a dry run onto a secret with no
readable version also needs `secretmanager.secrets.get`, to tell that from a
missing secret; applying does not ask, because adding a version to a missing
secret is refused without writing anything. A mirror writes
the source bytes exactly and compares them exactly, so a value ending in a
newline, such as a PEM private key, is a different value from the same text
without it. A write is read back through the version it created, by number, since
Secret Manager promises that read is consistent and does not promise it of the
`latest` alias, and the target fails if that version does not hold what was
written.

Unlike the other targets, the secret gets no `source` key: it holds one value
with nowhere to put a second, and a version's labels are not something `trg`
should be setting on a secret it did not create. The declaration is the record
of where the value comes from.

## Mirror an SSH key into an OpenBao Transit key

A target can also be a Transit key, addressed the way a git signer addresses
one: `backend` and `transit_key`, with an optional `transit_mount` that is
`transit` unless set. The backend must be of kind `openbao`, which is checked
when the config loads. The source must be an unencrypted OpenSSH private key,
so a 1Password reference ends in `?ssh-format=openssh`:

```toml trg-example=fragment
[secrets.mirrors.git-personal]
source = { backend = "personal", ref = "op://Engineering/git-signing/private key?ssh-format=openssh" }
targets = [
  { backend = "homelab", transit_key = "git-personal" },
]
```

The key is imported into Transit encrypted for the wrapping key OpenBao
publishes, and is created non-exportable. A missing Transit key is imported, one
that already holds the source key is up to date, and one that holds a different
key gets the source key as a new version. That last step only works for a
Transit key that was itself imported, and OpenBao's refusal is shown if not.
`ssh-ed25519` and `ssh-rsa` keys of 2048, 3072 and 4096 bits are supported. A
Transit target holds no value `trg` can read back, so it is compared by public
key and nothing is written to it besides the key, plus a signed probe that
tells a complete key from one holding only a public half. After a rotation, the
signer's `public_key`, `user.signingkey` and `allowed_signers` must follow; the
signing guide covers it. See
[Sign git commits with OpenBao Transit](sign-git-commits-with-openbao-transit.md#or-mirror-a-key-you-already-have)
for the signer that uses it.

## Read the mirrored value

The target is an ordinary entry, so a var reads it like any other:

```toml trg-example=fragment
[exec.deploy.env]
GITHUB_TOKEN = { backend = "homelab", path = "exec/github", key = "token" }
```

`trg secret put` still prints `declare it with:` after every write, whether or
not a mirror covers that path. It is a paste-ready var line, not a warning
about an undeclared path, so a mirror declaration does not change it.

## Troubleshooting

**``refusing to mirror an empty source value``**

The source holds an empty string, or a field that is blank in the item. An
empty source is refused even when the target holds an older value, so a
cleared field never wipes a working secret.

**``target backend `...` is of kind `onepassword`, which `trg` only reads from``**

Mirrors only write to `keychain` and `openbao`. Swap the source and the target, or
point the target at a backend `trg` can write to.

**``the target did not read back what was written``**

The backend acknowledged the write but returned something else. Check the
token's policy for the path, then run the mirror again.

## See also

- [Config reference: `[secrets.mirrors.<name>]`](../reference/config.md#secretsmirrorsname)
- [Read a config value from a secrets backend](read-a-config-value-from-a-secrets-backend.md)
- [Why secrets backends are addressed, not searched](../explanation/secrets-backends.md)
