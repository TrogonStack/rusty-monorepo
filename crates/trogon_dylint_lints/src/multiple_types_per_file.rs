use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use clippy_utils::diagnostics::span_lint_hir_and_then;
use clippy_utils::{is_from_proc_macro, tokenize_with_text};
use rustc_attr_parsing::eval_config_entry;
use rustc_hir::attrs::CfgEntry;
use rustc_hir::def::DefKind;
use rustc_hir::{HirId, Item, ItemKind, find_attr};
use rustc_lexer::TokenKind;
use rustc_lint::{LateContext, LintContext};
use rustc_span::{BytePos, FileName, Ident, sym};

use crate::MULTIPLE_TYPES_PER_FILE;
use crate::test_context::is_test_context;
use crate::test_module_naming::is_generated_source;
use crate::test_only_cfg_attr::TestOnlyCfgAttr;

struct Declaration {
    owners: Vec<HirId>,
    ident: Ident,
}

pub(crate) struct MultipleTypesPerFile {
    files: BTreeMap<PathBuf, BTreeMap<BytePos, Declaration>>,
    out_dir: Option<PathBuf>,
    test_only: BTreeSet<BytePos>,
}

impl Default for MultipleTypesPerFile {
    fn default() -> Self {
        Self {
            files: BTreeMap::new(),
            test_only: BTreeSet::new(),
            out_dir: std::env::var_os("OUT_DIR").and_then(|path| PathBuf::from(path).canonicalize().ok()),
        }
    }
}

impl MultipleTypesPerFile {
    pub(crate) fn new(gates: &TestOnlyCfgAttr) -> Self {
        Self {
            test_only: gates.positions(),
            ..Self::default()
        }
    }

    pub(crate) fn check_item<'tcx>(&mut self, cx: &LateContext<'tcx>, item: &'tcx Item<'tcx>) {
        let (ItemKind::Struct(ident, ..) | ItemKind::Enum(ident, ..)) = item.kind else {
            return;
        };
        if item.span.from_expansion()
            || ident.span.from_expansion()
            || item.vis_span.is_empty()
            || cx.tcx.def_kind(cx.tcx.hir_get_parent_item(item.hir_id()).def_id) != DefKind::Mod
            || is_test_context(cx, item.hir_id(), item.span)
            || gated_on_test(cx, item.hir_id(), &self.test_only)
            || is_generated_source(cx, item.span)
            || is_from_proc_macro(cx, item)
            || !has_counted_visibility(cx, item)
        {
            return;
        }

        let location = cx.tcx.sess.source_map().lookup_byte_offset(ident.span.lo());
        let FileName::Real(file) = &location.sf.name else {
            return;
        };
        let Some(path) = file.local_path() else {
            return;
        };

        // A file loaded through several #[path] modules has multiple HIR owners.
        // Its file-relative byte offsets identify the same declarations in each.
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if self.out_dir.as_ref().is_some_and(|dir| path.starts_with(dir)) {
            return;
        }
        self.files
            .entry(path)
            .or_default()
            .entry(location.pos)
            .or_insert_with(|| Declaration {
                owners: Vec::new(),
                ident,
            })
            .owners
            .push(item.hir_id());
    }

    pub(crate) fn check_crate_post(&mut self, cx: &LateContext<'_>) {
        for declarations in self.files.values() {
            let mut types = declarations.values();
            let Some(first) = types.next() else {
                continue;
            };
            for extra in types {
                // Each module load has its own lint attributes. Honor all expectations
                // and emit once at the strictest level across the owners.
                let Some(owner) = extra.owners.iter().copied().max_by_key(|&id| {
                    let level = cx.tcx.lint_level_at_node(MULTIPLE_TYPES_PER_FILE, id);
                    if let Some(expectation) = level.lint_id {
                        cx.fulfill_expectation(expectation);
                    }
                    level.level
                }) else {
                    continue;
                };
                span_lint_hir_and_then(
                    cx,
                    MULTIPLE_TYPES_PER_FILE,
                    owner,
                    extra.ident.span,
                    format!(
                        "multiple public or crate-visible types in one file: `{}` and `{}`",
                        first.ident, extra.ident
                    ),
                    |diag| {
                        diag.span_note(first.ident.span, "first type declared here");
                        diag.help(format!("move `{}` into its own file", extra.ident));
                    },
                );
            }
        }
    }
}

fn gated_on_test(cx: &LateContext<'_>, id: HirId, test_only: &BTreeSet<BytePos>) -> bool {
    cx.sess().opts.test
        && std::iter::once(id).chain(cx.tcx.hir_parent_id_iter(id)).any(|node| {
            cx.tcx
                .hir_node(node)
                .ident()
                .is_some_and(|ident| test_only.contains(&ident.span.lo()))
                || find_attr!(cx.tcx, node, CfgTrace(cfgs) => cfgs)
                    .is_some_and(|cfgs| cfgs.iter().any(|(cfg, _)| !enabled_without_test(cx, cfg)))
        })
}

// Keep feature and target predicates intact when checking whether a compound
// gate such as `any(test, feature = "api")` also enables the production type.
fn enabled_without_test(cx: &LateContext<'_>, cfg: &CfgEntry) -> bool {
    match cfg {
        CfgEntry::NameValue {
            name: sym::test,
            value: None,
            ..
        } => false,
        CfgEntry::All(parts, _) => parts.iter().all(|part| enabled_without_test(cx, part)),
        CfgEntry::Any(parts, _) => parts.iter().any(|part| enabled_without_test(cx, part)),
        CfgEntry::Not(part, _) => !enabled_without_test(cx, part),
        _ => eval_config_entry(cx.sess(), cfg).as_bool(),
    }
}

fn has_counted_visibility(cx: &LateContext<'_>, item: &Item<'_>) -> bool {
    if cx.tcx.visibility(item.owner_id.def_id).is_public() {
        return true;
    }
    // Resolved visibility can collapse pub(super) and pub(self) to the crate root.
    // Only the explicit pub(crate) spelling counts among restricted declarations.
    cx.tcx
        .sess
        .source_map()
        .span_to_snippet(item.vis_span)
        .is_ok_and(|visibility| {
            tokenize_with_text(&visibility)
                .filter(|(kind, ..)| {
                    !matches!(
                        kind,
                        TokenKind::Whitespace | TokenKind::LineComment { .. } | TokenKind::BlockComment { .. }
                    )
                })
                .map(|(_, text, _)| text)
                .eq(["pub", "(", "crate", ")"])
        })
}
