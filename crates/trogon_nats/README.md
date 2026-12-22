# trogon_nats

NATS building blocks for TrogonStack services. The connection layer reads the
same environment variables as the `nats` CLI and wires authentication, TLS, and
mutual TLS onto [`async-nats`](https://docs.rs/async-nats).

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

| Variable | Meaning |
| --- | --- |
| `NATS_URL` | Comma-separated servers. Defaults to `localhost:4222`. |
| `NATS_CREDS` | Path to a `.creds` file. |
| `NATS_NKEY` | NKey seed, or a path to a seed file. |
| `NATS_USER`, `NATS_PASSWORD` | User and password. A user without a password is a token. |
| `NATS_TOKEN` | Token. |
| `NATS_JWT`, `NATS_SEED` | JWT, signed with the seed when one is given. |
| `NATS_CA` | CA certificate that replaces the system roots. |
| `NATS_CERT`, `NATS_KEY` | Client certificate and key for mutual TLS. Set both or neither. |
| `NATS_TLS_DISABLED` | `true`, `1`, or `yes` turns TLS off. TLS is on otherwise. |

Secret values (`NATS_PASSWORD`, `NATS_TOKEN`, `NATS_NKEY`, `NATS_JWT`,
`NATS_SEED`) may be a literal, `file://path`, or `env://NAME`. Empty values count
as unset. Secrets are redacted in `Debug` output.

Authentication precedence, first match wins:

1. `NATS_CREDS`
2. `NATS_NKEY`
3. `NATS_USER` with `NATS_PASSWORD`
4. `NATS_TOKEN`, or `NATS_USER` alone
5. `NATS_JWT`
6. userinfo in a `NATS_URL` server (`nats://user:pass@host`, `nats://token@host`)

async-nats does not send URL userinfo, so the crate strips it from each server
address and uses it as authentication only when nothing above resolved.
Userinfo is percent-decoded; encode `/`, `?`, and `#` in a password. Servers
that carry different userinfo are reported when you connect.

`NATS_TLS_DISABLED` is read only from the environment passed to `resolve`, so no
flag or config file can turn TLS off. Contradictory TLS settings, such as a
certificate without a key, are kept and reported when you connect rather than
connecting some other way.

`ReadEnv` abstracts the environment. `SystemEnv` reads the process environment,
and `HashMap<String, String>` works for tests.

## Features

| Feature | Default | Effect |
| --- | --- | --- |
| `aws-lc-rs` | yes | TLS with the aws-lc-rs crypto backend. |
| `ring` | no | TLS with the ring crypto backend. |
| `jetstream` | no | `jetstream`: error classifiers, `ensure_stream`/`ensure_kv`/`ensure_object_store`, `with_timeout`. |
| `opentelemetry` | no | `trace::inject` and `trace::extract`: W3C trace context over message headers. |
| `tracing-opentelemetry` | no | `trace::inject_current` follows the current `tracing` span. |
| `test-support` | no | `mocks` and `test_support`: client doubles and a real server fixture. |
| `test-support-docker` | no | Lets the fixture start a `nats` container through Docker. |

With `default-features = false`, enable exactly one of `aws-lc-rs` and `ring`.
Before connecting, the crate installs the rustls default provider for the
enabled backend only if none is installed yet, preferring `aws-lc-rs` when both
are enabled, so it never conflicts with a provider the application chose. With
neither backend, install a provider yourself.

NKey signing is not supported yet. `NATS_CREDS`, `NATS_NKEY`, and `NATS_JWT`
still resolve into the same configuration, but connecting with them fails with
`SettingError::SigningUnsupported` instead of connecting unauthenticated. A seed
is recognized by its shape (58 base32 characters starting with `SO`, `SA`, or
`SU`) because the checksum is not verified. Signing returns once async-nats
moves off nkeys 0.4, whose curve25519-dalek 4 dependency carries
RUSTSEC-2026-0620.

`ConnectError::ConnectionFailed` names the kind of failure and never the server
addresses, so it is safe to forward to remote clients.

## Client traits

`client` splits the connection into one trait per operation (`PublishClient`,
`RequestClient`, `SubscribeClient`, `QueueSubscribeClient`, `FlushClient`),
all implemented for `async_nats::Client`. Take the narrow trait a function
needs and it runs against the real client or a test double.

## Trace context

With `opentelemetry`, `trace::inject(&mut headers, &cx)` and
`trace::extract(&headers)` use the globally installed text-map propagator, so
set one (for example `TraceContextPropagator`) at startup. Header names are
matched case-insensitively when reading. With `tracing-opentelemetry`,
`trace::inject_current` injects the current `tracing` span; without it, the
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

Provision resources idempotently with `ensure_stream`, `ensure_kv` and
`ensure_object_store`. Each reads the resource, creates it when JetStream says
it is absent, re-reads it when it loses a create race, and then compares the
configuration with the one you declared:

```rust
use trogon_nats::jetstream::{ensure_kv, DriftPolicy, EnsureOptions};

let ensured = ensure_kv(&js, config, &EnsureOptions::new(DriftPolicy::Fail)).await?;
let bucket = ensured.handle;
```

- `DriftPolicy::Fail` returns the drifted fields with expected and actual values.
- `DriftPolicy::Update` writes only the drifted fields onto the live configuration
  and refuses, writing nothing, when a field the server cannot change (storage,
  retention, mirror) drifted.
- `DriftPolicy::Ignore` logs the drift and reports it in `Ensured::drift`.

By default only fields you set to something other than the default are compared,
so settings an operator chose (replicas, retention limits) are left alone. Name
the fields to enforce, defaults included, with `Fields::Only(..)`.

`kv_stream_name("b")` and `object_store_stream_name("b")` give the `KV_b` and
`OBJ_b` stream names. `with_timeout(op, limit, fut)` bounds a call with a typed
error. The `ensure_*` functions work against the `StreamProvisioner`,
`KeyValueProvisioner` and `ObjectStoreProvisioner` traits, which
`async_nats::jetstream::Context` implements; `jetstream::mocks::MockJetStream`
(with `test-support`) implements them in memory.
