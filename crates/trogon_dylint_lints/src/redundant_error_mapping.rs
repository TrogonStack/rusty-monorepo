use std::collections::BTreeSet;
use std::sync::Arc;

use clippy_utils::diagnostics::span_lint_and_then;
use clippy_utils::res::MaybeDef;
use clippy_utils::sym;
use clippy_utils::ty::implements_trait;
use rustc_data_structures::sync::Lock;
use rustc_hir::def::{CtorKind, CtorOf, DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::{
    Arm, BindingMode, Expr, ExprKind, GenericArg, HirId, MatchSource, PatKind, QPath, StructTailExpr, TyKind,
};
use rustc_lint::{EarlyContext, EarlyLintPass, LateContext};
use rustc_middle::ty::{self, Ty};
use rustc_span::BytePos;

use crate::REDUNDANT_ERROR_MAPPING;

// The derive helper attribute is gone by the time we can resolve the mapper.
// Remember explicit sources so adding #[from] never creates a new error chain.
#[derive(Clone, Default)]
pub(crate) struct ErrorSources(Arc<Lock<BTreeSet<BytePos>>>);

rustc_session::impl_lint_pass!(ErrorSources => []);

impl EarlyLintPass for ErrorSources {
    fn check_item(&mut self, _: &EarlyContext<'_>, item: &rustc_ast::Item) {
        if let rustc_ast::ItemKind::Struct(_, _, data) = &item.kind {
            self.record(data);
        }
    }

    fn check_variant(&mut self, _: &EarlyContext<'_>, variant: &rustc_ast::Variant) {
        self.record(&variant.data);
    }
}

impl ErrorSources {
    fn record(&self, data: &rustc_ast::VariantData) {
        if let [field] = data.fields()
            && !field.span.from_expansion()
            && field
                .attrs
                .iter()
                .any(|attr| attr.name().is_some_and(|name| name.as_str() == "source"))
        {
            self.0.lock().insert(field.span.lo());
        }
    }
}

pub(crate) fn check_expr<'tcx>(cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>, sources: &ErrorSources) {
    let ExprKind::Match(scrutinee, arms, MatchSource::TryDesugar(_)) = expr.kind else {
        return;
    };
    let ExprKind::Call(_, [operand]) = scrutinee.kind else {
        return;
    };
    let ExprKind::MethodCall(segment, receiver, [mapper], _) = operand.kind else {
        return;
    };
    if segment.ident.name.as_str() != "map_err" || operand.span.from_expansion() || mapper.span.from_expansion() {
        return;
    }

    let Some(source) = result_error(cx, cx.typeck_results().expr_ty_adjusted(receiver)) else {
        return;
    };
    let Some(target) = propagated_into(cx, arms) else {
        return;
    };
    // Generic arguments count: `?` may convert `E<A>` into `E<B>` through a
    // hand written `From` that picks another variant.
    if result_error(cx, cx.typeck_results().expr_ty(operand)) != Some(target) {
        return;
    }
    let span = operand.span.with_lo(receiver.span.hi());

    if repeats_conversion(cx, mapper, source, target) {
        span_lint_and_then(
            cx,
            REDUNDANT_ERROR_MAPPING,
            span,
            "`map_err` repeats the `From` conversion that `?` already makes",
            |diag| {
                diag.help("drop the `map_err` and keep the `?`");
            },
        );
        return;
    }

    let Some(variant_id) = wrapped_variant(cx, mapper) else {
        return;
    };
    let ty::Adt(adt, args) = target.kind() else {
        return;
    };
    let item_id = adt.did();
    // A derived `From` on a generic type can overlap another one, or core's
    // `From<T> for T`, for some argument, and thiserror rejects a borrowed
    // source. `#[from]` exists only with thiserror.
    if !item_id.is_local() || is_generic(cx, item_id) || !derives_thiserror(cx, target) {
        return;
    }

    let Some(variant) = adt.variants().iter().find(|variant| variant.def_id == variant_id) else {
        return;
    };
    if cx.tcx.def_span(variant_id).from_expansion() {
        return;
    }
    let mut fields = variant.fields.iter();
    let (Some(field), None) = (fields.next(), fields.next()) else {
        return;
    };
    let field_ty = normalize(cx, field.ty(cx.tcx, args));
    if field_ty != normalize(cx, source) || !can_be_source(cx, field_ty) {
        return;
    }

    let ambiguous = adt
        .variants()
        .iter()
        .filter(|other| other.def_id != variant_id)
        .flat_map(|other| &other.fields)
        // thiserror's `#[from]` on an `Option<T>` field also derives `From<T>`.
        .map(|candidate| normalize(cx, candidate.ty(cx.tcx, args)))
        .any(|candidate| candidate == field_ty || option_payload(cx, candidate) == Some(field_ty));
    if ambiguous {
        return;
    }

    // A hand written `From` impl may convert differently, and `#[from]` would
    // conflict with it.
    let converts = cx
        .tcx
        .get_diagnostic_item(sym::From)
        .is_some_and(|from| implements_trait(cx, target, from, &[field_ty.into()]));
    let derived = converts && has_derived_from(cx, target, field_ty);
    if converts && !derived {
        return;
    }

    if !derived && field.name.as_str() != "source" && !sources.0.lock().contains(&cx.tcx.def_span(field.did).lo()) {
        return;
    }

    let name = if adt.is_enum() {
        format!("{}::{}", cx.tcx.item_name(item_id), variant.name)
    } else {
        variant.name.to_string()
    };
    span_lint_and_then(
        cx,
        REDUNDANT_ERROR_MAPPING,
        span,
        format!("`map_err` only wraps the error into `{name}`, which `?` can do on its own"),
        |diag| {
            if derived {
                diag.help(format!("`{name}` already has `#[from]`, so drop the `map_err`"));
            } else {
                diag.help(format!("add `#[from]` to the field of `{name}` and drop the `map_err`"));
            }
        },
    );
}

fn result_error<'tcx>(cx: &LateContext<'tcx>, ty: Ty<'tcx>) -> Option<Ty<'tcx>> {
    if !ty.is_diag_item(cx, sym::Result) {
        return None;
    }
    let ty::Adt(_, args) = ty.kind() else {
        return None;
    };

    Some(args.type_at(1))
}

/// The error type `?` converts into. It is read from the `from_residual` call
/// of the desugaring, so closures and async blocks resolve to their own return
/// type rather than the enclosing function's.
fn propagated_into<'tcx>(cx: &LateContext<'tcx>, arms: &'tcx [Arm<'tcx>]) -> Option<Ty<'tcx>> {
    let converted = arms.iter().find_map(|arm| match peel_drop_temps(arm.body).kind {
        ExprKind::Ret(Some(value)) | ExprKind::Break(_, Some(value)) => Some(value),
        _ => None,
    })?;

    result_error(cx, cx.typeck_results().expr_ty(converted))
}

fn peel_drop_temps<'tcx>(mut expr: &'tcx Expr<'tcx>) -> &'tcx Expr<'tcx> {
    while let ExprKind::DropTemps(inner) = expr.kind {
        expr = inner;
    }
    expr
}

/// Whether `mapper` is the `From::from` call `?` makes from `source` into
/// `target`, spelled as `from` or `into`.
fn repeats_conversion<'tcx>(
    cx: &LateContext<'tcx>,
    mapper: &'tcx Expr<'tcx>,
    source: Ty<'tcx>,
    target: Ty<'tcx>,
) -> bool {
    match mapper.kind {
        ExprKind::Path(qpath) => converts_between(cx, &qpath, mapper.hir_id, source, target),
        ExprKind::Closure(_) => {
            let Some((parameter, body)) = closure_body(cx, mapper) else {
                return false;
            };

            match body.kind {
                ExprKind::Call(callee, [argument]) if is_parameter(cx, argument, parameter) => {
                    let ExprKind::Path(qpath) = callee.kind else {
                        return false;
                    };
                    converts_between(cx, &qpath, callee.hir_id, source, target)
                }
                ExprKind::MethodCall(_, argument, [], _) if is_parameter(cx, argument, parameter) => cx
                    .typeck_results()
                    .type_dependent_def_id(body.hir_id)
                    .is_some_and(|method| is_conversion(cx, method, body.hir_id, source, target)),
                _ => false,
            }
        }
        _ => false,
    }
}

fn converts_between<'tcx>(
    cx: &LateContext<'tcx>,
    qpath: &QPath<'_>,
    hir_id: HirId,
    source: Ty<'tcx>,
    target: Ty<'tcx>,
) -> bool {
    matches!(
        cx.qpath_res(qpath, hir_id),
        Res::Def(DefKind::AssocFn, method)
            if !spells_out_types(cx, qpath, method) && is_conversion(cx, method, hir_id, source, target)
    )
}

/// Whether the path names a type the bare `?` would lose, which may be the only
/// thing fixing a generic source type: a generic argument of the trait or
/// method, or the `Self` of `into`, which is the source.
fn spells_out_types(cx: &LateContext<'_>, qpath: &QPath<'_>, method: DefId) -> bool {
    let segments = match qpath {
        QPath::Resolved(_, path) => &path.segments[path.segments.len().saturating_sub(2)..],
        QPath::TypeRelative(_, segment) => std::slice::from_ref(*segment),
    };
    let names_argument = segments
        .iter()
        .flat_map(|segment| segment.args().args)
        .any(|arg| !matches!(arg, GenericArg::Infer(_)));
    let names_source = !matches!(qpath, QPath::Resolved(None, _))
        && cx
            .tcx
            .trait_of_assoc(method)
            .is_some_and(|trait_id| cx.tcx.is_diagnostic_item(sym::Into, trait_id));

    names_argument || names_source
}

/// The trait arguments are compared, not the argument expression's type, so a
/// call that reaches another `From` impl through a coercion does not count.
fn is_conversion<'tcx>(
    cx: &LateContext<'tcx>,
    method: DefId,
    hir_id: HirId,
    source: Ty<'tcx>,
    target: Ty<'tcx>,
) -> bool {
    let Some(trait_id) = cx.tcx.trait_of_assoc(method) else {
        return false;
    };
    let (self_ty, parameter) = if cx.tcx.is_diagnostic_item(sym::From, trait_id) {
        (target, source)
    } else if cx.tcx.is_diagnostic_item(sym::Into, trait_id) {
        // `?` goes through `From`, which a hand written `Into` does not give.
        let from = cx.tcx.get_diagnostic_item(sym::From);
        if !from.is_some_and(|from| implements_trait(cx, target, from, &[source.into()])) {
            return false;
        }
        (source, target)
    } else {
        return false;
    };
    let args = cx.typeck_results().node_args(hir_id);

    args.type_at(0) == self_ty && args.type_at(1) == parameter
}

/// The parameter and body of a closure that takes its one argument by value,
/// without naming its type.
fn closure_body<'tcx>(cx: &LateContext<'tcx>, mapper: &'tcx Expr<'tcx>) -> Option<(HirId, &'tcx Expr<'tcx>)> {
    let ExprKind::Closure(closure) = mapper.kind else {
        return None;
    };
    // An annotated parameter may be what fixes a generic source type.
    if !matches!(closure.fn_decl.inputs, [ty] if matches!(ty.kind, TyKind::Infer(()))) {
        return None;
    }
    let body = cx.tcx.hir_body(closure.body);
    let [param] = body.params else {
        return None;
    };
    let PatKind::Binding(BindingMode::NONE, parameter, _, None) = param.pat.kind else {
        return None;
    };

    let mut value = body.value;
    while let ExprKind::Block(block, _) = value.kind
        && block.stmts.is_empty()
    {
        value = block.expr?;
    }

    (!value.span.from_expansion()).then_some((parameter, value))
}

/// The struct or variant `mapper` builds out of its argument and nothing else.
fn wrapped_variant<'tcx>(cx: &LateContext<'tcx>, mapper: &'tcx Expr<'tcx>) -> Option<DefId> {
    if let ExprKind::Path(qpath) = mapper.kind {
        return tuple_variant(cx, &qpath, mapper.hir_id);
    }
    let (parameter, body) = closure_body(cx, mapper)?;

    match body.kind {
        ExprKind::Call(callee, [argument]) if is_parameter(cx, argument, parameter) => {
            let ExprKind::Path(qpath) = callee.kind else {
                return None;
            };
            tuple_variant(cx, &qpath, callee.hir_id)
        }
        ExprKind::Struct(qpath, [field], StructTailExpr::None) if is_parameter(cx, field.expr, parameter) => {
            match cx.qpath_res(qpath, body.hir_id) {
                Res::Def(DefKind::Variant | DefKind::Struct, variant) => Some(variant),
                _ => None,
            }
        }
        _ => None,
    }
}

fn tuple_variant(cx: &LateContext<'_>, qpath: &QPath<'_>, hir_id: HirId) -> Option<DefId> {
    match cx.qpath_res(qpath, hir_id) {
        Res::Def(DefKind::Ctor(CtorOf::Variant | CtorOf::Struct, CtorKind::Fn), ctor) => Some(cx.tcx.parent(ctor)),
        _ => None,
    }
}

fn is_parameter(cx: &LateContext<'_>, expr: &Expr<'_>, parameter: HirId) -> bool {
    let ExprKind::Path(qpath) = expr.kind else {
        return false;
    };

    matches!(cx.qpath_res(&qpath, expr.hir_id), Res::Local(local) if local == parameter)
}

fn normalize<'tcx>(cx: &LateContext<'tcx>, ty: Ty<'tcx>) -> Ty<'tcx> {
    cx.tcx.try_normalize_erasing_regions(cx.typing_env(), ty).unwrap_or(ty)
}

/// Mirrors what thiserror accepts as a source: an `Error`, or a boxed
/// `dyn Error`, which does not implement the trait itself.
fn can_be_source<'tcx>(cx: &LateContext<'tcx>, ty: Ty<'tcx>) -> bool {
    if is_error(cx, ty) {
        return true;
    }
    let Some(boxed) = ty.boxed_ty() else {
        return false;
    };
    let ty::Dynamic(predicates, _) = boxed.kind() else {
        return false;
    };

    predicates
        .principal_def_id()
        .is_some_and(|principal| cx.tcx.is_diagnostic_item(sym::Error, principal))
}

fn is_error<'tcx>(cx: &LateContext<'tcx>, ty: Ty<'tcx>) -> bool {
    cx.tcx
        .get_diagnostic_item(sym::Error)
        .is_some_and(|error| implements_trait(cx, ty, error, &[]))
}

fn is_generic(cx: &LateContext<'_>, item: DefId) -> bool {
    !cx.tcx.generics_of(item).own_params.is_empty()
}

fn option_payload<'tcx>(cx: &LateContext<'tcx>, ty: Ty<'tcx>) -> Option<Ty<'tcx>> {
    if !ty.is_diag_item(cx, sym::Option) {
        return None;
    }
    let ty::Adt(_, args) = ty.kind() else {
        return None;
    };

    Some(args.type_at(0))
}

/// Whether the `Error` impl of `target` came out of thiserror's derive.
fn derives_thiserror<'tcx>(cx: &LateContext<'tcx>, target: Ty<'tcx>) -> bool {
    let Some(error) = cx.tcx.get_diagnostic_item(sym::Error) else {
        return false;
    };

    cx.tcx
        .non_blanket_impls_for_ty(error, target)
        .any(|id| is_thiserror_derive(cx, id))
}

fn is_thiserror_derive(cx: &LateContext<'_>, id: DefId) -> bool {
    cx.tcx
        .expn_that_defined(id)
        .expn_data()
        .macro_def_id
        .is_some_and(|derive| cx.tcx.crate_name(derive.krate).as_str() == "thiserror_impl")
}

/// A different derive can implement `From` with its own conversion.
fn has_derived_from<'tcx>(cx: &LateContext<'tcx>, target: Ty<'tcx>, source: Ty<'tcx>) -> bool {
    let Some(from) = cx.tcx.get_diagnostic_item(sym::From) else {
        return false;
    };

    cx.tcx.non_blanket_impls_for_ty(from, target).any(|impl_id| {
        let trait_ref = cx.tcx.impl_trait_ref(impl_id).instantiate_identity();
        is_thiserror_derive(cx, impl_id) && normalize(cx, trait_ref.args.type_at(1)) == source
    })
}
