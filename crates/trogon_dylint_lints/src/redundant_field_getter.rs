use clippy_utils::diagnostics::span_lint_and_then;
use clippy_utils::is_from_proc_macro;
use clippy_utils::ty::is_copy;
use rustc_hir::def::{CtorOf, DefKind, Res};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::{
    BindingMode, BlockCheckMode, BorrowKind, ByRef, Expr, ExprKind, HirId, ImplItem, ImplItemKind, ImplicitSelfKind,
    Item, ItemKind, Mutability, Node, PatKind, StructTailExpr, find_attr,
};
use rustc_lint::LateContext;
use rustc_middle::ty::{self, Ty, TypeckResults};
use rustc_span::Ident;

use crate::REDUNDANT_FIELD_GETTER;
use crate::test_context::is_test_context;

/// Why holding the getter gives a caller nothing it could not already do.
enum Unguarded {
    VisibleFields,
    Constructor(Ident),
}

pub(crate) fn check_impl_item<'tcx>(cx: &LateContext<'tcx>, impl_item: &'tcx ImplItem<'tcx>) {
    let ImplItemKind::Fn(ref sig, body_id) = impl_item.kind else {
        return;
    };
    if sig.decl.inputs.len() != 1
        || !matches!(sig.decl.implicit_self, ImplicitSelfKind::RefImm)
        || sig.header.is_async()
        || sig.header.is_unsafe()
        || impl_item.span.from_expansion()
    {
        return;
    }

    let def_id = impl_item.owner_id.def_id;
    let impl_def_id = cx.tcx.parent(def_id.to_def_id());
    if !matches!(cx.tcx.def_kind(impl_def_id), DefKind::Impl { of_trait: false }) {
        return;
    }

    let ty::Adt(adt, args) = *cx.tcx.type_of(impl_def_id).instantiate_identity().kind() else {
        return;
    };
    let Some(struct_def_id) = adt.did().as_local() else {
        return;
    };
    if !adt.is_struct() || cx.effective_visibilities.is_reachable(struct_def_id) {
        return;
    }

    let body = cx.tcx.hir_body(body_id);
    if body.value.span.from_expansion() || cx.tcx.def_span(struct_def_id).from_expansion() {
        return;
    }
    let [self_param] = body.params else {
        return;
    };
    let PatKind::Binding(_, self_hir_id, ..) = self_param.pat.kind else {
        return;
    };
    let Some(tail) = sole_tail(body.value) else {
        return;
    };

    let (accessed, by_reference) = match tail.kind {
        ExprKind::AddrOf(BorrowKind::Ref, Mutability::Not, inner) => (inner, true),
        _ => (tail, false),
    };
    let ExprKind::Field(base, field_ident) = accessed.kind else {
        return;
    };
    if !is_local(cx, base, self_hir_id) {
        return;
    }

    // A field reached through `Deref` belongs to another struct, whose
    // visibility this impl does not control.
    let typeck = cx.tcx.typeck(def_id);
    if typeck.expr_ty_adjusted(base).ty_adt_def() != Some(adt) {
        return;
    }
    let field = &adt.non_enum_variant().fields[typeck.field_index(accessed.hir_id)];
    let field_ty = erased(cx, field.ty(cx.tcx, args));

    let output = cx
        .tcx
        .instantiate_bound_regions_with_erased(cx.tcx.fn_sig(def_id).instantiate_identity())
        .output();
    let output = erased(cx, output);
    let returns_field = if by_reference {
        matches!(*output.kind(), ty::Ref(_, inner, Mutability::Not) if inner == field_ty)
    } else {
        output == field_ty && is_copy(cx, field.ty(cx.tcx, args))
    };
    if !returns_field {
        return;
    }

    if is_test_context(cx, impl_item.hir_id(), impl_item.span) || is_from_proc_macro(cx, impl_item) {
        return;
    }

    let visibility = cx.tcx.visibility(def_id);
    let all_fields_visible = adt
        .non_enum_variant()
        .fields
        .iter()
        .all(|field| cx.tcx.visibility(field.did).is_at_least(visibility, cx.tcx));
    let reason = if all_fields_visible {
        Unguarded::VisibleFields
    } else if let Some(constructor) = verbatim_constructor(cx, adt, visibility) {
        Unguarded::Constructor(constructor)
    } else {
        return;
    };

    report(
        cx,
        impl_item,
        struct_def_id,
        field_ident,
        cx.tcx.visibility(field.did).is_at_least(visibility, cx.tcx),
        visibility,
        &reason,
    );
}

fn report(
    cx: &LateContext<'_>,
    impl_item: &ImplItem<'_>,
    struct_def_id: LocalDefId,
    field: Ident,
    field_already_visible: bool,
    visibility: ty::Visibility<DefId>,
    reason: &Unguarded,
) {
    let getter = impl_item.ident.name;
    let name = cx.tcx.item_name(struct_def_id.to_def_id());
    let spelling = spelling(cx, struct_def_id, visibility);

    span_lint_and_then(
        cx,
        REDUNDANT_FIELD_GETTER,
        impl_item.ident.span,
        format!("getter `{getter}` only returns the field `{field}`, and protects nothing by doing so"),
        |diag| {
            match reason {
                Unguarded::VisibleFields => {
                    diag.span_note(
                        cx.tcx.def_span(struct_def_id),
                        format!(
                            "every field of `{name}` is already visible wherever `{getter}` is, so a caller can \
                             write any value as a struct literal"
                        ),
                    );
                }
                Unguarded::Constructor(constructor) => {
                    diag.span_note(
                        constructor.span,
                        format!(
                            "`{constructor}` stores each argument in a field unchanged, so a caller of `{getter}` \
                             can already construct `{name}` with any value"
                        ),
                    );
                }
            }
            if field_already_visible {
                diag.help(format!("read `{field}` directly and remove `{getter}`"));
            } else {
                diag.help(format!("make the field `{field}` `{spelling}` and remove `{getter}`"));
            }
            diag.note(
                "if the getter is there to keep later code from depending on or changing the field, opt out at the \
                 site with `#[cfg_attr(dylint_lib = \"trogon_dylint_lints\", allow(redundant_field_getter, \
                 reason = \"...\"))]`",
            );
        },
    );
}

/// `visibility` as it would be written on a field of `struct_def_id`. A field
/// private to the struct's own module is already visible there, so that case
/// never reaches the suggestion that uses this.
fn spelling(cx: &LateContext<'_>, struct_def_id: LocalDefId, visibility: ty::Visibility<DefId>) -> String {
    match visibility {
        ty::Visibility::Public => "pub".to_owned(),
        ty::Visibility::Restricted(module) if module.is_crate_root() => "pub(crate)".to_owned(),
        ty::Visibility::Restricted(module) => {
            let own = cx.tcx.parent_module_from_def_id(struct_def_id).to_def_id();
            if cx.tcx.opt_parent(own) == Some(module) {
                "pub(super)".to_owned()
            } else {
                format!("pub(in crate::{})", module_path(cx, module))
            }
        }
    }
}

fn module_path(cx: &LateContext<'_>, module: DefId) -> String {
    let mut segments = Vec::new();
    let mut current = Some(module);
    while let Some(def_id) = current {
        if let Some(local) = def_id.as_local()
            && let Node::Item(Item {
                kind: ItemKind::Mod(ident, ..),
                ..
            }) = cx.tcx.hir_node_by_def_id(local)
        {
            let spelling = cx
                .tcx
                .sess
                .source_map()
                .span_to_snippet(ident.span)
                .unwrap_or_else(|_| ident.name.to_string());
            segments.push(spelling);
        }
        current = cx.tcx.opt_parent(def_id);
    }
    segments.reverse();
    segments.join("::")
}

/// An associated function, visible at least as widely as `visibility`, through
/// which a caller can put any value in every field.
fn verbatim_constructor<'tcx>(
    cx: &LateContext<'tcx>,
    adt: ty::AdtDef<'tcx>,
    visibility: ty::Visibility<DefId>,
) -> Option<Ident> {
    cx.tcx
        .inherent_impls(adt.did())
        .iter()
        .filter(|&&impl_def_id| covers_every_instantiation(cx, adt, impl_def_id))
        .flat_map(|&impl_def_id| cx.tcx.associated_items(impl_def_id).in_definition_order())
        .filter(|item| matches!(item.kind, ty::AssocKind::Fn { .. }) && !item.is_method())
        .filter_map(|item| item.def_id.as_local())
        .filter(|&def_id| cx.tcx.visibility(def_id).is_at_least(visibility, cx.tcx))
        .find(|&def_id| stores_arguments_verbatim(cx, adt, def_id))
        .and_then(|def_id| cx.tcx.opt_item_ident(def_id.to_def_id()))
}

/// Whether the impl applies to every `Adt<..>` the struct itself allows. A
/// constructor in `impl Wrapper<u8>` or behind an extra bound says nothing
/// about the other instantiations, which a visible field would expose too.
fn covers_every_instantiation<'tcx>(cx: &LateContext<'tcx>, adt: ty::AdtDef<'tcx>, impl_def_id: DefId) -> bool {
    let ty::Adt(_, args) = *cx.tcx.type_of(impl_def_id).instantiate_identity().kind() else {
        return false;
    };

    let distinct_parameters = args.iter().enumerate().all(|(index, arg)| {
        let is_parameter = match arg.kind() {
            ty::GenericArgKind::Type(ty) => matches!(ty.kind(), ty::Param(_)),
            ty::GenericArgKind::Lifetime(region) => matches!(region.kind(), ty::ReEarlyParam(_)),
            ty::GenericArgKind::Const(constant) => matches!(constant.kind(), ty::ConstKind::Param(_)),
        };
        is_parameter && !args.iter().take(index).any(|earlier| earlier == arg)
    });
    if !distinct_parameters {
        return false;
    }

    let required = cx.tcx.predicates_of(adt.did()).instantiate(cx.tcx, args).predicates;
    cx.tcx
        .predicates_of(impl_def_id)
        .instantiate_identity(cx.tcx)
        .predicates
        .iter()
        .all(|predicate| required.contains(predicate))
}

fn stores_arguments_verbatim<'tcx>(cx: &LateContext<'tcx>, adt: ty::AdtDef<'tcx>, def_id: LocalDefId) -> bool {
    let impl_def_id = cx.tcx.parent(def_id.to_def_id());
    // A constructor that exists only in some builds does not open construction
    // in the others.
    if find_attr!(cx.tcx, def_id, CfgTrace(..))
        || find_attr!(cx.tcx, impl_def_id.expect_local(), CfgTrace(..))
        || !cx.tcx.predicates_of(def_id).predicates.is_empty()
        || cx.tcx.fn_sig(def_id).instantiate_identity().safety().is_unsafe()
    {
        return false;
    }

    let signature = cx
        .tcx
        .instantiate_bound_regions_with_erased(cx.tcx.fn_sig(def_id).instantiate_identity());
    let ty::Adt(output, args) = *signature.output().kind() else {
        return false;
    };
    if output != adt || erased(cx, signature.output()) != erased(cx, cx.tcx.type_of(impl_def_id).instantiate_identity())
    {
        return false;
    }

    let body = cx.tcx.hir_body_owned_by(def_id);
    if is_test_context(cx, cx.tcx.local_def_id_to_hir_id(def_id), cx.tcx.def_span(def_id)) {
        return false;
    }
    let Some(tail) = sole_tail(body.value) else {
        return false;
    };
    let typeck = cx.tcx.typeck(def_id);
    let Some(fields) = field_values(typeck, adt, impl_def_id, tail) else {
        return false;
    };

    let variant = adt.non_enum_variant();
    if fields.len() != variant.fields.len() || body.params.len() != variant.fields.len() {
        return false;
    }

    // Field and parameter counts match, so every field drawing from its own
    // parameter also means every parameter is used.
    let mut used = vec![false; body.params.len()];
    fields.into_iter().all(|(index, value)| {
        let position = body.params.iter().position(|param| {
            matches!(
                param.pat.kind,
                PatKind::Binding(BindingMode(ByRef::No, _), hir_id, _, None) if is_local(cx, value, hir_id)
            )
        });
        let Some(position) = position else {
            return false;
        };

        // A narrower parameter type, such as `[u8; 32]` coerced into a slice
        // field or `&'static str` stored in a `&'a str` field, limits the
        // values a caller can store, so lifetimes are compared as written.
        !std::mem::replace(&mut used[position], true)
            && variant
                .fields
                .iter()
                .nth(index)
                .is_some_and(|field| signature.inputs()[position] == field.ty(cx.tcx, args))
    })
}

/// The field index and value pairs of a struct expression without `..base`,
/// written either with braces or as a tuple struct call.
fn field_values<'tcx>(
    typeck: &TypeckResults<'tcx>,
    adt: ty::AdtDef<'tcx>,
    impl_def_id: DefId,
    expr: &'tcx Expr<'tcx>,
) -> Option<Vec<(usize, &'tcx Expr<'tcx>)>> {
    match expr.kind {
        ExprKind::Struct(_, fields, StructTailExpr::None) => Some(
            fields
                .iter()
                .map(|field| (typeck.field_index(field.hir_id).as_usize(), field.expr))
                .collect(),
        ),
        ExprKind::Call(callee, args) => {
            let ExprKind::Path(qpath) = callee.kind else {
                return None;
            };
            let constructs = match typeck.qpath_res(&qpath, callee.hir_id) {
                Res::Def(DefKind::Ctor(CtorOf::Struct, _), _) => typeck.expr_ty(expr).ty_adt_def() == Some(adt),
                Res::SelfCtor(self_impl_def_id) => self_impl_def_id == impl_def_id,
                _ => false,
            };

            constructs.then(|| args.iter().enumerate().collect())
        }
        _ => None,
    }
}

/// The expression a block body with no statements evaluates to.
fn sole_tail<'tcx>(body: &'tcx Expr<'tcx>) -> Option<&'tcx Expr<'tcx>> {
    let ExprKind::Block(block, _) = body.kind else {
        return None;
    };
    if !block.stmts.is_empty() || !matches!(block.rules, BlockCheckMode::DefaultBlock) {
        return None;
    }

    block.expr
}

fn is_local(cx: &LateContext<'_>, expr: &Expr<'_>, expected: HirId) -> bool {
    let ExprKind::Path(qpath) = expr.kind else {
        return false;
    };

    matches!(cx.qpath_res(&qpath, expr.hir_id), Res::Local(hir_id) if hir_id == expected)
}

fn erased<'tcx>(cx: &LateContext<'tcx>, ty: Ty<'tcx>) -> Ty<'tcx> {
    cx.tcx.erase_and_anonymize_regions(ty)
}
