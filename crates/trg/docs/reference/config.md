# `trg` config file reference

`trg` reads a single TOML file when it needs configuration (currently only
`trg mcp proxy`). This page is the authoritative description of every
recognised field, its accepted shape, and how values are resolved at load
time.

## Location

`trg` resolves the config path in this order:

1. `--config <PATH>`, accepted by every command
2. `$TRG_CONFIG`
3. `$XDG_CONFIG_HOME/trg/config.toml`
4. `$HOME/.config/trg/config.toml`
5. `/.config/trg/config.toml`

The flag wins over the environment variable, and the environment variable wins
over the default location. A set but empty `TRG_CONFIG` still names a path, so
it is an error rather than a way back to the default; unset it instead.

The file is read on demand. If it is missing, commands that require it fail
with a clear `config file not found at <path>` error. That holds for a path
chosen with `--config` or `TRG_CONFIG` too: a path that does not exist is an
error, and `trg` never falls back to the default location, since that would
read a different file from the one you named.

## File layout

```toml trg-example=skip
[secrets.backends.<backend-name>]
kind = "keychain"                  # or "openbao", "onepassword", "gcp_secret_manager"

[secrets.vars.<secret-name>]
backend = "..."                    # with path and key, or ref
fallbacks = []                     # optional, more secret tables

[secrets.mirrors.<mirror-name>]
source = { backend = "...", ref = "op://..." }      # or path and key
targets = [{ backend = "...", path = "...", key = "..." }]

[mcp.servers.<name>]
url = "<value>"
secrets = "<backend-name>"         # optional

[mcp.servers.<name>.vars]
<var-name> = "<literal>"           # or { env = "...", default = "..." }
                                   # or { backend = "...", path = "...", key = "..." }
                                   # or { backend = "...", ref = "op://..." }

[mcp.servers.<name>.headers]
<HeaderName> = "<value>"
```

- The top level recognises `[mcp]`, `[secrets]` and `[skills]`. Unknown
  top-level keys are rejected. `[skills]` is described in
  [Skills settings](#skills-settings).
- `[mcp.servers]` must contain at least one entry — an empty or missing
  servers table fails with `no [mcp.servers] section in config`.
- Each `<name>` becomes the value passed to `trg mcp proxy --server <name>`.
- Unknown fields inside a server entry are rejected (`deny_unknown_fields`).

## Variables (`[mcp.servers.<name>.vars]`)

Every value that needs to come from the environment is declared once in the
server's `vars` table. The rest of the config refers to it by name. This is
the single place env-backed inputs live for a server.

Each entry is one of:

- A literal TOML string:

    ```toml
    api = "v1"
    ```

- An inline env table (`VarSource`):

    ```toml
    host  = { env = "MCP_HOST" }
    token = { env = "MCP_TOKEN", default = "dev-token" }
    ```

  `default` is used when the env var is unset. Without it, an unset env
  variable fails loading with `environment variable <NAME> is required but
  unset`.

- An inline secret table (`VarSource`), written in the vocabulary of the
  backend it names:

    ```toml
    token   = { backend = "homelab", path = "mcp/prod", key = "token" }
    api_key = { backend = "personal", ref = "op://Ops/deploy-keys/api-token" }
    ```

  `backend` is always required and names a `[secrets.backends.<name>]` entry.
  What comes after it is whatever that entry's `kind` uses to address a value:

  | `kind`               | Address                                |
  | -------------------- | -------------------------------------- |
  | `keychain`           | `path` and `key`, both required        |
  | `openbao`            | `path` and `key`, both required        |
  | `onepassword`        | `ref`, a 1Password secret reference    |
  | `gcp_secret_manager` | `secret`, the secret id                |

  The three spellings are not interchangeable, and each is spelled differently
  from the others so that the shape of the table alone says which one was
  meant. A table that gives `path` without `key`, `key` without `path`, no
  address at all, or fields from more than one spelling fails to parse,
  whatever backend it names. A table that is whole but in the wrong spelling
  for its backend, such as `path` and `key` naming a `onepassword` backend or
  `ref` naming a `keychain` or `openbao` one, fails to load once the backend's
  `kind` is known; see [Error reference](#error-reference). A var naming a
  backend that no `[secrets.backends]` table declares fails to load too,
  because there is no `kind` to say which spelling it should have been written
  in.

  A secret var may add addresses to try in order after its own, with
  `fallbacks`:

    ```toml
    GH_TOKEN = { backend = "homelab", path = "exec/github", key = "GH_TOKEN", fallbacks = [
      { backend = "personal", ref = "op://Ops/github/GH_TOKEN" },
    ] }
    ```

  The var itself is the first address and each entry is a complete address as
  above. Entries cannot carry `fallbacks`. `fallbacks` must not be empty, and every entry's backend must be declared. It is
  read-only by construction: a backend's `addr` and `token` reject it, and the
  `secrets` field on a server names one backend and has no `fallbacks`.

  The first address that answers wins. Not found, an unreachable backend,
  rejected credentials, and a backend that cannot be set up on this machine
  (an unset env var, an unreadable `ca_cert_file`) move on to the next
  address; a value that cannot be decoded, an ambiguous
  1Password field, and configuration mistakes stop the read. When a later
  address answers, a warning naming both backends goes to stderr. When none
  does, the error lists every address tried and why. See
  [A read can name its own fallbacks](../explanation/secrets-backends.md#a-read-can-name-its-own-fallbacks).

  The value is read at load time. The declaration is the secret's whole
  identity and says nothing about which server reads it, so the same inline
  table can be pasted into as many servers as need that value.

  Vars that share a round trip are read together. For `keychain` and
  `openbao` that means vars naming the same `backend` and `path`, because a
  KV v2 read answers with the whole entry at a path; for `onepassword` it
  means references into the same item, because `op item get` answers with
  every field on it. Four vars pointing at one path, or four references into
  one item, cost one round trip between them, not four.

Unknown keys in an env or secret table (e.g. `{ env = "X", typo = true }`)
are rejected at parse time. The two shapes are told apart by their fields, so
mixing them (`{ env = "X", key = "y" }`) is also rejected.

`vars` is optional — omit it if your server uses only literal values.

### Composition in `[exec.<name>.env]`

An `[exec.<name>.env]` entry has no separate `vars` table to indirect
through — `env` is already the one place these bindings live. So, in
addition to the single shapes above, an `env` value may also be a TOML array
of them, concatenated in order:

```toml
[exec.myagent]
command = "myagent"

[exec.myagent.env]
dir = [{ env = "HOME" }, "/app/state"]
```

This resolves to `<value of $HOME>/app/state`. Each array element is a full
`VarSource`: a literal, `{ env = ... }`, `{ backend = ..., path = ...,
key = ... }`, or `{ backend = ..., ref = "op://..." }`. A plain scalar value
(as shown above for `vars`) still works exactly as before.

This composition is available only for `env`. `vars`, `url`, and header
values still accept only a single `VarSource` (for `vars`) or `VarTemplate`
(for `url`/headers, see below) — `VarTemplate`'s own array-of-segments
mechanism does not accept inline `{ env = ... }`, only a literal or a
`{ var = "name" }` reference into `vars`. The two composition mechanisms are
separate.

Reading a secret var needs a working backend, which reading it through
`trg mcp proxy` will attempt. Use `trg secret get` to check one by hand:

```console
$ trg secret get --backend homelab --path mcp/prod --key token
```

The flags mirror the var: a backend addressed by `path` and `key` is checked
with `--path` and `--key`, one addressed by a secret reference with `--ref`, and
a Secret Manager secret with `--secret`. The parser refuses `--path` without
`--key`, `--key` without `--path`, and `--ref` or `--secret` together with any
other address flag.

```console
$ trg secret get --backend personal --ref "op://Ops/deploy-keys/api-token"
```

## `[mcp.servers.<name>]`

| Field   | Type            | Required | Notes                                                                 |
| ------- | --------------- | -------- | --------------------------------------------------------------------- |
| `url`   | `VarTemplate`   | yes      | Remote MCP HTTP endpoint. Resolved value must not be empty or blank.  |
| `headers` | table of `HeaderName -> VarTemplate` | no | Sent on every request to the remote endpoint. |
| `vars`  | table of `VarSource` | no  | Per-server variable bindings; see above.                              |
| `secrets` | string        | no       | Name of a `[secrets.backends.<name>]` entry. Omitted means the macOS Keychain. |

### Reserved fields

The following fields are accepted by the parser but are not yet wired into
the proxy runtime. They exist so future releases can light up the behaviour
without breaking existing config files:

- `transport`
- `max_disconnected_time`
- `initial_retry_interval`
- `override_protocol_version`

## `VarTemplate` (used for `url` and header values)

`url` and every header value accept three shapes:

### 1. Literal string

```toml
url = "https://mcp.example.com/v1"
Authorization = "Bearer dev-token"
```

The string is used verbatim. No placeholder or interpolation syntax —
substitution only happens via `vars` and `{ var = "name" }` references.

### 2. Variable reference

```toml
url = { var = "endpoint" }
Authorization = { var = "auth" }
```

The named variable must exist in this server's `vars` table or loading
fails with `undefined variable <name> referenced`.

### 3. Array of segments

```toml
url = [
    "https://",
    { var = "host" },
    "/v1/stream",
]

Authorization = [
    "Bearer ",
    { var = "token" },
]
```

Each array entry is a literal string or a `{ var = "name" }` reference. They
are resolved independently and concatenated in order. An empty array
resolves to the empty string (rejected for `url`, see *Validation*).

### Not accepted in `url` / headers

Inline `{ env = "..." }` tables are **not** allowed directly in `url` or
header values. Declare the env binding in the server's `vars` table and
reference it by name. This keeps env reads in one place per server.

## Headers

- Header names are validated as HTTP header names. Invalid names fail with
  `invalid header name <NAME>`.
- Header names are case-insensitive after canonicalization; declaring
  e.g. both `Authorization` and `authorization` in the same server is
  rejected with `duplicate header ... after canonicalization`.
- Header values are validated as HTTP header values after resolution.
- Empty or whitespace-only resolved values are rejected.

## `[secrets.backends.<name>]`

Declares where OAuth credentials are stored. A server addresses exactly one
backend by name through its `secrets` field; `trg` never searches a list of
backends and never falls back to a second one when the first fails.

Declaring a backend costs nothing until a server addresses it, so a machine
that cannot reach the OpenBao instance declared here can still use every
server that names a different backend.

The fields typed `VarSource` below (`addr` and `token`) accept a literal string
or `{ env = "...", default = "..." }`. They may not take
`{ backend = "...", ... }`, because a backend cannot be told how to reach
itself. That is rejected with `` `addr` cannot come from a secrets backend, because it
is what reaching one requires ``. Every other field is a literal. No
backend field accepts `{ secret = "..." }`: nothing needed to reach the secret
store may itself live in the secret store.

### `kind = "keychain"`

| Field     | Type   | Required | Notes                                                    |
| --------- | ------ | -------- | -------------------------------------------------------- |
| `service` | string | no       | Keychain service attribute. Defaults to `trg MCP Credentials`. |

macOS only. On any other platform, operations against this backend fail with
`the keychain backend is available only on macOS`.

### `kind = "openbao"`

Speaks the KV v2 HTTP API of an [OpenBao](https://openbao.org) instance.

| Field          | Type        | Required | Notes                                                                     |
| -------------- | ----------- | -------- | ------------------------------------------------------------------------- |
| `addr`         | `VarSource` | yes      | Base URL. `https://` is required unless the host is loopback.              |
| `mount`        | string      | yes      | KV v2 mount, e.g. `secret`.                                               |
| `path_prefix`  | string      | yes      | Prefix under the mount. May be empty.                                     |
| `owner`        | string      | yes      | Whose credentials these are. One segment, added after `path_prefix`.      |
| `machine_id`   | string      | no       | Adds a per-machine segment to credential paths. Omit to share them. Declaring, changing, or removing it never moves an existing credential; see below. |
| `token_file`   | string      | one of   | Path to the token file. `~` expands against `$HOME`.                      |
| `token`        | `VarSource` | one of   | The token itself, usually `{ env = "BAO_TOKEN" }`.                        |
| `ca_cert_file` | string      | no       | PEM bundle. **Replaces** the OS trust store for this backend.             |
| `timeout_ms`   | integer     | no       | Total request budget. Defaults to `5000`.                                 |

`addr` must be `https://` for any remote instance. The token travels in an
`X-Vault-Token` header, so plain `http://` would put it on the wire in
cleartext; it is accepted only when the host is a loopback address
(`127.0.0.1`, `::1`, or `localhost`).

The token is sent to the `addr` origin and nowhere else. A redirect that
leaves it is refused rather than followed, so an instance cannot hand the
token to a third party. Point `addr` at the active node or at a load balancer
in front of the cluster; a standby that answers 307 with a different node is
reported as an error, not chased.

`owner` and `machine_id` answer different questions, and neither substitutes
for the other.

`owner` is whose credentials these are. It is the segment a templated ACL path
matches on, so it is how one person is kept out of another's subtree on a
shared instance. A person is one owner across every machine they use, which is
why it is stable in a config synced between them.

`machine_id` is which holder may refresh a credential. Omitting it gives every
machine one shared credential per server, which is the usual reason to leave
the Keychain. Set it when a provider rotates refresh tokens and detects replay:
there, two machines refreshing the same token get the whole grant revoked. Note
that one person on two machines is a single `owner` and two holders, so `owner`
does not protect against this and `machine_id` is the field that does.

`owner` is required and `machine_id` is not. A shared instance is the reason to
reach for this backend at all, and on one the subtree a credential lands in is
the ACL boundary, so leaving it to a default would mean the first person to log
in quietly takes `<path_prefix>/mcp/*` for everyone. Nothing is derived, from the
host or the OS user or anywhere else: a segment appears in a path only because it
was written in the config.

Adding, changing, or removing `machine_id` relocates which path a login
writes to, but it never relocates a credential already sitting under the old
path. `trg` only ever reads a credential from the path it lives at, and the
fallback that covers the gap reaches exactly one other path: the shared,
pre-`machine_id` layout `mcp/<server-name>` with no machine segment at all.
Declaring `machine_id` for the first time is the transition that fallback
closes: the machine-scoped path is empty, the credential is still sitting at
the shared path from before `machine_id` existed, and a read falls back to it
and reports that it did, rather than copying or moving what it found there. A
background token refresh writes back to wherever the credential was actually
read from, so a machine still reading the shared path keeps refreshing that
same shared entry in place for as long as it stays on it; nothing copies it
onto the machine-scoped path first. Copying on read would leave both paths
readable, so every machine sharing the old path would go on refreshing the
same grant after one of them was meant to have its own, which is the exact
replay `machine_id` exists to prevent.

Changing an already-set `machine_id` to a different value, or removing one
that was already set, is not covered: the fallback only ever probes
`mcp/<server-name>`, never a previous `machine_id`'s own path, so a credential
at `mcp/laptop/<server-name>` is not found by a read against
`mcp/desktop/<server-name>` or against the bare path. Either transition needs
`trg mcp auth login` again on that machine. Re-authorizing is also what
actually writes the machine-scoped credential in the covered case: an
explicit login always treats the machine-scoped path as the only path, so it
runs the full flow even when a shared or old path still holds a usable
credential. Whatever was left behind, at whichever path, stays there until it
is removed directly against the backend, since `trg` has no command of its
own for that; until it is removed, it keeps being refreshed by every machine
still reading it.

Exactly one of `token_file` or `token` must be declared. Declaring neither or
both fails at load time.

`mount`, `owner`, `machine_id` when declared, and every segment of
`path_prefix` must be non-empty and match `[A-Za-z0-9._-]`, because each
becomes a URL path segment. `owner` and `machine_id` are each a single
segment: a slash in either is refused rather than quietly widening what a
templated ACL path has to match.

There is no option to skip TLS verification. A private CA is configured by
pointing `ca_cert_file` at its certificate.

The token is re-read from `token_file` on every operation, so `bao login` in
any terminal recovers a long-running `trg mcp proxy` without restarting the
editor that spawned it. A token file that any other user can read is refused
with a `chmod 600` message rather than used.

### `kind = "onepassword"`

Reads through an already-authenticated [`op` CLI](https://developer.1password.com/docs/cli/) —
there is no token or Connect server to configure, because the CLI's own signed-in
session (from the 1Password app, or a prior `op signin`) is what answers every
read.

| Field     | Type   | Required | Notes                                                                 |
| --------- | ------ | -------- | ---------------------------------------------------------------------- |
| `account` | string | yes      | Which `op` account to read from: its sign-in address, the bare subdomain of that address, email, user UUID or account UUID — any form `op --account` accepts. |

A value here is addressed by a 1Password secret reference, written as a var's
`ref`: `op://<vault>/<item>/<field>`, or `op://<vault>/<item>/<section>/<field>`
for a field that lives inside a section. That is 1Password's own spelling of
an address, so a reference pastes verbatim out of the item's `Copy Secret
Reference` button with nothing to translate, and a field inside a section is
addressable at all, which a `<vault>/<item>` path plus a bare field label
cannot express. A var addressing this backend is that reference and nothing
else:

```toml
token = { backend = "personal", ref = "op://Ops/deploy-keys/api-token" }
```

A reference is matched the way `op` itself matches one, so anything that
resolves through `op read` resolves here:

- The field segment names either the field's label or its id. An imported
  field can carry only an id, and that is the only way to address it.
- Matching is case-insensitive, for the field and for the section.
- The section segment is optional even for a field that lives in a section,
  as long as the name picks out one field. 1Password does not require a field
  label to be unique, either within a section or across an item's sections, so
  more than one field can match a name whether or not the reference names a
  section; rather than guess between them, this is an error listing the
  matches: see `... is ambiguous: ...` in
  [Error reference](#error-reference).

One read fetches the whole item, so several references into the same item
cost one `op item get` between them, same as a single OpenBao or Keychain read
yields every key stored at a path.

A reference may end in one query parameter that 1Password documents for
`op read`:

| Query                        | Value read                                                       |
| ---------------------------- | ---------------------------------------------------------------- |
| `?ssh-format=openssh`        | An SSH key's private key in OpenSSH format.                      |
| `?attribute=<attribute>`     | An attribute of the field or file attachment instead of its value. `attr` is accepted as the same key. |

`<attribute>` is one of `type`, `value`, `id`, `purpose`, `otp`, `content`,
`size` or `name`. `otp` reads the current one-time password. Any other query,
key or value, and more than one parameter, is rejected with the accepted forms
named, because ignoring a query would hand back the stored value in place of
what was asked for. A reference renders back exactly as written, so the
`source` a mirror records is the reference from the config.

A reference with a query is read with its own `op read`, since `op item get`
lists stored fields and not derived ones. It therefore does not share a read
with the other references into its item.

```toml
[secrets.backends.personal]
kind    = "onepassword"
account = "my.1password.com"
```

`account` is required rather than optional. A vault name is unique only within
an account, and `op` will sign a developer into several at once; left to pick
for itself it resolves `--vault Ops` against whichever account is the
machine-local default, so the same config can address a different vault on a
different machine, and a personal account shadowing a work vault name reads as
a missing item rather than an error. To address two accounts, declare two
backends:

```toml
[secrets.backends.personal]
kind    = "onepassword"
account = "my.1password.com"

[secrets.backends.work]
kind    = "onepassword"
account = "team-acme.1password.com"
```

`op account list` prints every account this machine can name here.
`trg doctor` resolves the configured one against that list and reports the
account reads will actually go to.

This backend is read-only: `set`, `delete`, and `list` — bare or scoped by a
prefix, it makes no difference — all fail with `` `put`/`delete`/`list` is
not supported by the `onepassword` backend ``. The items it reads are
managed by hand, through the 1Password app or `op` CLI directly, not through
`trg secret put/delete/list`.

It also cannot store an MCP server's OAuth credentials: a bare server name
carries no vault to address, and there is no default vault to guess at the way
OpenBao derives a path from a machine id.

Reading is unaffected. An `[exec.<name>.env]` entry addresses this backend the
same way an MCP server's var does, by `ref`:

```toml
[exec.claude]
command = "claude"

[exec.claude.env]
API_TOKEN = { backend = "personal", ref = "op://Ops/deploy-keys/api-token" }
```

`{ backend = "...", path = "...", key = "..." }` naming this backend is a load
error rather than a second spelling of the same address.

### `kind = "gcp_secret_manager"`

Reads and writes Google Cloud Secret Manager through an already-authenticated
[`gcloud` CLI](https://cloud.google.com/sdk/gcloud). There is no credential to
configure: the session `gcloud` holds, from `gcloud auth login` or from a CI
job that authenticated before `trg` ran, answers every call.

| Field     | Type   | Required | Notes                                                                 |
| --------- | ------ | -------- | ---------------------------------------------------------------------- |
| `project` | string | yes      | The project id, such as `my-project`. Never inferred from `gcloud config`, so one config reads one project on every machine. |
| `account` | string | yes      | The `gcloud` identity to act as, as `gcloud auth list` names it. Never inferred from the active account. |

Every call carries `--project` and `--account` explicitly. `gcloud` would
otherwise prefer an access token, an access token file or a credential file
override (`CLOUDSDK_AUTH_ACCESS_TOKEN`, `CLOUDSDK_AUTH_ACCESS_TOKEN_FILE`,
`CLOUDSDK_AUTH_CREDENTIAL_FILE_OVERRIDE`) over `--account`, and impersonation
(`CLOUDSDK_AUTH_IMPERSONATE_SERVICE_ACCOUNT`) would replace the result, so
`trg` blanks the access token, access token file and impersonation settings for
every call. The identity is then the stored credential of `account`, or the
credential file below, or `gcloud` refuses.

`CLOUDSDK_AUTH_CREDENTIAL_FILE_OVERRIDE` is the one setting that may pass
through, because it is how a CI job that ran `google-github-actions/auth` hands
over its identity, and that identity is not in `gcloud auth list`. `trg` reads
the file and keeps the setting only when the principal it names is `account`:

| File                                                              | Principal `trg` checks against `account`                  |
| ----------------------------------------------------------------- | ---------------------------------------------------------- |
| `service_account` key                                             | `client_email`                                             |
| `external_account` (workload identity federation) that impersonates a service account | the service account in `service_account_impersonation_url` |
| `external_account` without `service_account_impersonation_url`    | none: the identity is a federated subject, not an email    |
| `authorized_user`, or any other type                              | none                                                       |

This is the same principal `gcloud` itself reports for the first two. Emails are
compared without regard to case. When the file is for another principal, names
none, or cannot be read or parsed, every call and `trg doctor` fail with a
message that names the file and `account`; `trg` does not fall back to another
identity and does not ignore the file. Only `client_email`, `type` and
`service_account_impersonation_url` are read, and the key material is never
printed. For a file that names no principal, impersonate a service account in
the federation file, or unset the variable and store the credential with
`gcloud auth login --cred-file` for `account`.

With a verified file, `trg doctor` reports that principal as the account
identity, and does not require it to be in `gcloud auth list`.

Every call also passes `--quiet`, `--user-output-enabled` and `--verbosity=error`,
so a prompt cannot stall it and a `gcloud config` that silences output cannot
turn a successful read into an empty value.

Every call also passes `--no-log-http` and runs with
`CLOUDSDK_CORE_DISABLE_FILE_LOGGING=true`. With `core/log_http` on, `gcloud`
writes HTTP responses to its log files, and a `secrets versions access` response
holds the secret in `payload.data`, kept for the 30 days `gcloud` retains its
logs. The flag outranks `gcloud config set core/log_http true` and
`CLOUDSDK_CORE_LOG_HTTP`, so no setting of yours turns it back on for these
calls, and with file logging off nothing else `gcloud` logs at debug level is
written either. The cost is that there is no `gcloud` log file for these calls
to attach to a bug report; run the same `gcloud` command by hand to get one.
A `gcloud` you run yourself is unaffected, so keep `core/log_http` off there if
it can touch Secret Manager.

A value is addressed by the secret id alone, written as a var's `secret`:

```toml
token = { backend = "gsm", secret = "deploy-token" }
```

A secret holds one value and its versions are not fields, so it has no `key`,
and `path`, `key` and `ref` are refused. The id may hold ASCII letters, digits, `-` and `_`,
and may not start with `-`. A read takes the `latest` version, and the stored
bytes come back exactly, a trailing newline included. That holds for what
the secret stores, not for what was typed into `trg secret put`, which strips
one trailing line ending first (see below), so a PEM written with `put` comes
back without its final newline. Most PEM parsers accept that, but a consumer
that needs the exact bytes should get them through a mirror, which writes the
source bytes untouched. A value that is not valid UTF-8 is refused.

`latest` is the newest version in whatever state it is in, so a secret
whose newest version is disabled or destroyed has no readable version: a read
reports that, and a mirror treats it as a secret to fill and adds a version.

Writing, through `trg secret put --secret <secret-id>` or as a mirror target,
adds a new version with the value sent on stdin, never in argv. It never
creates the secret: replication, access and rotation are decided where the
secret is declared, for example in Terraform. A secret that does not exist is
reported as such, in a dry run too. `trg secret put` does not read the secret first, so an identity that can only
add versions can write, and its JSON confirmation carries no `replaced` field:
whether a version was there before is not something that write observed. `trg secret put` strips one trailing line
ending from stdin as it does for every backend, so a value whose final newline
matters, such as a PEM, is not byte exact through `put`: copy it with a mirror,
which writes the source bytes untouched.

`delete` and `list` are not supported, and the backend cannot store an MCP
server's OAuth credentials, which are a map of values and not one.

`trg doctor` checks that `gcloud` answers, that the configured account holds
credentials (stored, or through a verified credential file as above), and that the project can be listed with
that account, which fails the same way for a project that does not exist and
one the account cannot see. Listing needs `secretmanager.secrets.list`
(`roles/secretmanager.viewer` carries it). An identity that only reads or adds
versions of known secrets lacks it, so a refused listing is reported as a
skipped project check with the reason, not as a failure, because reads and
writes work without it. Any other failure of the listing still fails the check.

### Credential layout

| Backend       | Where one server's credentials live                             |
| ------------- | ---------------------------------------------------------------- |
| `keychain`    | Service = the backend's `service`, account = the server name.     |
| `openbao`     | `<mount>/data/[<path_prefix>/]<owner>/mcp/[<machine_id>/]<server-name>` |
| `onepassword` | Not usable for this — a bare server name carries no vault to address. |
| `gcp_secret_manager` | Not usable for this: a secret holds one value and credentials are a map. |

Two segments are conditional and `<owner>` is not, so the full form is
`<mount>/data/<path_prefix>/<owner>/mcp/<machine_id>/<server-name>` and the
bare form is `<mount>/data/<owner>/mcp/<server-name>`.

`<machine_id>/` appears only when `machine_id` is declared. `<path_prefix>/` is
dropped when `path_prefix` is empty, which is allowed and leaves `<owner>` as
the first segment under the mount rather than leaving an empty one behind. A
mount dedicated to `trg` is the case for it; anywhere else the prefix is what
keeps these keys out of the way of whatever else lives on the mount.

`owner` sits before `mcp/` so that a policy granting a person their subtree
covers everything `trg` stores for them, not just MCP credentials. Declaring
`machine_id` inserts its segment inside that subtree, giving each machine its
own entry to authorize separately.

A read against the `machine_id` form falls back to the bare form when the
former is empty, which covers declaring `machine_id` for the first time: a
credential already sitting at the bare form from before `machine_id` existed
is still found. Changing an already-declared `machine_id`, or removing one, is
not covered the same way, since the bare form is the only fallback and neither
transition's old credential lives there. See "`machine_id` is which holder may
refresh a credential" above for what that fallback does and does not do.

A server stored in OpenBao must be named with `[A-Za-z0-9._-]`, since the name
becomes a path segment. The Keychain accepts any name.

### Checking a backend

```sh
trg doctor
```

Checks every declared backend, or one named with `--backend work`. It only
reads, and exits non-zero if any check failed. `--output-format json` prints
the same report for a script to consume. What gets checked is backend-specific:

- `openbao` reports whether the token can be read, the instance is serving,
  the mount answers, and the subtree lists.
- `keychain` reports whether it's running on macOS, the only platform the
  Keychain is available on.
- `onepassword` reports only whether `op` is signed in — there is no
  subtree to enumerate without already naming an item, so that check is
  reported as skipped rather than run.

OpenBao's mount and subtree checks issue the same list `trg` itself issues, so
the command never needs more privilege than the tool it is diagnosing. A token
scoped to one subtree is denied before OpenBao looks the mount up, so a refusal
leaves the mount check reported as skipped rather than claiming a mount that was
never reached.

## `[secrets.vars.<name>]`

Declares a secret once, under a name, so `trg secret get --name <name>` reads
it without the address and fallbacks being typed as flags. The table is a
secret var as it is written in `[exec.<name>.env]` or `[mcp.servers.<name>.vars]`,
with the same fields, the same addressing by the backend's kind and the same
`fallbacks`. See [Read a config value from a secrets backend](../how-to/read-a-config-value-from-a-secrets-backend.md#read-a-secret-by-name).

```toml trg-example=fragment
[secrets.vars.signing-key]
backend = "homelab"
path = "git/signing"
key = "SSH_PRIVATE_KEY"
fallbacks = [
  { backend = "personal", ref = "op://Engineering/deploy-key/private key?ssh-format=openssh" },
]
```

| Field       | Type            | Required | Notes                                                                 |
| ----------- | --------------- | -------- | --------------------------------------------------------------------- |
| `backend`   | string          | yes      | A declared `[secrets.backends.<name>]` entry.                         |
| `path`, `key` | strings       | by kind  | For a `keychain` or `openbao` backend. Both are required together.   |
| `ref`       | string          | by kind  | For a `onepassword` backend.                                          |
| `secret`    | string          | by kind  | For a `gcp_secret_manager` backend.                                   |
| `fallbacks` | array of tables | no       | At least one when present. Entries are plain secret tables and cannot carry `fallbacks`. |

The name is what the table is declared under, limited to ASCII letters,
digits, `-` and `_`. A table that is a literal or an `env` var is rejected,
because only a secret can be named here. These are checked whenever the config
loads: an undeclared backend, the wrong addressing for a backend's kind, an
empty `fallbacks` and a nested `fallbacks` are config errors. The table is
read-only: `trg secret put` and the mirrors do not use it.

### `trg secret get --name NAME`

| Argument or flag  | Notes                                                           |
| ----------------- | --------------------------------------------------------------- |
| `--name`          | Read the secret declared under this name. Conflicts with `--backend`, `--path`, `--key`, `--ref`, `--secret` and `--fallback`. An unknown name is an error that lists the declared names. |
| `--output-format` | `text` (default) or `json`. The document carries `name` and `value`, and `answered_by` when the secret declares `fallbacks`. |

When a fallback answers, stderr names the backend that did, as it does for
`--fallback`.

## `[secrets.mirrors.<name>]`

Declares a value to copy from one backend into one or more others with
`trg secret mirror`. See
[Mirror a secret into another backend](../how-to/mirror-a-secret-into-another-backend.md).

```toml trg-example=fragment
[secrets.mirrors.signing-key]
source = { backend = "personal", ref = "op://Engineering/deploy-key/private key?ssh-format=openssh" }
targets = [
  { backend = "homelab", path = "exec/deploy", key = "ssh_private_key" },
]
```

| Field     | Type          | Required | Notes                                                       |
| --------- | ------------- | -------- | ----------------------------------------------------------- |
| `source`  | table         | yes      | Addressed like a var: `backend` plus `ref`, `secret`, or `path` and `key`, by the backend's kind. |
| `targets` | array of tables | yes    | At least one. Each is addressed like a var, in a backend of kind `keychain` or `openbao`, or is a Transit key: `{ backend, transit_key }` with an optional `transit_mount`. |

A Transit target takes these fields and none of `path`, `key`, `ref` or `secret`:

| Field           | Required | Notes                                                              |
| --------------- | -------- | ------------------------------------------------------------------ |
| `backend`       | yes      | A declared backend of kind `openbao`. Any other kind is rejected when the config loads. |
| `transit_key`   | yes      | The Transit key name, one segment of `[A-Za-z0-9._-]`.             |
| `transit_mount` | no       | The Transit mount, `transit` by default. May nest with `/`.         |

```toml trg-example=fragment
[secrets.mirrors.git-personal]
source = { backend = "personal", ref = "op://Engineering/git-signing/private key?ssh-format=openssh" }
targets = [
  { backend = "homelab", transit_key = "git-personal", transit_mount = "transit" },
]
```

Unknown fields are rejected, so a singular `target` is an error. The name is
what the table is declared under, limited to ASCII letters, digits, `-` and
`_`, and an error names the table it is about.

- Each target's backend must be one `trg` can write to. A `onepassword` target
  is rejected.
- A `gcp_secret_manager` target is addressed by `secret`, the secret id, and adds
  a version when the latest one differs, compared byte for byte. It records no
  `source` key, because a secret holds one value with nothing beside it, and a
  secret that does not exist is an error rather than something to create.
- `targets` must not be empty, and the source must not be the same address as
  any target.
- A target may be listed once, across all mirrors. A repeat names both
  mirrors.
- Mirrors that write the same path in the same backend must share a source,
  because the `source` key there records one origin. Different keys at one
  path are fine when the source is the same.
- `source` is reserved as a target `key`. The mirror writes it next to the
  value, holding the reference the value came from.
- Every backend must be declared, and each side must be addressed in the
  vocabulary of its backend's kind, exactly as for a var.

These are checked whenever the config loads, not only by `trg secret mirror`.

### `trg secret mirror [apply] [--name NAME]...`

| Argument or flag  | Notes                                                           |
| ----------------- | --------------------------------------------------------------- |
| `--name`          | Run only the mirror declared under this name. Repeat to run more. All run when none is given. An unknown name is an error that lists the declared ones. |
| `apply`           | Write the targets. Without it nothing is written.               |
| `--output-format` | `text` (default) or `json`. Neither carries a secret value.     |

Mirrors run in name order. The source of a mirror is read once, then each of
its targets is compared, written and read back on its own, so one failing
target does not stop the others. Each target is compared by
`<byte length>:<sha256>` of its value with one trailing newline removed, so a
backend that adds one on write does not make a target look drifted. An empty
source value is refused for every target of the mirror. After a write the
target is read back and must match. Exit status is nonzero if any target
failed.

A Transit target is not read back as a value. The source must be an
unencrypted OpenSSH private key (`ssh-ed25519`, or `ssh-rsa` of 2048, 3072 or
4096 bits). `trg` compares the public key it implies with the public key of
the Transit key's latest version, then:

| Transit key             | Result                                                                 |
| ----------------------- | ---------------------------------------------------------------------- |
| Missing                 | Imported with `transit/keys/<name>/import`, non-exportable, plaintext backup disallowed. |
| Holds the source key    | Up to date, nothing is sent.                                           |
| Holds a different key   | The source key is added with `transit/keys/<name>/import_version`.     |

The requests are `GET <mount>/wrapping_key`, `GET <mount>/keys/<name>`, and
`POST <mount>/keys/<name>/import` or `.../import_version`. A key cannot change
type, so a source of another type than the Transit key is refused before
anything is sent. OpenBao only versions a key that was itself imported, and its
refusal is shown as the target's error. Without `apply` a Transit target
reports what it would do and writes nothing.

A text line is `<status> <name> -> <path>#<key> (<backend>)`, or
`<status> <name> -> <mount>/keys/<name> (<backend>)` for a Transit target. The JSON output
is `{ "applied": bool, "entries": [...] }`, where each entry carries `name`,
`source`, and `targets`, one object per target with `target`, `status` and, on
failure, `error`.

## `[git.ssh.signers.<name>]`

Declares who signs for a public key when git runs `trg git ssh sign` as its
SSH signing program. Git execs `gpg.ssh.program` as one path without a shell,
so it cannot carry arguments: point it at a small executable file that runs
`exec trg git ssh sign "$@"`. See
[Sign git commits with OpenBao Transit](../how-to/sign-git-commits-with-openbao-transit.md)
for the file and the rest of the setup.

```toml
[secrets.backends.homelab]
kind = "openbao"
addr = "https://bao.example.com:8200"
mount = "secret"
path_prefix = "trg"
owner = "me"
token_file = "~/.config/trg/bao-token"

[git.ssh.signers.personal]
public_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIF90u+fxY15X29x2s3wSRElNouutw3GGhm7A7ZE4UrAI docs-example"
signer = { backend = "homelab", transit_key = "git-personal", fallbacks = [
  { ssh_agent = "~/Library/Group Containers/2BUA8C4S2C.com.1password/t/agent.sock" },
] }
```

The table name is a label for messages and telemetry: letters, digits, `-`
and `_`. The signer for a request is the one whose `public_key` equals the key
named by `-f`, comparing the key type and blob and ignoring the comment. There
is no default signer: a key no signer declares is an error that lists the
declared names.

| Field | Type | Required | Meaning |
|---|---|---|---|
| `public_key` | string | yes | An `ssh-ed25519` or `ssh-rsa` public key line. An RSA key must be 2048 to 8192 bits. Another key type is rejected at load, and so is a key another signer already declares. |
| `signer` | address | yes | The address tried first, with optional `fallbacks`. |

An address is one of two shapes.

| Shape | Fields | Meaning |
|---|---|---|
| Transit | `backend`, `transit_key`, `transit_mount` | Signs with an OpenBao Transit key of type `ed25519`, `rsa-2048`, `rsa-3072` or `rsa-4096`. `backend` names a declared `kind = "openbao"` backend and supplies its address, token, CA and `timeout_ms`. `transit_mount` defaults to `transit`. |
| SSH agent | `ssh_agent` | Signs with the agent listening on this socket path. A leading `~` is expanded. |

An Ed25519 key is signed with Transit's defaults. An RSA key is signed with
`hash_algorithm = "sha2-512"` and `signature_algorithm = "pkcs1v15"`, which
makes an `rsa-sha2-512` SSH signature. The public key of an RSA Transit key is
a PEM `SubjectPublicKeyInfo`, which `trg` converts to the SSH form to compare
it with `public_key`. A Transit request that is not answered within the
backend's `timeout_ms` counts as unreachable.

Only the primary address takes `fallbacks`: a non-empty array of addresses
tried in order, and the order may start with either shape. A fallback cannot
carry `fallbacks` of its own.

An address that is neither shape, an undeclared `backend`, a `backend` that is
not an OpenBao backend, an empty `fallbacks` array and a nested `fallbacks`
are all rejected when the config loads.

### Fall-through

A signer falls through to the next address only when the current one could not
be asked or has declined, never when it answered with a refusal.

| Address | Outcome | Next |
|---|---|---|
| Transit | Backend unreachable, timeout, or a transport error | Falls through |
| Transit | HTTP 403, so the token was rejected | Falls through |
| Transit | Transit key is missing, is not an `ed25519` or RSA key, or its public key differs from `public_key` | Stops |
| Transit | Malformed response | Stops |
| Transit | The signature does not verify against `public_key`, so no `.sig` is written | Stops |
| SSH agent | Socket missing or connection refused | Falls through |
| SSH agent | Key not listed by the agent | Falls through |
| SSH agent | Signing fails after the key was listed, such as a denied approval prompt | Stops |

When a later address signs, `trg` writes a warning to stderr naming the signer,
why each earlier address failed, and which address answered.

## Skills settings

The `[skills]` table holds the settings of `trg ai skills`. It is read from two
optional files, and neither has to exist:

- the global config described under [Location](#location)
- the project file `.config/trg/config.toml` in the project root

The project file overrides the global one, key by key. `exclude` lists are
replaced as a whole, never merged. `--no-config` ignores both files.

The project root is the nearest ancestor of the working directory that holds a
`.config/trg/` directory, else the git top level, else the working directory.

A project file may contain only `[skills]`. Any other top-level table, such as
`[mcp]` or `[secrets]`, is an error that names the file and the table, because
a checked-out repository must not be able to change how `trg` reaches
credentials or servers.

```toml trg-example=fragment
[skills]
mode = "auto"                 # "auto", "symlink" or "copy"
lockfile = true
gitignore = "auto"            # "auto", "always" or false
full_depth = false
include_internal = false
exclude = ["draft-*"]         # skill names or glob patterns
duplicates = "first"          # "first" or "error"
symlinks = "follow"           # "follow" or "reject"

[skills.agents]
include = []
exclude = []
default = []

[skills.well_known]
max_index_size = "1MiB"       # bytes as an integer, or text such as "512KiB"
```

`scope` (`"project"` or `"global"`), `[skills.audit]` (`enabled`, `exclude`
with `owner/repo` or `owner/repo@skill` entries) and `[skills.git]`
(`submodules`, `"same-host"` or `"all"`) are global-only. In the project file
they are ignored with a warning. Unknown keys and invalid values also warn and
are ignored, so a bad setting never blocks a command.

Both files are limited to 256 KiB, and a project file that is a symlink leaving
the project directory is refused.

### Changing settings

`trg ai skills config` reads and edits these files and keeps their comments.
Writes go to the project file unless `-g` selects the global one.

```sh
trg ai skills config
trg ai skills config get mode
trg ai skills config set mode copy
trg ai skills config set --global scope global
trg ai skills config set exclude draft-* wip-*
trg ai skills config unset mode
trg ai skills config init --local
trg ai skills config init --global --force
trg ai skills config edit --global
trg ai skills config validate
trg ai skills config path
trg ai skills config --output-format json
```

## Validation

- `url` must resolve to a non-empty, non-whitespace string.
- Header values must be non-empty after resolution.
- Each `vars` entry is resolved before any `url`/header resolution — the
  first missing required env aborts loading.
- Every `{ var = "name" }` reference must have a matching `vars` entry.

## Secret handling

- Resolved `url` and header values are wrapped in `SecretString` and only
  exposed at the point of building the outgoing HTTP request.
- Secrets stay in environment variables and are pulled in through `vars`.
  They never need to live in the config file.

## OAuth

`trg mcp proxy` engages OAuth 2.1 (Authorization Code + PKCE) automatically
when the remote endpoint advertises it via RFC 9728 / RFC 8414 discovery and
no `Authorization` header was supplied in the server's `headers`. No config
field opts in — discovery is the trigger.

If you provide `Authorization` in `headers` (e.g. a long-lived PAT), OAuth
is skipped entirely and the static header is used as-is.

### Credential storage

Tokens are persisted in the backend the server names, or in the macOS Keychain
when it names none. See [`[secrets.backends.<name>]`](#secretsbackendsname)
for the layout each backend uses.

The full `rmcp::StoredCredentials` payload (client id, token response,
granted scopes, issued-at timestamp) is JSON-serialised and stored as a single
entry. There is **no** on-disk fallback — if the backend fails for any reason
other than "no such entry", the command aborts with the underlying error.

### First-run vs subsequent runs

- First invocation against a new OAuth server opens the system browser at
  the provider's authorization URL and waits up to 5 minutes for the
  callback on `http://127.0.0.1:<random-port>/oauth/callback`. The
  authorization URL is also echoed on stderr so it can be pasted manually
  if `open(1)` cannot launch a browser.
- Subsequent invocations read the token from the server's backend; the
  browser is not opened. Expired access tokens refresh transparently via the
  refresh token.

### Clearing credentials

Either:

```sh
trg mcp auth logout --server <name>
```

or, for a Keychain-backed server, directly via `security(1)`:

```sh
security delete-generic-password -s "trg MCP Credentials" -a <name>
```

`trg mcp auth logout` is idempotent when no entry exists. The raw
`security delete-generic-password` command typically exits with a non-zero
status if there is no matching item; scripts should account for that.

### Limitations

- **Platform**: the `keychain` backend is macOS only. The `openbao` backend
  works anywhere `trg` runs.
- **Interactive only**: a TTY on stdin and stderr is required for the
  browser handshake. Headless environments fail with
  `stdin/stderr is not a TTY; OAuth requires an interactive browser session`.
- **No multi-instance coordination**: if two `trg mcp proxy` children for
  the same server start at the same instant with an empty Keychain entry,
  two browser tabs may open. Subsequent invocations are silent.

## `[mcp.serve]`

Settings for `trg mcp serve`, the local gateway that relays to every
`[mcp.servers.<name>]`. See
[Serve your MCP servers from one local gateway](../how-to/serve-mcp-servers-from-one-gateway.md).

```toml
[mcp.serve]
listen = "127.0.0.1:7878"
token = { env = "TRG_GATEWAY_TOKEN" }

[mcp.servers.linear]
url = "https://mcp.linear.app/mcp"
```

| Field    | Meaning                                                                                              |
| -------- | ---------------------------------------------------------------------------------------------------- |
| `listen` | Loopback socket address to bind. A non-loopback address, or port 0, is refused. `--listen` overrides it. |
| `token`  | What hosts present as `Authorization: Bearer`. An `{ env = ... }` or secrets backend var. A literal, or an env var with a `default`, is refused, and so is a value with leading or trailing whitespace. |

The section is optional for every other command, and a malformed one stops
`trg mcp serve` only: `proxy`, `auth`, `list` and the secrets commands still
load. Unknown fields in it are rejected when `serve` reads it.

## `[exec.<name>]`

An entry names a command `trg exec run --name <name>` execs into, with its own `env`
resolved the same way a server's `vars` are: a literal, `{ env = ... }`,
`{ backend = ..., path = ..., key = ... }`, or
`{ backend = ..., ref = "op://..." }`. `trg exec list` prints every declared
name.

```toml trg-example=skip
[exec.<name>]
command = "<program>"
args    = ["<arg>", "..."]      # optional
unset   = ["<ENV_NAME>", "..."] # optional

[exec.<name>.env]
<VAR-NAME> = "<literal>"        # or { env = "...", default = "..." }
                                 # or { backend = "...", path = "...", key = "..." }
                                 # or { backend = "...", ref = "op://..." }
```

| Field     | Type                  | Required | Notes                                                                 |
| --------- | --------------------- | -------- | ---------------------------------------------------------------------- |
| `command` | string                | yes      | Program to exec into. Looked up on `PATH` the same as a shell would.  |
| `args`    | array of strings      | no       | Passed before anything typed on the `trg exec run` command line meant for the launched command. |
| `unset`   | array of strings      | no       | Names removed from the inherited environment before `env` is applied. |
| `env`     | table of `VarSource`, or an array of them | no       | Resolved into the child's environment; see [Variables](#variables-mcpserversnamevars) and its [Composition in `[exec.<name>.env]`](#composition-in-execnameenv) subsection for the accepted shapes. |

`[exec]` must contain at least one entry — an empty or missing table fails
with `no [exec] entries in config`. Unknown fields inside an entry are
rejected (`deny_unknown_fields`).

The launched command replaces the `trg` process (`exec(2)`): same pid, no
supervisor left to forward a signal through or catch a crash. Only a failure
to start is reported back, in `--output-format text` or `json`.

`--env KEY=VALUE` on the command line is for a one-off literal like `DEBUG=1`,
applied after the entry's own `env`. It is not a place for a secret: like
every other flag it lands in `argv` and shell history. A secret belongs in the
entry's `env` table as a `{ backend = ..., path = ..., key = ... }` or
`{ backend = ..., ref = "op://..." }`.

## Examples

### Minimal — literal endpoint, no auth, no vars

```toml
[mcp.servers.local]
url = "http://127.0.0.1:8787/mcp"
```

Use with: `trg mcp proxy --server local`.

### Token from the environment via vars

```toml
[mcp.servers.prod]
url = "https://mcp.example.com/v1"

[mcp.servers.prod.vars]
token = { env = "PROD_MCP_TOKEN", default = "Bearer dev-only" }

[mcp.servers.prod.headers]
Authorization = { var = "token" }
X-Tenant      = "acme"
```

### Token read straight from a secrets backend

```toml
[secrets.backends.homelab]
kind = "openbao"
addr = { env = "BAO_ADDR" }
mount = "kv"
path_prefix = "trg"
owner = "alice"
token_file = "~/.vault-token"

[mcp.servers.memorizer]
url = "https://mcp.example.com/mcp"

[mcp.servers.memorizer.vars]
token = { backend = "homelab", path = "mcp/memorizer", key = "token" }

[mcp.servers.memorizer.headers]
Authorization = ["Bearer ", { var = "token" }]
```

Nothing has to be exported into the environment first. Write the value once
with `trg secret put --backend homelab --path mcp/memorizer --key token` and
every server naming that declaration reads the same value.

### Token read from a 1Password item

```toml
[secrets.backends.personal]
kind    = "onepassword"
account = "my.1password.com"

[mcp.servers.memorizer]
url = "https://mcp.example.com/mcp"

[mcp.servers.memorizer.vars]
token   = { backend = "personal", ref = "op://Ops/deploy-keys/api-token" }
account = { backend = "personal", ref = "op://Ops/deploy-keys/staging/account-id" }

[mcp.servers.memorizer.headers]
Authorization = ["Bearer ", { var = "token" }]
X-Account     = [{ var = "account" }]
```

Each `ref` is what the item's `Copy Secret Reference` button puts on the
clipboard, so nothing has to be transcribed. The second one reaches a field
in the item's `staging` section. Both name the same item, so loading this
config costs one `op item get`, not two.

### URL composed from static + env-sourced pieces

```toml
[mcp.servers.composed]
url = [
    "https://",
    { var = "host" },
    "/",
    { var = "api" },
    "/stream",
]

[mcp.servers.composed.vars]
host  = { env = "MCP_HOST" }
api   = "v1"
token = { env = "MCP_TOKEN" }

[mcp.servers.composed.headers]
Authorization = ["Bearer ", { var = "token" }]
```

### Endpoint and token both env-sourced (whole strings)

```toml
[mcp.servers.staging]
url = { var = "endpoint" }

[mcp.servers.staging.vars]
endpoint = { env = "STAGING_MCP_URL" }
token    = { env = "STAGING_MCP_TOKEN" }

[mcp.servers.staging.headers]
Authorization = { var = "token" }
```

If either env var is unset at the time `trg mcp proxy` runs, the command
fails fast with the variable name in the error.

### OAuth credentials in OpenBao, one server still on the Keychain

```toml
[secrets.backends.work]
kind = "openbao"
addr = { env = "BAO_ADDR", default = "http://127.0.0.1:8200" }
mount = "secret"
path_prefix = "trg"
owner = "alice"
token_file = "~/.vault-token"

[mcp.servers.internal]
url = "https://mcp.internal.example.com/mcp"
secrets = "work"

[mcp.servers.github]
url = "https://api.githubcopilot.com/mcp/"
```

`internal` stores its OAuth credentials at
`secret/data/trg/mcp/<hostname>/internal`. `github` names no backend, so it
keeps using the macOS Keychain exactly as it did before `[secrets]` existed.

### An exec entry with a token from a secrets backend

```toml
[secrets.backends.homelab]
kind = "openbao"
addr = { env = "BAO_ADDR" }
mount = "kv"
path_prefix = "trg"
owner = "alice"
token_file = "~/.vault-token"

[exec.claude]
command = "claude"
args    = ["--dangerously-skip-permissions"]
unset   = ["ANTHROPIC_API_KEY"]

[exec.claude.env]
ANTHROPIC_AUTH_TOKEN = { backend = "homelab", path = "exec/claude", key = "token" }
```

```sh
trg exec run --name claude -- --resume
```

## Error reference

| Error                                             | Meaning                                                         |
| ------------------------------------------------- | --------------------------------------------------------------- |
| `` no `[mcp.serve]` section in config `` | `trg mcp serve` ran with no `[mcp.serve]` table. |
| `` `[mcp.serve]` needs a `listen` address, or pass `--listen` `` | Neither the config nor the command line gave an address. |
| `` `[mcp.serve]` needs a `token`, ... `` | `token` is missing. |
| `` `[mcp.serve].token` must not be written into the config file ... `` | `token` was a literal string, or an env var with a `default`. |
| `` `[mcp.serve].token` resolved to an empty value `` | The variable or secret named by `token` is empty. |
| `` `[mcp.serve].token` has leading or trailing whitespace ... `` | The resolved token is padded with whitespace; remove it from the stored secret. |
| `config file not found at <path>`                 | No file at the resolved config path.                            |
| `no [mcp.servers] section in config`              | `[mcp]` missing, or `[mcp.servers]` is empty.                   |
| `unknown MCP server <name> — known: ...`          | `--server` does not match any `[mcp.servers.<name>]` key.       |
| `MCP server url must not be empty`                | Resolved URL is empty or whitespace.                            |
| `invalid header name <name>: ...`                 | Header key is not a valid HTTP header name.                     |
| `could not decode header <name>: ...`             | Resolved header value is empty/whitespace or not a valid value. |
| `duplicate header <name> collides with <existing> after canonicalization` | Two header keys map to the same canonical name (e.g. `Authorization` and `authorization`). |
| `environment variable <NAME> is required but unset` | A `vars` entry's env had no `default` and the env var was missing. |
| `` ... `fallbacks` must list at least one address `` | `fallbacks` is empty. |
| `` secret ... could not be read from any of its addresses `` | Every address, the var's own and each of its `fallbacks`, failed. The message lists each backend tried and why. |
| `var ... found nothing at that path` | A secret var's `path` has never been written. The message names the `trg secret put` that writes it. |
| `var ... found no such key there` | The path exists but holds different keys. The message lists the keys that are there, never their values. |
| `... names backend <name>, which is not declared; declared: ...` | A var's `backend` matches no `[secrets.backends.<name>]` entry, so there is no `kind` to say how the var should have been addressed. |
| `... names backend <name>, but no secrets backends are declared` | The same, in a config with no `[secrets.backends]` at all. |
| `` ... which is addressed with `ref`, not `path` and `key` `` | A var used `path` and `key` against a `onepassword` backend. The message spells out the `ref` line to replace it with. |
| `` ... which is addressed with `path` and `key`, not `ref` `` | A var used `ref` against a `keychain` or `openbao` backend. |
| `` ... which is addressed with `secret`, not `path` and `key` `` | A var used `path` and `key`, or `ref`, against a `gcp_secret_manager` backend. The message spells out the line to replace it with. |
| `` ... which is addressed with `path` and `key`, not `secret` `` | A var used `secret` against a `keychain` or `openbao` backend. |
| `` backend `<name>`: `path` needs `key` as well; `key` is missing `` | A table gave `path` without `key`. Raised while the file is parsed. The reverse reads `` `key` needs `path` as well ``. |
| `` backend `<name>`: no address; give `path` and `key` ... `` | A table named a backend and nothing to address in it. The message lists the three spellings. |
| `` backend `<name>`: ... mix address spellings; use exactly one of `path` and `key`, `ref`, or `secret` `` | A table combined fields from more than one spelling, such as `secret` with `path`, or `ref` with `key`. The message names the fields it found. |
| `` invalid `secret`: Secret Manager secret id `...` ... `` | The secret id is empty, longer than 255 characters, holds a character other than ASCII letters, digits, `-` and `_`, or starts with `-`. A resource name such as `projects/p/secrets/s` is not an id. |
| `` secret `<id>` does not exist in project `<project>`; `trg` adds versions and never creates the secret itself ... `` | A write, or a mirror run, named a Secret Manager secret that is not there. Create it first, for example with Terraform. |
| `` 1Password secret reference `...` must start with `op://` `` | The `ref` is not a secret reference. Use the item's `Copy Secret Reference` button. |
| `` 1Password secret reference `...` must be `op://<vault>/<item>/<field>` or `op://<vault>/<item>/<section>/<field>` `` | The reference has too few or too many segments. |
| `` 1Password secret reference `...` must not contain an empty segment `` | A `//` or a trailing `/` left a vault, item, section, or field name empty. |
| `` 1Password secret reference `...` must not start with `-` in its <vault/item> `` | The vault or the item/title started with `-`, which `op` would read as a flag rather than a value to look up. Only the vault and item are checked this way; a section or field named `-foo` is unaffected. |
| `` 1Password secret reference `...` carries `?<query>`, which is not a query `op read` documents; ... `` | The query is not `attribute=<attribute>`, `attr=<attribute>` or `ssh-format=openssh`, or a second parameter follows it. |
| `` `<field>` in 1Password item `<item>` is ambiguous: ...; name a section, or address the field by its id, to pick one `` | More than one field matched that name: 1Password does not require labels to be unique within a section or across an item's sections. The message lists each match as `<section>/<field>` (or bare `<field>` when unsectioned), never a value. |
| `` no secret named `<name>` is declared; declared: ... `` | `trg secret get --name` named a secret with no `[secrets.vars.<name>]` table. |
| `` `[secrets.mirrors.<name>]`: `targets` must name at least one target `` | A mirror declares an empty `targets` array. |
| `` `[secrets.mirrors.<name>]`: target backend `<backend>` is of kind `<kind>`, which `trg` only reads from `` | A mirror's target names a `onepassword` backend. |
| `` `[secrets.mirrors.<name>]`: backend `<backend>` is of kind `<kind>`, but a Transit key needs an `openbao` backend `` | A Transit target names a backend that is not of kind `openbao`. |
| `` a Transit target is `{ backend, transit_key }` ... and cannot also carry `path`, `key`, `ref` or `secret` `` | A Transit target also carries a var's address fields. Raised while the file is parsed. |
| `` a Transit target needs `transit_key` `` | A target sets `transit_mount` without `transit_key`. Raised while the file is parsed. |
| `` `[secrets.mirrors.<name>]`: the source and a target are the same address `` | The source and one target address the same value. |
| `` `[secrets.mirrors.<name>]`: target key `source` is reserved `` | A mirror's target key is `source`, which holds the reference the value came from. |
| `` `[secrets.mirrors.<name>]`: target ... is listed more than once `` | A mirror lists the same target twice. |
| `` `[secrets.mirrors.<name>]`: target ... is already a target of `[secrets.mirrors.<other>]` `` | Two mirrors would write the same value. |
| `` `[secrets.mirrors.<name>]`: path `...` in backend `...` is also written by `[secrets.mirrors.<other>]` from a different source `` | Two mirrors with different sources write the same path, so their `source` key would overwrite each other. |
| `` `[secrets.mirrors.<name>]` <side> ... `` | A side of a mirror, `source` or `targets[<i>]`, failed to resolve as a var does, such as naming an undeclared backend. |
| `` `<field>` cannot come from a secrets backend `` | A `[secrets.backends.*]` `addr` or `token` used `{ backend = ... }`. |
| `undefined variable <NAME> referenced; declare it in [mcp.servers.<name>.vars]` | `{ var = "..." }` references a name not present in `vars`. |
| TOML parse errors                                 | Unknown fields, malformed TOML, or `{ env = "..." }` used directly in `url`/headers (must go through `vars`). |
| `<name> is not a declared secrets backend; declared: ...` | A server's `secrets` field names a backend with no `[secrets.backends.<name>]` entry. |
| `` `addr` must use `https://` for a remote OpenBao ... `` | Plain `http://` was given for a non-loopback host. The token would go out in cleartext. |
| `declare exactly one of token_file or token, not ...` | The openbao backend declared neither token source, or both. |
| `the token file at <path> is readable by other users` | The token file's mode grants group or other access. Run `chmod 600`. |
| `OpenBao at <addr> has no <mount> mount, or it is not a KV v2 mount` | The mount name is wrong, or the mount is KV v1. |
| `OpenBao rejected the token (...); run bao login and retry` | The token is absent, expired, or lacks a policy for the path. |
| `OpenBao at <addr> redirected <status> to a different origin` | The instance answered a redirect leaving the `addr` origin, meaning any change of scheme, host, or port. The token is not followed there. Point `addr` at the active node or a load balancer. |
| `no [exec] entries in config`                     | `[exec]` is missing or empty.                                   |
| `unknown exec entry <name> — known: ...`          | The name given to `trg exec run --name` does not match any `[exec.<name>]` key. |
