use clippy_utils::diagnostics::span_lint_and_then;
use rustc_hir::def_id::LOCAL_CRATE;
use rustc_hir::{Expr, ExprKind};
use rustc_lint::LateContext;

use crate::TELEMETRY_METRIC_CONSTRUCTION;
use crate::telemetry_literal::{INSTRUMENT_BUILDERS, in_test_file, receiver_is_type};

#[derive(Default)]
pub(crate) struct TelemetryMetricConstruction;

impl TelemetryMetricConstruction {
    pub(crate) fn check_expr<'tcx>(
        &mut self,
        cx: &LateContext<'tcx>,
        expr: &'tcx Expr<'tcx>,
        semconv_crates: &[String],
    ) {
        // A generated semconv crate's `build_*` constructors are the one place
        // allowed to open an instrument builder. Every other crate must call
        // them rather than restating name, description, and unit inline.
        if semconv_crates
            .iter()
            .any(|crate_name| crate_name == cx.tcx.crate_name(LOCAL_CRATE).as_str())
        {
            return;
        }

        let ExprKind::MethodCall(segment, receiver, _, _) = expr.kind else {
            return;
        };
        if !INSTRUMENT_BUILDERS.contains(&segment.ident.name.as_str()) {
            return;
        }
        if !receiver_is_type(cx, receiver, "opentelemetry", "Meter") {
            return;
        }
        if in_test_file(cx, expr.span) {
            return;
        }

        span_lint_and_then(
            cx,
            TELEMETRY_METRIC_CONSTRUCTION,
            segment.ident.span,
            "metric instrument constructed outside a semconv crate",
            |diag| {
                diag.help("construct the instrument with a generated semconv metric constructor instead of opening the builder inline");
            },
        );
    }
}
