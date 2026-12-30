//! A real NATS server for integration tests.
//!
//! [`NatsTestServer`] is a JetStream-enabled server, picked from the first backend that applies:
//!
//! 1. **External**: the server at the URL in [`TEST_URL_ENV`] (`TROGON_NATS_TEST_URL`). CI that
//!    already runs a server sets it. Nothing is started, and every [`NatsTestServer::start`] returns
//!    that same server, so tests do not get an isolated instance; give them distinct subjects, streams
//!    and buckets.
//! 2. **Local binary**: a `nats-server` found on `PATH`, started on a free loopback port with
//!    `-js` and a temporary store directory. This is the fast path for development.
//! 3. **Docker**: a `nats` container through `testcontainers-modules`, only when the
//!    `test-support-docker` feature is on.
//!
//! When none applies, [`NatsTestServer::start`] fails with [`StartError::NoBackend`]. A test that
//! prefers to be skipped on a machine without a server calls [`NatsTestServer::shared_or_skip`] and
//! sets [`SKIP_ENV`] (`TROGON_NATS_TEST_SKIP=1`) there; without it the test fails loudly, so a CI
//! job that lost its server does not pass by testing nothing.
//!
//! # Cleanup
//!
//! Dropping a dedicated server stops it. A [`shared`](NatsTestServer::shared) server lives in a static,
//! which Rust never drops, and a test run can also die by SIGKILL or abort. So a started server is
//! also tied to its test process by a small `sh` supervisor that reads a pipe the test process holds
//! open. When the process ends for any reason the kernel closes the pipe, the supervisor sees
//! end-of-file, and it stops the server (or removes the container). On non-Unix targets there is no
//! supervisor and only `Drop` cleans up a local server.

mod local;
mod subscription_barrier;

#[cfg(feature = "test-support-docker")]
mod docker;
#[cfg(unix)]
mod lifeline;

mod server;
mod start_error;

pub use server::NatsTestServer;
pub use start_error::StartError;

pub use subscription_barrier::{confirm_subscribed, ConfirmSubscribedError};

/// The variable that names an already running server to use instead of starting one.
pub const TEST_URL_ENV: &str = "TROGON_NATS_TEST_URL";
/// Set to `1` to let [`NatsTestServer::shared_or_skip`] skip a test when no backend is available.
pub const SKIP_ENV: &str = "TROGON_NATS_TEST_SKIP";

#[cfg(test)]
#[path = "test_support_tests.rs"]
mod tests;
