# trogon_nats

NATS building blocks for TrogonStack services. The connection layer implements
[ADR-64, NATS Client Connection Environment Variables](https://github.com/nats-io/nats-architecture-and-design/pull/442),
and wires authentication, TLS, and mutual TLS onto
[`async-nats`](https://docs.rs/async-nats).

## Install

The crate is published to the TrogonStack registry. Register it once in
`.cargo/config.toml`:

```toml
[registries.trogonstack]
index = "sparse+https://trogonstack.github.io/cargo-registry/"
```

Then depend on it:

```toml
[dependencies]
trogon_nats = { version = "0.1", registry = "trogonstack" }
```

## Connect

```rust
use trogon_nats::{connect, NatsConfig, SystemEnv, DEFAULT_TIMEOUT};

let config = NatsConfig::from_env(&SystemEnv);
let client = connect(&config, DEFAULT_TIMEOUT).await?;
```

`connect` returns before any server answers and keeps dialing in the
background. `connect_or_fail` dials once and fails if no server answers, and
`connect_once` makes a single pass with caller-supplied authentication for a
connection that serves one request. Each has a `_with` variant that takes a
closure to adjust the options after the defaults:

```rust
use trogon_nats::{connect_with, NatsConfig, DEFAULT_TIMEOUT};

let client = connect_with(&config, DEFAULT_TIMEOUT, |opts| opts.name("worker")).await?;
```

To build the `ConnectOptions` yourself (event callbacks, inbox prefix, metrics),
call `connect_options(&config, &env)`. It applies authentication and TLS, reports
misconfiguration, and installs a rustls crypto provider if none is installed.
Dial `config.servers` with the result.

## Environment variables

`NatsConfig::from_env(&env)` (or `NatsSettings::from_env(&env).resolve(&env)`)
is the explicit opt-in step of ADR-64: nothing reads the environment unless you
call it. It never connects, reads a context file, or changes the environment.
Settings an application puts on a `NatsSettings` field itself take precedence
over what the environment supplies, and the defaults of `async-nats` apply
when nothing is set. Empty values count as unset.

| Variable | Meaning |
| --- | --- |
| `NATS_URL` | Comma-separated servers, surrounding whitespace ignored. Defaults to `localhost:4222`. |
| `NATS_USER`, `NATS_PASSWORD` | User and password. A user without a password is a token. |
| `NATS_TOKEN` | Token sent with any identity, or by itself. |
| `NATS_CREDS` | Path to a `.creds` file. |
| `NATS_NKEY` | Path to an NKey seed file. Never an inline seed. |
| `NATS_JWT`, `NATS_SEED` | User JWT, signed with the seed. A JWT alone is a bearer JWT. |
| `NATS_CA` | CA certificate that replaces the system roots. |
| `NATS_CERT`, `NATS_KEY` | Client certificate and key for mutual TLS. Set both or neither. |
| `NATS_TLS_DISABLED` | Extension, see below. |

`NATS_PASSWORD`, `NATS_TOKEN`, `NATS_JWT` and `NATS_SEED` (and `NATS_USER` when it is
a token) may be a literal, `file://path`, or `env://NAME`. Secrets are redacted
in `Debug` output.

Identity precedence, first present wins:

1. `NATS_USER` with `NATS_PASSWORD`, or `NATS_USER` alone as a token
2. `NATS_CREDS`
3. `NATS_NKEY`
4. `NATS_JWT` with `NATS_SEED`
5. `NATS_JWT` alone as a bearer JWT

`NATS_TOKEN` accompanies the selected identity, or is the only credential when
there is none. When `NATS_USER` is already a token, `NATS_TOKEN` is a second
one and is an error. Userinfo in a `NATS_URL` server (`nats://user:pass@host`,
`nats://token@host`) is the last resort, used only when none of the above is
set; async-nats does not send it, so the crate strips it from each server
address. Userinfo is percent-decoded; encode `/`, `?`, `#`, and `,` anywhere in
it, and `:` in a user or token, where a raw one starts the password.

These are errors, reported when you connect and never by choosing another
identity or transport:

- `NATS_SEED` without `NATS_JWT`.
- `NATS_USER` as a token together with `NATS_TOKEN`.
- `NATS_CERT` without `NATS_KEY`, or the reverse.
- Servers that carry different URL userinfo.
- `NATS_CONTEXT` or `NATS_SOCKS_PROXY`, which this crate does not support.
- An unreadable credential or TLS file, or an unsupported reference scheme.

Errors name the variable and never its value.

### Partial support and extensions

- Credentials are read once, when the connection is set up. A reconnect sends
  the same ones, so a rotated creds file, seed, or JWT needs a new connection.
- Creds files, NKey seeds, and JWTs sign through `nkeys` 0.4, which depends on
  curve25519-dalek 4. Lock that at 4.1.4 or later, the patched release for
  RUSTSEC-2026-0620.
- `NATS_CONTEXT` and `NATS_SOCKS_PROXY` are not implemented, and setting either
  fails explicitly.
- Extension: TLS is required. `NATS_TLS_DISABLED` set to `true`, `1`, or `yes`
  (any letter case) is the only way to connect without TLS, and any other
  non-empty value is an error. It cannot be combined with `NATS_CA`,
  `NATS_CERT`, or `NATS_KEY`. It is read only from the environment passed to
  `resolve`, so no flag or config file can turn TLS off.

`ReadEnv` abstracts the environment. `SystemEnv` reads the process environment,
and `HashMap<String, String>` works for tests.

## Features

| Feature | Default | Effect |
| --- | --- | --- |
| `aws-lc-rs` | yes | TLS with the aws-lc-rs crypto backend. |
| `ring` | no | TLS with the ring crypto backend. |
| `jetstream` | no | `jetstream`: error classifiers, `with_timeout`. |
| `opentelemetry` | no | `trogon_nats::telemetry::{inject, extract}`: W3C trace context over message headers. |
| `tracing-opentelemetry` | no | `trogon_nats::telemetry::inject_current` follows the current `tracing` span. |
| `test-support` | no | `mocks` and `test_support`: client doubles and a real server fixture. |
| `test-support-docker` | no | Lets the fixture start a `nats` container through Docker. |

With `default-features = false`, enable exactly one of `aws-lc-rs` and `ring`.
Before connecting, the crate installs the rustls default provider for the
enabled backend only if none is installed yet, preferring `aws-lc-rs` when both
are enabled, so it never conflicts with a provider the application chose. With
neither backend, install a provider yourself.

`ConnectError::ConnectionFailed` names the kind of failure and never the server
addresses, so it is safe to forward to remote clients.

## Client traits

`client` splits the connection into one trait per operation (`PublishClient`,
`RequestClient`, `SubscribeClient`, `QueueSubscribeClient`, `FlushClient`),
all implemented for `async_nats::Client`. Take the narrow trait a function
needs and it runs against the real client or a test double.

## Trace context

With `opentelemetry`, `trogon_nats::telemetry::inject(&mut headers, &cx)` and
`trogon_nats::telemetry::extract(&headers)` use the globally installed text-map propagator, so
set one (for example `TraceContextPropagator`) at startup. Header names are
matched case-insensitively when reading. With `tracing-opentelemetry`,
`trogon_nats::telemetry::inject_current` injects the current `tracing` span; without it, the
current OpenTelemetry context.

## Testing

With `test-support`, `mocks::MockNatsClient` and `mocks::AdvancedMockNatsClient`
implement the client traits without a server: they record publishes and
subscriptions, answer requests with canned replies, and fail or hang on demand.

`test_support::NatsTestServer` is a real JetStream-enabled server for
integration tests: `start()` for a dedicated one, `shared()` for one per test
process, then `url()` and `client().await`. It picks the first backend that
applies:

1. the server at `TROGON_NATS_TEST_URL`, which CI can supply;
2. a `nats-server` binary on `PATH`, on a free port with a temporary store;
3. a `nats` container, with `test-support-docker` and a running Docker.

With none, it fails loudly. A test that should skip instead uses
`NatsTestServer::shared_or_skip()` and runs with `TROGON_NATS_TEST_SKIP=1`.
A started server also stops when the test process dies for any reason, SIGKILL
included. `confirm_subscribed(&client)` waits until the server has registered a
connection's subscriptions, which `flush` does not guarantee.

## JetStream

The `jetstream` feature (off by default) adds `trogon_nats::jetstream`.

Classify failures by what the server said, not by the error kind alone:

```rust
use trogon_nats::jetstream::errors::{AlreadyExists, NotFound, WrongLastRevision, WrongLastSequence};

if error.is_wrong_last_revision() { /* re-read and retry */ }
```

`is_not_found`, `is_already_exists`, `is_wrong_last_revision` and
`is_wrong_last_sequence` are implemented for the async-nats errors that carry
those answers (stream, KV bucket, object store, consumer, KV update/delete, and
publish). A timeout or a denied request is never reported as "not found".

`with_timeout(op, limit, fut)` bounds a call with a typed `TimedOutError`.
