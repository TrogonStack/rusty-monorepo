#![cfg(feature = "opentelemetry")]
#![allow(clippy::unwrap_used)]

#[cfg(feature = "tracing-opentelemetry")]
use opentelemetry::trace::TracerProvider as _;
use std::sync::Mutex;
#[cfg(feature = "tracing-opentelemetry")]
use tracing_subscriber::layer::SubscriberExt;

use async_nats::HeaderMap;
use opentelemetry::propagation::{Extractor, Injector};
use opentelemetry::trace::{SpanContext, SpanId, TraceContextExt, TraceFlags, TraceId, TraceState};
use opentelemetry::Context;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use trogon_nats::telemetry::{extract, inject, inject_current, HeaderExtractor, HeaderInjector};

/// The global propagator is process-wide, so tests that use it run one at a time.
static PROPAGATOR: Mutex<()> = Mutex::new(());

fn with_w3c_propagator<T>(f: impl FnOnce() -> T) -> T {
    let _guard = PROPAGATOR.lock().expect("propagator lock");
    opentelemetry::global::set_text_map_propagator(TraceContextPropagator::new());
    f()
}

fn sample_context() -> (Context, SpanContext) {
    let state = TraceState::from_key_value([("vendor", "value")]).unwrap();
    let span = SpanContext::new(
        TraceId::from_hex("4bf92f3577b34da6a3ce929d0e0e4736").unwrap(),
        SpanId::from_hex("00f067aa0ba902b7").unwrap(),
        TraceFlags::SAMPLED,
        true,
        state,
    );
    (Context::new().with_remote_span_context(span.clone()), span)
}

#[test]
fn round_trips_traceparent_and_tracestate() {
    with_w3c_propagator(|| {
        let (cx, span) = sample_context();
        let mut headers = HeaderMap::new();
        inject(&mut headers, &cx);

        assert_eq!(
            headers.get("traceparent").unwrap().as_str(),
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"
        );
        assert_eq!(headers.get("tracestate").unwrap().as_str(), "vendor=value");

        let extracted = extract(&headers);
        let got = extracted.span().span_context().clone();
        assert_eq!(got.trace_id(), span.trace_id());
        assert_eq!(got.span_id(), span.span_id());
        assert_eq!(got.trace_flags(), TraceFlags::SAMPLED);
        assert_eq!(got.trace_state().header(), "vendor=value");
        assert!(got.is_remote());
    });
}

#[test]
fn extract_without_headers_is_an_empty_context() {
    with_w3c_propagator(|| {
        let extracted = extract(&HeaderMap::new());
        assert!(!extracted.span().span_context().is_valid());
    });
}

#[test]
fn extract_without_headers_does_not_inherit_attached_context() {
    with_w3c_propagator(|| {
        let (cx, _) = sample_context();
        let _attached = cx.attach();
        let extracted = extract(&HeaderMap::new());
        assert!(!extracted.span().span_context().is_valid());
    });
}

#[test]
fn extract_ignores_header_name_case() {
    with_w3c_propagator(|| {
        let mut headers = HeaderMap::new();
        headers.insert("TraceParent", "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01");
        let extracted = extract(&headers);
        assert!(extracted.span().span_context().is_valid());
    });
}

#[test]
fn inject_replaces_an_existing_header_that_differs_in_case() {
    with_w3c_propagator(|| {
        let mut headers = HeaderMap::new();
        headers.insert("Traceparent", "stale");
        let (cx, _) = sample_context();
        inject(&mut headers, &cx);

        let traceparents: Vec<_> = headers
            .iter()
            .filter(|(name, _)| AsRef::<str>::as_ref(name).eq_ignore_ascii_case("traceparent"))
            .collect();
        assert_eq!(traceparents.len(), 1, "one traceparent header remains");
        assert!(traceparents[0].1[0].as_str().starts_with("00-4bf9"));
    });
}

#[test]
fn inject_replaces_all_case_variants_of_a_header() {
    with_w3c_propagator(|| {
        let mut headers = HeaderMap::new();
        headers.append("traceparent", "stale-lower");
        headers.append("Traceparent", "stale-title");
        let (cx, _) = sample_context();
        inject(&mut headers, &cx);

        let traceparents: Vec<_> = headers
            .iter()
            .filter(|(name, _)| AsRef::<str>::as_ref(name).eq_ignore_ascii_case("traceparent"))
            .collect();
        assert_eq!(traceparents.len(), 1);
        assert!(traceparents[0].1[0].as_str().starts_with("00-4bf9"));
    });
}

#[test]
fn inject_current_uses_the_attached_context() {
    with_w3c_propagator(|| {
        let (cx, _) = sample_context();
        let _attached = cx.attach();
        let mut headers = HeaderMap::new();
        inject_current(&mut headers);
        #[cfg(not(feature = "tracing-opentelemetry"))]
        assert!(headers.get("traceparent").is_some());
        #[cfg(feature = "tracing-opentelemetry")]
        assert!(headers.get("traceparent").is_none(), "no span, so no context");
    });
}

#[test]
fn extractor_reads_first_value_and_lists_all_keys() {
    let mut headers = HeaderMap::new();
    headers.append("Multi", "first");
    headers.append("Multi", "second");
    headers.insert("Other", "x");
    let extractor = HeaderExtractor(&headers);

    assert_eq!(extractor.get("multi"), Some("first"));
    assert_eq!(extractor.get("Multi"), Some("first"));
    assert_eq!(extractor.get_all("MULTI"), Some(vec!["first", "second"]));
    assert_eq!(extractor.get("missing"), None);
    assert_eq!(extractor.get_all("missing"), None);
    let mut keys = extractor.keys();
    keys.sort_unstable();
    assert_eq!(keys, ["Multi", "Other"]);
}

#[test]
fn injector_ignores_an_invalid_header_name() {
    let mut headers = HeaderMap::new();
    HeaderInjector(&mut headers).set("bad name", "v".to_owned());
    assert!(headers.is_empty());
}

#[cfg(feature = "tracing-opentelemetry")]
#[test]
fn inject_current_follows_the_tracing_span() {
    with_w3c_propagator(|| {
        let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
        let tracer = provider.tracer("trogon_nats_test");
        let subscriber = tracing_subscriber::registry().with(tracing_opentelemetry::layer().with_tracer(tracer));
        tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!("work");
            let _entered = span.enter();
            let mut headers = HeaderMap::new();
            inject_current(&mut headers);
            let value = headers.get("traceparent").unwrap().as_str().to_owned();
            assert!(value.starts_with("00-"), "traceparent: {value}");
        });
    });
}
