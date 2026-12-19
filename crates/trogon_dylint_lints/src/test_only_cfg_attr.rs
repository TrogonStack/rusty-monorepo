use std::collections::BTreeSet;
use std::sync::Arc;

use rustc_ast::{Item, MetaItemInner};
use rustc_data_structures::sync::Lock;
use rustc_lint::{EarlyContext, EarlyLintPass, LintContext};
use rustc_span::{BytePos, sym};

// HIR retains only a marker for inactive cfg_attr attributes. Record the
// affected identifiers while the original predicates are still available.
#[derive(Clone, Default)]
pub(crate) struct TestOnlyCfgAttr(Arc<Lock<BTreeSet<BytePos>>>);

rustc_session::impl_lint_pass!(TestOnlyCfgAttr => []);

impl EarlyLintPass for TestOnlyCfgAttr {
    fn check_item(&mut self, cx: &EarlyContext<'_>, item: &Item) {
        if let Some(ident) = item.kind.ident()
            && item.attrs.iter().any(|attr| {
                attr.has_name(sym::cfg_attr) && attr.meta_item_list().is_some_and(|args| excludes_production(cx, &args))
            })
        {
            self.0.lock().insert(ident.span.lo());
        }
    }
}

impl TestOnlyCfgAttr {
    pub(crate) fn positions(&self) -> BTreeSet<BytePos> {
        self.0.lock().clone()
    }
}

fn excludes_production(cx: &EarlyContext<'_>, args: &[MetaItemInner]) -> bool {
    let Some((predicate, attributes)) = args.split_first() else {
        return false;
    };
    matches_production(cx, predicate) == Some(true)
        && attributes.iter().any(|attr| {
            let Some(args) = attr.meta_item_list() else {
                return false;
            };
            match (attr.name(), args) {
                (Some(sym::cfg), [cfg]) => matches_production(cx, cfg) == Some(false),
                (Some(sym::cfg_attr), _) => excludes_production(cx, args),
                _ => false,
            }
        })
}

fn matches_production(cx: &EarlyContext<'_>, predicate: &MetaItemInner) -> Option<bool> {
    let name = predicate.name()?;
    match (name, predicate.meta_item_list()) {
        (sym::not, Some([part])) => Some(!matches_production(cx, part)?),
        (sym::all, Some(parts)) => parts
            .iter()
            .try_fold(true, |state, part| Some(state && matches_production(cx, part)?)),
        (sym::any, Some(parts)) => parts
            .iter()
            .try_fold(false, |state, part| Some(state || matches_production(cx, part)?)),
        (sym::test, None) => Some(false),
        (_, None) => Some(cx.sess().psess.config.contains(&(name, predicate.value_str()))),
        _ => None,
    }
}
