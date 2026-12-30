//! Trace context propagation over NATS message headers.
//!
//! [`inject`] writes an OpenTelemetry [`Context`] into a [`HeaderMap`] and [`extract`] reads one
//! back, through the text-map propagator installed with
//! [`opentelemetry::global::set_text_map_propagator`]. With a W3C `TraceContextPropagator` that
//! is the `traceparent` and `tracestate` headers. With no propagator installed both are no-ops,
//! and [`extract`] returns an empty context.
//!
//! ```
//! use trogon_nats::telemetry::{extract, inject};
//!
//! let mut headers = async_nats::HeaderMap::new();
//! inject(&mut headers, &opentelemetry::Context::current());
//! let parent = extract(&headers);
//! # drop(parent);
//! ```
//!
//! Header names are matched without regard to case when reading, because intermediaries are free
//! to change it. A header with several values reads as its first value.

use async_nats::{HeaderMap, HeaderName};
use opentelemetry::propagation::{Extractor, Injector};
use opentelemetry::Context;
#[cfg(feature = "tracing-opentelemetry")]
use tracing_opentelemetry::OpenTelemetrySpanExt;

mod extractor;
mod injector;

pub use extractor::HeaderExtractor;
pub use injector::HeaderInjector;

/// Writes the propagator's headers for `cx` into `headers`, replacing any value already there.
pub fn inject(headers: &mut HeaderMap, cx: &Context) {
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(cx, &mut HeaderInjector(headers));
    });
}

/// Reads the context the propagator finds in `headers`.
///
/// The result is the empty context when the headers carry none, so the caller can use it as a
/// parent unconditionally.
pub fn extract(headers: &HeaderMap) -> Context {
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&Context::new(), &HeaderExtractor(headers))
    })
}

/// Writes the current [`Context`] into `headers`.
///
/// This is the context set with [`Context::attach`], not the current `tracing` span; enable the
/// `tracing-opentelemetry` feature for [`inject_current`] to follow the span instead.
#[cfg(not(feature = "tracing-opentelemetry"))]
pub fn inject_current(headers: &mut HeaderMap) {
    inject(headers, &Context::current());
}

/// Writes the context of the current `tracing` span into `headers`.
///
/// It needs a `tracing_opentelemetry` layer on the subscriber, or the span carries no OpenTelemetry
/// context and nothing is written.
#[cfg(feature = "tracing-opentelemetry")]
pub fn inject_current(headers: &mut HeaderMap) {
    inject(headers, &tracing::Span::current().context());
}

fn name_matches(name: &HeaderName, key: &str) -> bool {
    AsRef::<str>::as_ref(name).eq_ignore_ascii_case(key)
}
