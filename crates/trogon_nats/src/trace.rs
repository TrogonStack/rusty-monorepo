//! Trace context propagation over NATS message headers.
//!
//! [`inject`] writes an OpenTelemetry [`Context`] into a [`HeaderMap`] and [`extract`] reads one
//! back, through the text-map propagator installed with
//! [`opentelemetry::global::set_text_map_propagator`]. With a W3C `TraceContextPropagator` that
//! is the `traceparent` and `tracestate` headers. With no propagator installed both are no-ops,
//! and [`extract`] returns an empty context.
//!
//! ```
//! use trogon_nats::trace::{extract, inject};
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
    opentelemetry::global::get_text_map_propagator(|propagator| propagator.extract(&HeaderExtractor(headers)))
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

/// Adapts a mutable [`HeaderMap`] to the [`Injector`] a propagator writes to.
pub struct HeaderInjector<'a>(pub &'a mut HeaderMap);

impl Injector for HeaderInjector<'_> {
    fn set(&mut self, key: &str, value: String) {
        let Some(name) = existing_name(self.0, key).or_else(|| HeaderName::try_from(key).ok()) else {
            return;
        };
        self.0.insert(name, value.as_str());
    }
}

/// Adapts a [`HeaderMap`] to the [`Extractor`] a propagator reads from.
pub struct HeaderExtractor<'a>(pub &'a HeaderMap);

impl Extractor for HeaderExtractor<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        if let Some(value) = self.0.get(key) {
            return Some(value.as_str());
        }
        self.0
            .iter()
            .find(|(name, values)| name_matches(name, key) && !values.is_empty())
            .and_then(|(_, values)| values.first())
            .map(|value| value.as_str())
    }

    fn keys(&self) -> Vec<&str> {
        self.0.iter().map(|(name, _)| AsRef::<str>::as_ref(name)).collect()
    }

    fn get_all(&self, key: &str) -> Option<Vec<&str>> {
        let values: Vec<&str> = self
            .0
            .iter()
            .filter(|(name, _)| name_matches(name, key))
            .flat_map(|(_, values)| values.iter().map(|value| value.as_str()))
            .collect();
        (!values.is_empty()).then_some(values)
    }
}

fn name_matches(name: &HeaderName, key: &str) -> bool {
    AsRef::<str>::as_ref(name).eq_ignore_ascii_case(key)
}

/// The spelling the map already uses for `key`, so a set replaces a value that differs only in case
/// instead of adding a second header.
fn existing_name(headers: &HeaderMap, key: &str) -> Option<HeaderName> {
    headers
        .iter()
        .find(|(name, _)| name_matches(name, key))
        .map(|(name, _)| name.clone())
}
