#![feature(rustc_private)]

extern crate rustc_ast;
extern crate rustc_attr_parsing;
extern crate rustc_data_structures;
extern crate rustc_hir;
extern crate rustc_lexer;
extern crate rustc_lint;
extern crate rustc_middle;
extern crate rustc_session;
extern crate rustc_span;

mod acyclic_modules;
mod assertions_on_fixed_literals;
mod blocking_call_in_async;
mod constant_outside_constants_module;
mod debug_remnants;
mod discarded_error_source;
mod discarded_task_handle;
mod doc_hidden_access;
mod error_string_comparison;
mod error_type_naming;
mod fallible_new;
mod function_local_macro_rules;
mod function_local_use;
mod inline_module_block;
mod iterator_chain_in_for_header;
mod literal_template_replace;
mod manual_error_impl;
mod multi_module_use;
mod multiple_types_per_file;
mod new_instead_of_from;
mod options_struct_without_default;
mod policy_config;
mod policy_lint_suppression_without_reason;
mod prefer_integration_tests;
mod process_global_mutation_in_tests;
mod redundant_error_mapping;
mod redundant_field_getter;
mod redundant_module_path;
mod secret_exposure_in_diagnostics;
mod serde_json_macro;
mod serde_json_macro_allow_without_reason;
mod std_env_access;
mod telemetry_attribute_literal;
mod telemetry_key_value_literal;
mod telemetry_literal;
mod telemetry_metric_construction;
mod telemetry_metric_name_literal;
mod telemetry_span_name_literal;
mod test_context;
mod test_module_naming;
mod test_only_cfg_attr;
mod tracing_metadata;
mod unbounded_channel;
mod unstructured_log_fields;
mod weakened_write_precondition;

use rustc_hir::def_id::LocalDefId;
use rustc_hir::intravisit::FnKind;
use rustc_hir::{AmbigArg, Body, Expr, FnDecl, HirId, ImplItem, Item, LetStmt, Stmt, Ty};
use rustc_lint::{LateContext, LateLintPass, LintStore};
use rustc_span::Span;

dylint_linting::dylint_library!();

#[unsafe(no_mangle)]
pub fn register_lints(sess: &rustc_session::Session, lint_store: &mut LintStore) {
    dylint_linting::init_config(sess);
    let policy = policy_config::PolicyConfig::load(sess);
    lint_store.register_lints(POLICY_LINTS);
    let test_gates = test_only_cfg_attr::TestOnlyCfgAttr::default();
    if sess.opts.test {
        let gates = test_gates.clone();
        lint_store.register_pre_expansion_pass(move || Box::new(gates.clone()));
    }
    lint_store.register_late_pass(move |_| {
        Box::new(TrogonLints {
            policy: policy.clone(),
            multiple_types_per_file: multiple_types_per_file::MultipleTypesPerFile::new(&test_gates),
            ..TrogonLints::default()
        })
    });
    lint_store.register_early_pass(|| Box::new(multi_module_use::MultiModuleUse));
    lint_store.register_early_pass(|| Box::new(redundant_module_path::RedundantModulePath));
    lint_store
        .register_early_pass(|| Box::new(serde_json_macro_allow_without_reason::SerdeJsonMacroAllowWithoutReason));
    lint_store.register_early_pass(|| {
        Box::new(policy_lint_suppression_without_reason::PolicyLintSuppressionWithoutReason::new(POLICY_LINTS))
    });
}

static POLICY_LINTS: &[&rustc_session::lint::Lint] = &[
    ACYCLIC_MODULES,
    ASSERTIONS_ON_FIXED_LITERALS,
    BLOCKING_CALL_IN_ASYNC,
    CONSTANT_OUTSIDE_CONSTANTS_MODULE,
    DEBUG_REMNANTS,
    DISCARDED_ERROR_SOURCE,
    DISCARDED_TASK_HANDLE,
    DOC_HIDDEN_ACCESS,
    ERROR_STRING_COMPARISON,
    ERROR_TYPE_NAMING,
    FALLIBLE_NEW,
    FUNCTION_LOCAL_MACRO_RULES,
    FUNCTION_LOCAL_USE,
    INLINE_MODULE_BLOCK,
    ITERATOR_CHAIN_IN_FOR_HEADER,
    LITERAL_TEMPLATE_REPLACE,
    MANUAL_ERROR_IMPL,
    MULTI_MODULE_USE,
    MULTIPLE_TYPES_PER_FILE,
    NEW_INSTEAD_OF_FROM,
    OPTIONS_STRUCT_WITHOUT_DEFAULT,
    POLICY_LINT_SUPPRESSION_WITHOUT_REASON,
    PREFER_INTEGRATION_TESTS,
    PROCESS_GLOBAL_MUTATION_IN_TESTS,
    REDUNDANT_ERROR_MAPPING,
    REDUNDANT_FIELD_GETTER,
    REDUNDANT_MODULE_PATH,
    SECRET_EXPOSURE_IN_DIAGNOSTICS,
    SERDE_JSON_MACRO,
    SERDE_JSON_MACRO_ALLOW_WITHOUT_REASON,
    STD_ENV_ACCESS,
    TELEMETRY_ATTRIBUTE_LITERAL,
    TELEMETRY_KEY_VALUE_LITERAL,
    TELEMETRY_METRIC_CONSTRUCTION,
    TELEMETRY_METRIC_NAME_LITERAL,
    TELEMETRY_SPAN_NAME_LITERAL,
    TEST_MODULE_NAMING,
    UNBOUNDED_CHANNEL,
    UNSTRUCTURED_LOG_FIELDS,
    WEAKENED_WRITE_PRECONDITION,
];

rustc_session::declare_lint! {
    /// Prefers Cargo integration tests for public API behavior. Each test is
    /// checked independently, including the test-only helpers it references.
    /// Non-exported production functions, types, methods, macros and fields justify
    /// keeping a test in the owner's private test module. Test-only inherent
    /// methods on production types also require an in-crate test. Public
    /// reexports and public trait contracts remain public API even when their
    /// definitions are reached through a private module or implementation item.
    /// Crate-only construction and exhaustive struct patterns for
    /// `#[non_exhaustive]` structs and variants also justify private tests.
    ///
    /// This is a resolved-reference check, not a proof of what a test intends
    /// to verify. It does not inspect inactive cfg branches or unreferenced
    /// helpers, and it does not follow the implementation of public production
    /// functions or infer the exhaustiveness requirements of whole match
    /// expressions. Preserve the existing API. If moving a test would require
    /// wider visibility, keep it with its owner and explain the dependency
    /// in a test-local `expect` when needed.
    /// Binary targets are exempt because they cannot expose a Rust
    /// library API to integration tests. Existing integration and benchmark
    /// targets and generated test declarations are exempt too.
    pub PREFER_INTEGRATION_TESTS,
    Warn,
    "prefer the crate's tests/ directory unless a test needs private implementation access",
}

rustc_session::declare_lint! {
    /// Detects a direct secrecy exposure passed into a resolved diagnostic
    /// macro, without treating authorized request formatting as a diagnostic.
    pub SECRET_EXPOSURE_IN_DIAGNOSTICS,
    Warn,
    "diagnostics must not receive exposed secret values",
}

rustc_session::declare_lint! {
    /// Detects explicitly discarded Tokio task handles, which detach the task
    /// instead of observing completion or retaining lifecycle ownership.
    pub DISCARDED_TASK_HANDLE,
    Warn,
    "retain task handles or state why detaching is deliberate",
}

rustc_session::declare_lint! {
    /// Requires an explicit, nonblank reason when suppressing a policy lint.
    pub POLICY_LINT_SUPPRESSION_WITHOUT_REASON,
    Deny,
    "policy lint exceptions must state their technical reason",
}

rustc_session::declare_lint! {
    /// Detects known blocking standard-library operations executed directly in
    /// an async body, where blocking occupies the executor's worker thread.
    pub BLOCKING_CALL_IN_ASYNC,
    Warn,
    "known blocking operations should run outside async executor workers",
}

rustc_session::declare_lint! {
    /// Detects mutations of process-global environment and working-directory
    /// state in tests, where concurrently executing cases share that state.
    pub PROCESS_GLOBAL_MUTATION_IN_TESTS,
    Warn,
    "tests should inject process state or mutate it in an isolated subprocess",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects always-true assertions in compile-time contexts whose condition
    /// merely checks a literal or a local constant initialized with a literal.
    ///
    /// ### Why is this bad?
    ///
    /// Restating an obvious property of a fixed value adds no independent
    /// invariant. Runtime validation, computed values, generated inputs, type
    /// properties, and relationships between distinct named constants remain
    /// meaningful and are outside this rule's scope.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// const VERSION_CURRENT: &str = "current";
    /// const _: () = assert!(!VERSION_CURRENT.is_empty());
    /// ```
    pub ASSERTIONS_ON_FIXED_LITERALS,
    Deny,
    "compile-time assertions must express more than an obvious property of a fixed literal",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a cycle in the dependencies between sibling modules, at any
    /// depth of the module tree.
    ///
    /// ### Why is this bad?
    ///
    /// A cycle means neither module can be read, moved, or tested without the
    /// other, and it removes the one property that makes a module tree
    /// navigable: that dependencies point in a single direction. Cycles are
    /// never introduced deliberately. They accrue one reasonable edge at a
    /// time, until `payments` and `server` are a single unit spelled as two,
    /// and everything that depends on either depends on both.
    ///
    /// The rule is checked between siblings, so a cycle is reported against
    /// the module that owns both ends of it. Parent-child references are not
    /// dependencies in this sense and are never considered: a parent declares
    /// its children and re-exports their API, and a child reaches back through
    /// `super::`, which is how the module tree is built rather than how it is
    /// layered. Because sibling graphs aggregate every reference made anywhere
    /// in a child's subtree, a cycle distributed across grandchildren
    /// (`payments::checkout` to `server::auth`, `server::routes` back to
    /// `payments::billing`) is reported at the level where it closes.
    ///
    /// Only intra-crate references count, since Cargo already forbids cycles
    /// between crates. Macro-generated references are the macro author's, not
    /// the call site's, and are exempt. Test and benchmark code (`#[test]`
    /// functions, `#[cfg(test)]` items, Cargo `tests/`/`benches/` targets,
    /// `tests.rs`/`*_tests.rs` sources, and the test-support module family
    /// `tests`/`benches`/`test_support`/`mocks`/`fixtures`/`testkit`/`*_harness`)
    /// reaches across the tree by design and says nothing about how production
    /// code is layered, so it is exempt too.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// // in payments/checkout.rs
    /// use crate::server::auth::verify;
    ///
    /// // in server/auth.rs
    /// use crate::payments::billing::Invoice;
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// // in session.rs, which neither `payments` nor `server` owns
    /// pub struct Session { ... }
    ///
    /// // in payments/checkout.rs
    /// use crate::session::Session;
    ///
    /// // in server/auth.rs
    /// use crate::session::Session;
    /// ```
    pub ACYCLIC_MODULES,
    Deny,
    "module dependencies must flow in one direction, not in a cycle",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a module-level (or crate-root) `const` declared in any file other
    /// than a `constants.rs`.
    ///
    /// ### Why is this bad?
    ///
    /// Constants live in a `constants` module, so a module's tunable values
    /// (ports, buffer sizes, header names, bounds) are discoverable in one place
    /// instead of scattered across the modules that happen to use them. A crate
    /// may have more than one: a crate-root `constants.rs` plus a nested
    /// `constants.rs` per submodule group is the intended shape (for example
    /// `src/constants.rs` alongside `src/source/<name>/constants.rs`). Spreading
    /// `const` items through the rest of the tree hides that configuration
    /// surface and invites the same value to be redefined in two files. Constants inside a function body are local implementation
    /// details and are left alone; associated consts (`impl`/`trait`) are not
    /// free items and are never considered. `static` items are a different
    /// construct and are out of scope. Test and benchmark sources (`tests.rs`,
    /// `*_tests.rs`, anything under a `tests/`/`benches/` directory, and inline
    /// `tests`/`benches` modules and the not-for-prod test-support module family
    /// `test_support`/`mocks`/`fixtures`/`testkit`/`*_harness`) carry fixtures and
    /// per-case values rather than crate configuration, so they are exempt. Generated files (those carrying
    /// an `@generated` marker near the top) are exempt too, since their contents
    /// are dictated by codegen and cannot be hand-edited.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// // in transport.rs
    /// const MAX_INSPECTED_BODY: usize = 1024 * 1024;
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// // in constants.rs
    /// pub const MAX_INSPECTED_BODY: usize = 1024 * 1024;
    ///
    /// // in transport.rs
    /// use constants::MAX_INSPECTED_BODY;
    /// ```
    pub CONSTANT_OUTSIDE_CONSTANTS_MODULE,
    Deny,
    "declare module-level constants in a `constants` module, not elsewhere",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects `println!`, `print!`, `eprintln!`, and `dbg!` in code that ships.
    ///
    /// ### Why is this bad?
    ///
    /// These macros write to the process's own stdout and stderr, a channel
    /// nothing operates on. The line carries no level, so it cannot be
    /// filtered; no fields, so it cannot be queried; no span context, so it
    /// cannot be tied to the request that produced it; and it bypasses the
    /// subscriber entirely, so it never reaches the backend the service
    /// exports its logs to. A `dbg!` additionally prints the expression's
    /// source text and keeps evaluating it in production, at a cost nobody
    /// chose.
    ///
    /// The usual reason one of these is here at all is that it was typed to
    /// answer a question during development and never removed. `tracing` is
    /// how this repository records what a service is doing, and the same line
    /// promoted to an event gains a level, named fields, and the span it
    /// happened in.
    ///
    /// `eprint!` is not reported: a write to stderr with no newline is how a
    /// terminal program draws a prompt or a progress line, which is output
    /// rather than a leftover debugging statement.
    ///
    /// Test sources are exempt, where printing is how a failing case explains
    /// itself to whoever reads the output. A write that is genuinely the
    /// program's own output (a CLI printing its result, a process reporting a
    /// fatal error before a subscriber exists) is not exempt by position,
    /// because nothing distinguishes it from a leftover line except intent; it
    /// says so at the site with
    /// `#[cfg_attr(dylint_lib = "trogon_dylint_lints", allow(debug_remnants, reason = "..."))]`.
    ///
    /// This rule is ported from the `debug_remnants` lint in
    /// <https://github.com/li-kai/rust-lints>; the credit for it is theirs.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// println!("request: {:?}", request);
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// tracing::info!(?request, "request received");
    /// ```
    pub DEBUG_REMNANTS,
    Deny,
    "record diagnostics as `tracing` events, not as writes to the process's stdout or stderr",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects code that replaces a `Result`'s error without reading it:
    /// `map_err` with a closure whose parameter is `_` or a binding the body
    /// never uses, and `.ok()` fed straight into `ok_or` / `ok_or_else`.
    /// Direct standard `ToString` conversions in `map_err` are also reported
    /// when a wrapper retains only that text instead of the typed cause.
    ///
    /// Out of scope: an error type of `()`, `!`, or `Infallible`, since there
    /// is nothing to lose, and fallbacks such as `unwrap_or_else(|_| ...)`
    /// and `or_else`.
    ///
    /// ### Why is this bad?
    ///
    /// The original error says why the operation failed. Replacing it with a
    /// bare variant leaves `Error::source` empty, so logs and error reports
    /// stop at the wrapper and the cause is unrecoverable. Carrying the error
    /// as a `#[source]` field keeps the chain intact at no cost to the caller.
    /// A deliberate drop is stated at the site with
    /// `#[cfg_attr(dylint_lib = "trogon_dylint_lints", expect(discarded_error_source, reason = "..."))]`.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// #[derive(Debug, thiserror::Error)]
    /// enum CredentialsError {
    ///     #[error("invalid JSON")]
    ///     InvalidJson,
    /// }
    ///
    /// fn parse(document: &str) -> Result<serde_json::Value, CredentialsError> {
    ///     serde_json::from_str(document).map_err(|_| CredentialsError::InvalidJson)
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// #[derive(Debug, thiserror::Error)]
    /// enum CredentialsError {
    ///     #[error("invalid JSON")]
    ///     InvalidJson(#[source] serde_json::Error),
    /// }
    ///
    /// fn parse(document: &str) -> Result<serde_json::Value, CredentialsError> {
    ///     serde_json::from_str(document).map_err(CredentialsError::InvalidJson)
    /// }
    /// ```
    pub DISCARDED_ERROR_SOURCE,
    Warn,
    "the original error should be carried as a source, not discarded",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a reference to an item of another crate that is marked
    /// `#[doc(hidden)]`: a path in an expression, type, pattern, or `use` item
    /// that names a hidden item or goes through a hidden crate or module, or a
    /// method call to a hidden method or a method of a hidden impl or trait.
    /// Where an item is defined does not matter, only the path written to it,
    /// since a hidden module's item re-exported publicly is public API. Code produced by a macro expansion is
    /// not reported, since a macro reaching into its own crate's hidden items
    /// is the reason they are hidden.
    ///
    /// Crates you own may be listed in a `dylint.toml` in the target
    /// workspace's root, and their hidden items are allowed:
    ///
    /// ```toml
    /// [doc_hidden_access]
    /// owned_crates = ["my_macros_runtime"]
    /// ```
    ///
    /// ### Why is this bad?
    ///
    /// Hidden items are a crate's internals, exposed only so its own macros
    /// can expand into other crates. They are not part of the public API and
    /// carry no stability promise, so a patch release can rename or remove
    /// them and break the caller.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// use some_crate::__private::Helper;
    ///
    /// fn run() {
    ///     some_crate::__private::register();
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// use some_crate::Helper;
    ///
    /// fn run() {
    ///     some_crate::register();
    /// }
    /// ```
    pub DOC_HIDDEN_ACCESS,
    Deny,
    "an item that another crate marks `#[doc(hidden)]` should not be accessed",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects equality checks and string probes that are driven by
    /// `std::error::Error` display text.
    /// Diagnostic assertions in test functions and test-support code are
    /// exempt because the rendered message and its redaction are their contract.
    /// Production functions remain checked when compiled into a test target.
    ///
    /// ### Why is this bad?
    ///
    /// Display text is presentation, not a semantic contract. If behavior
    /// depends on the text returned by `Error::to_string`, changing a human
    /// message can change retry policy, authorization decisions, status
    /// mapping, or protocol behavior.
    ///
    /// ### Example
    ///
    /// ```rust
    /// # fn classify(error: anyhow::Error) -> bool {
    /// error.to_string().contains("not found")
    /// # }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust
    /// # enum DomainError { NotFound }
    /// # fn classify(error: DomainError) -> bool {
    /// matches!(error, DomainError::NotFound)
    /// # }
    /// ```
    pub ERROR_STRING_COMPARISON,
    Deny,
    "error display strings must not drive behavior",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a type that implements `std::error::Error` (whether hand-written
    /// or derived with `thiserror`) whose name does not end in `Error`.
    ///
    /// ### Why is this bad?
    ///
    /// The `Error` suffix is the signal, readable at any call site, that a type
    /// is a failure value. Without it a reader has to find the type's definition
    /// to learn whether `Err(EmptySecret)` returns an error or some marker value,
    /// and error types blend in with ordinary structs and enums. Requiring the
    /// suffix on every type that implements `Error` makes the role legible from
    /// the name alone. A type named exactly `Error` (the crate- or module-root
    /// error enum) already satisfies the rule.
    ///
    /// ### Example
    ///
    /// ```rust
    /// #[derive(Debug, thiserror::Error)]
    /// #[error("secret must not be empty")]
    /// pub struct EmptySecret;
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust
    /// #[derive(Debug, thiserror::Error)]
    /// #[error("secret must not be empty")]
    /// pub struct EmptySecretError;
    /// ```
    pub ERROR_TYPE_NAMING,
    Deny,
    "name types that implement `std::error::Error` with an `Error` suffix",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a constructor named `new` (or a `new_*` variant) whose body can
    /// panic: `.unwrap()` or `.expect(...)` on a `Result` or an `Option`, a
    /// `panic!`, or an `unreachable!`.
    ///
    /// ### Why is this bad?
    ///
    /// `new` is the name Rust reserves for construction that cannot fail, and a
    /// caller reads it that way: there is no `Err` to match, nothing for `?` to
    /// carry, and no way to recover short of `catch_unwind`. A panic reached
    /// through that name takes the whole process down for a failure the caller
    /// was never given the chance to handle, and a library consumer cannot wrap
    /// the call in error handling of their own. Returning `Result<Self, _>`
    /// (renaming to `try_new` when an infallible constructor stays beside it),
    /// or moving the fallible work out to the caller, puts the failure back in
    /// the signature where it can be seen.
    ///
    /// `todo!` and `unimplemented!` are left to rustc's own lints for
    /// unfinished code. A constructor that already returns `Result` or `Option`
    /// has said its construction can fail and is left alone, as is one in a
    /// trait impl, where the implementor owns neither the name nor the return
    /// type. Test and benchmark sources are exempt, since a panic there fails
    /// the test that caused it rather than surprising a caller.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// impl Client {
    ///     pub fn new(endpoint: &str) -> Self {
    ///         Self {
    ///             endpoint: Url::parse(endpoint).expect("invalid endpoint"),
    ///         }
    ///     }
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// impl Client {
    ///     pub fn new(endpoint: &str) -> Result<Self, ParseError> {
    ///         Ok(Self {
    ///             endpoint: Url::parse(endpoint)?,
    ///         })
    ///     }
    /// }
    /// ```
    pub FALLIBLE_NEW,
    Deny,
    "a constructor named `new` must not panic; return `Result` or rename it `try_new`",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects inline modules declared with a body block (`mod foo { ... }`)
    /// instead of being backed by their own file (`mod foo;`).
    ///
    /// ### Why is this bad?
    ///
    /// Module bodies belong in files. Inline blocks bury structure inside an
    /// unrelated file, grow without bound, and make navigation depend on
    /// scrolling rather than the file tree. A file-per-module layout keeps the
    /// physical structure and the module structure in sync. A child module in
    /// its own file still reaches the parent module's private items, so the
    /// usual reason to inline `#[cfg(test)] mod tests { ... }` does not apply.
    /// A test suite in `parser.rs` belongs in sibling `parser_tests.rs`, loaded
    /// as a child module with `#[cfg(test)] #[path = "parser_tests.rs"] mod tests;`,
    /// or in `parser/tests.rs` once it spans more than one file, as
    /// `test_module_naming` describes. Its logical path is still `parser::tests`
    /// either way, so private access is preserved.
    /// Cargo integration and benchmark targets, macro-generated declarations,
    /// and generated sources marked `@generated` or `DO NOT EDIT` near their
    /// top are exempt.
    ///
    /// ### Example
    ///
    /// ```rust
    /// mod twin {
    ///     pub fn run() {}
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust
    /// // in twin.rs
    /// pub fn run() {}
    /// ```
    ///
    /// ```rust
    /// // in the parent
    /// mod twin;
    /// ```
    pub INLINE_MODULE_BLOCK,
    Deny,
    "declare modules in their own file with `mod foo;`, not inline `mod foo { ... }`",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a `for` loop whose iterated expression is a method chain in
    /// which at least one call takes a closure, such as
    /// `for x in items.iter().filter(|x| x.ready())`. Adapters that take no
    /// closure, such as `enumerate`, `rev`, `zip` and `lines`, are left alone.
    ///
    /// ### Why is this bad?
    ///
    /// The closures in a chain are the logic that decides what the loop
    /// visits, and the loop header gives them no name. Assigning the chain to
    /// a variable documents what it selects, and keeps the header down to the
    /// one thing it should say: what is iterated.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// for bug in descriptions.iter().filter_map(|d| parse(d).ok()).filter(|b| b.priority <= P1) {
    ///     assign(bug);
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// let urgent_bugs = descriptions
    ///     .iter()
    ///     .filter_map(|d| parse(d).ok())
    ///     .filter(|b| b.priority <= P1);
    /// for bug in urgent_bugs {
    ///     assign(bug);
    /// }
    /// ```
    pub ITERATOR_CHAIN_IN_FOR_HEADER,
    Deny,
    "name an iterator chain that uses closures with a variable instead of building it in a `for` header",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects `str::replace` or `str::replacen` called on a string literal, or
    /// on a `const` or `static` `&str`, to fill in placeholders. A receiver that
    /// is a runtime value, such as a variable, a field, or a `String`, is out of
    /// scope: replacing inside data is not templating.
    ///
    /// ### Why is this bad?
    ///
    /// A literal with placeholders replaced at runtime is a template with a
    /// hand-rolled syntax. The compiler cannot check that the placeholder names
    /// match the substitutions, and a misspelled one is left in the output
    /// silently. A standard format string is checked at compile time and
    /// everyone already reads it.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// let greeting = "Hello, {name}!".replace("{name}", name);
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// let greeting = format!("Hello, {name}!");
    /// ```
    pub LITERAL_TEMPLATE_REPLACE,
    Deny,
    "fill in a literal template with `format!`, not `str::replace`",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects hand-written `impl std::error::Error` blocks.
    ///
    /// ### Why is this bad?
    ///
    /// Manual `Error` (and the `Display` it depends on) implementations are
    /// boilerplate that drifts: a new variant can be forgotten in `Display`
    /// or `source`, and the wiring is easy to get subtly wrong. Deriving the
    /// error keeps the message and source chain declarative next to each
    /// variant.
    ///
    /// ### Example
    ///
    /// ```rust
    /// # use std::fmt;
    /// # enum MyError { Io(std::io::Error) }
    /// # impl fmt::Display for MyError {
    /// #     fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("io error") }
    /// # }
    /// impl std::error::Error for MyError {}
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust
    /// #[derive(Debug, thiserror::Error)]
    /// enum MyError {
    ///     #[error("io error")]
    ///     Io(#[from] std::io::Error),
    /// }
    /// ```
    pub MANUAL_ERROR_IMPL,
    Deny,
    "implement `std::error::Error` with the thiserror derive, not by hand",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a `use` statement whose braces reach into another module: an
    /// entry inside `{..}` that contains `::`, such as `use foo::{Foo, bar::Bar};`.
    /// This is the shape rustfmt produces with `imports_granularity = "Module"`.
    ///
    /// ### Why is this bad?
    ///
    /// When one statement spans several modules, the module an item comes
    /// from is buried inside a tree, and a one-line change reflows the whole
    /// tree. One statement per module keeps every import findable by its
    /// module path and keeps diffs to the line that changed. Stable rustfmt
    /// cannot enforce this granularity, so the lint does.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// use foo::{Foo, bar::{Bar, Baz}};
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// use foo::Foo;
    /// use foo::bar::{Bar, Baz};
    /// ```
    pub MULTI_MODULE_USE,
    Deny,
    "a `use` statement should import items from one module",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Warns on each module-level `pub` or `pub(crate)` struct or enum after
    /// the first in a source file. Only declarations active in the current
    /// compilation count. Test code, generated code, and macro expansions
    /// are excluded.
    ///
    /// ### Why is this bad?
    ///
    /// Separate files make shared types easier to find. A private helper
    /// such as a representation enum can stay beside the type that owns it.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// pub struct InvoiceId(u64);
    /// pub(crate) enum InvoiceState { Open, Paid }
    /// ```
    ///
    /// Move `InvoiceState` to its own module and preserve existing paths
    /// and visibility. If splitting would expose private implementation
    /// details to a wider scope, keep the types together and put a reasoned
    /// `#[expect(multiple_types_per_file, reason = "...")]` on the extra type.
    pub MULTIPLE_TYPES_PER_FILE,
    Warn,
    "declare at most one public or crate-visible struct or enum per source file",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects an inherent `new` whose body does nothing but hand its one
    /// argument to a single-field struct: `Self(v)`, `Self { field: v }`, and
    /// the same written with the type's own name, optionally with `v`
    /// carried through `.into()`, `.to_owned()`, `.to_string()`, or
    /// `.into_owned()`.
    ///
    /// Out of scope: constructors that take `impl Into<T>` or a generic
    /// parameter, more than one argument, an impl with generic parameters, a
    /// multi-field or enum self type, a body with a `let` or any call beyond
    /// the one conversion, and anything reachable from outside the crate
    /// (configurable; see below).
    ///
    /// ### Why is this bad?
    ///
    /// A constructor that only renames its argument into the type is a
    /// conversion wearing `new`'s name. `From` says the same thing through a
    /// trait the standard library already expects: it composes with `.into()`
    /// at the call site, with `?` through `From`-based error conversion, and
    /// with any API written against `impl Into<T>`. `new` earns its keep when
    /// it does real setup work, such as opening a handle or validating input;
    /// a constructor that is pure relabeling does not need its own name.
    ///
    /// By default, a `new` reachable from outside the crate is left alone, to
    /// avoid breaking a public API out from under a downstream caller.
    /// Configure this with a `dylint.toml` in the target workspace's root:
    ///
    /// ```toml
    /// [new_instead_of_from]
    /// avoid_breaking_exported_api = false
    /// ```
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// pub struct Label(String);
    ///
    /// impl Label {
    ///     pub fn new(value: String) -> Self {
    ///         Self(value)
    ///     }
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// pub struct Label(String);
    ///
    /// impl From<String> for Label {
    ///     fn from(value: String) -> Self {
    ///         Self(value)
    ///     }
    /// }
    /// ```
    pub NEW_INSTEAD_OF_FROM,
    Warn,
    "a single-field wrapper's `new` that only wraps its argument should be `From` instead",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a struct with named fields whose name ends in `Options` and
    /// whose fields are all public (`pub`, `pub(crate)`, or `pub(super)`)
    /// when the type does not implement `Default`, whether derived or
    /// written by hand.
    ///
    /// Out of scope: tuple and unit structs, structs without fields, structs
    /// with any private field, and structs with type or const generic
    /// parameters, because whether they implement `Default` depends on the
    /// arguments chosen at each use.
    ///
    /// ### Why is this bad?
    ///
    /// A struct of public fields that bundles the options of a function is
    /// filled in by the caller. Without `Default`, the caller has to name
    /// every field, and adding a field breaks every call site. With it, the
    /// caller writes only what differs and takes the rest with struct update
    /// syntax.
    ///
    /// This is advisory because some fields have no meaningful default.
    /// Required endpoints, identities, and credentials must stay explicit;
    /// keep a validating constructor and state that invariant in a reasoned
    /// `expect` instead of inventing a default. Consumers that deny warnings
    /// also promote this advisory diagnostic to an error.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// pub struct ConnectOptions {
    ///     pub retries: u32,
    ///     pub verbose: bool,
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// #[derive(Default)]
    /// pub struct ConnectOptions {
    ///     pub retries: u32,
    ///     pub verbose: bool,
    /// }
    ///
    /// let options = ConnectOptions { retries: 3, ..Default::default() };
    /// ```
    pub OPTIONS_STRUCT_WITHOUT_DEFAULT,
    Warn,
    "an options struct with all public fields should implement `Default`",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects `.map_err(..)?` that `?` can do on its own.
    ///
    /// The first case is a mapper that repeats the `From` conversion `?` makes:
    /// `.map_err(Error::from)?`, `.map_err(Into::into)?`,
    /// `.map_err(|e| Error::from(e))?`, or `.map_err(|e| e.into())?`, when the
    /// mapper's result type is exactly the type `?` converts into. It applies to
    /// any type, since dropping the `map_err` does not change behavior. A path
    /// that spells out a type the bare `?` would lose, such as
    /// `<Error as From<Source>>::from` or `Into::<Error>::into`,
    /// is left alone, because it may be what fixes a generic source type.
    ///
    /// The second is a mapper that only wraps the error in a variant of the enum
    /// `?` converts into: `.map_err(Error::Variant)?`,
    /// `.map_err(|e| Error::Variant(e))?`, or
    /// `.map_err(|source| Error::Variant { source })?`. It fires when the enum is
    /// local and derives `thiserror::Error`, the variant has exactly one field of the
    /// mapped error type, and no other variant wraps that same type.
    ///
    /// ### Why is this bad?
    ///
    /// The source type already names the variant, so the mapping decides
    /// nothing. Repeating it at every call site is noise, and it hides the
    /// sites where `map_err` does carry meaning. With `#[from]` on the variant,
    /// `?` alone performs the conversion.
    ///
    /// ### Out of scope
    ///
    /// A `map_err` without `?` is left alone, as is macro code and a closure that
    /// annotates its parameter. So is a two step
    /// conversion, such as mapping into an error that `?` then boxes.
    ///
    /// For the variant case, a source type that another variant also holds, in any field and possibly
    /// inside an `Option`, is ambiguous: `map_err` picks the meaning. Variants
    /// with more fields, mappers that add context or convert the error, enums
    /// with generic parameters, enums from other crates, enums whose
    /// `Error` impl is not derived by thiserror, enums with a hand written `From`
    /// for the source type, and a `?` that converts into other generic arguments
    /// are left alone.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// #[derive(Debug, thiserror::Error)]
    /// enum ConfigError {
    ///     #[error("failed to read the config")]
    ///     Read(#[source] std::io::Error),
    /// }
    ///
    /// let text = std::fs::read_to_string(path).map_err(ConfigError::Read)?;
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// #[derive(Debug, thiserror::Error)]
    /// enum ConfigError {
    ///     #[error("failed to read the config")]
    ///     Read(#[from] std::io::Error),
    /// }
    ///
    /// let text = std::fs::read_to_string(path)?;
    /// ```
    pub REDUNDANT_ERROR_MAPPING,
    Warn,
    "let `?` convert an error instead of mapping it by hand",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects an inherent `&self` getter whose whole body is `&self.field`, or
    /// `self.field` for a `Copy` field, returning exactly the field's type, on a
    /// struct the crate does not export, when a caller of the getter can already
    /// build any value of that struct: every field is visible wherever the
    /// getter is, or an associated function at least as visible stores each of
    /// its arguments in a field unchanged.
    ///
    /// ### Why is this bad?
    ///
    /// A getter earns its place by keeping the field from being set freely.
    /// Where construction is already unrestricted it keeps nothing out, so it
    /// is a second name for the field that readers have to open to learn that
    /// it does no work. Making the field visible at the getter's visibility says
    /// the same thing directly.
    ///
    /// ### Out of scope
    ///
    /// The lint cannot see invariants, so it only fires when construction is
    /// already unguarded. A constructor that computes, converts, or fixes any
    /// field, takes a narrower type than the field, or is less visible than the
    /// getter keeps it quiet, as do trait impls, exported types, and macro or
    /// test code. What remains is a struct built once and never mutated, whose
    /// author wants the getter to block later misuse. That is why this is a
    /// warning with a reasoned `allow` as the way out.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// pub(crate) struct Endpoint {
    ///     port: u16,
    /// }
    ///
    /// impl Endpoint {
    ///     pub(crate) fn new(port: u16) -> Self {
    ///         Self { port }
    ///     }
    ///
    ///     pub(crate) fn port(&self) -> u16 {
    ///         self.port
    ///     }
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// pub(crate) struct Endpoint {
    ///     pub(crate) port: u16,
    /// }
    /// ```
    pub REDUNDANT_FIELD_GETTER,
    Warn,
    "make the field visible instead of returning it from a getter that protects nothing",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a `#[path = "..."]` attribute on an external module declaration
    /// (`mod foo;`) when it points at the very file Rust would resolve to on its
    /// own.
    ///
    /// ### Why is this bad?
    ///
    /// For a file-backed module `bar.rs`, `mod foo;` already resolves to
    /// `bar/foo.rs` (or `bar/foo/mod.rs`); for a directory owner (`mod.rs`,
    /// `lib.rs`, `main.rs`) it resolves to the sibling `foo.rs`. Spelling that
    /// default out with `#[path]` is noise that must be hand-maintained and kept
    /// in sync with the file tree. The common case is `#[cfg(test)] mod tests;`
    /// whose `tests.rs` already sits in the conventional location. A `#[path]`
    /// pointing anywhere other than the default is load-bearing and is left
    /// alone.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// // in bar.rs, next to bar/tests.rs
    /// #[cfg(test)]
    /// #[path = "bar/tests.rs"]
    /// mod tests;
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// // in bar.rs, next to bar/tests.rs
    /// #[cfg(test)]
    /// mod tests;
    /// ```
    pub REDUNDANT_MODULE_PATH,
    Deny,
    "drop `#[path]` when `mod foo;` already resolves to the same file",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a `serde_json::json!` invocation in production code.
    ///
    /// ### Why is this bad?
    ///
    /// A `json!` literal is an anonymous payload shape. The keys are strings the
    /// compiler never checks, the value types are whatever the literal happens to
    /// hold, and the same wire shape gets respelled at every site that builds
    /// it, so a renamed field is found by whoever reads the failing payload
    /// rather than by `cargo check`. Modelling the payload as a type with
    /// `#[derive(Serialize)]` gives the shape a name, a single definition, and a
    /// schema that the consumer side can deserialize into, and
    /// `serde_json::to_value` still produces the `Value` the API wanted. Tests
    /// are exempt: a fixture's whole job is to spell a payload out literally,
    /// including the malformed ones no type can express. A genuinely dynamic
    /// shape (pass-through of a foreign document, a protocol whose fields are
    /// only known at runtime) is a real exception, so the lint is suppressible at
    /// the site with a stated reason. Generated files (those carrying an
    /// `@generated` marker near the top) are exempt too, since their contents are
    /// dictated by codegen.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// let body = serde_json::json!({
    ///     "error": { "code": code, "message": message },
    /// });
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// #[derive(serde::Serialize)]
    /// struct ErrorBody {
    ///     error: ErrorDetail,
    /// }
    ///
    /// #[derive(serde::Serialize)]
    /// struct ErrorDetail {
    ///     code: i32,
    ///     message: String,
    /// }
    ///
    /// let body = serde_json::to_value(ErrorBody {
    ///     error: ErrorDetail { code, message },
    /// })?;
    /// ```
    pub SERDE_JSON_MACRO,
    Deny,
    "build JSON payloads from a `Serialize` type, not an ad-hoc `serde_json::json!` literal",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects an `allow(serde_json_macro)` (or `expect(serde_json_macro)`)
    /// attribute that carries no `reason = "..."`.
    ///
    /// ### Why is this bad?
    ///
    /// `serde_json_macro` is suppressible because a genuinely dynamic payload
    /// is a real exception, not because the rule is optional. Rust accepts a
    /// bare `allow`, so without this check the escape hatch costs one line and
    /// records nothing: the next reader cannot tell an argued exception from a
    /// silenced diagnostic, and cannot tell when the exception stopped being
    /// true. Requiring the reason keeps the justification next to the code it
    /// justifies, where review sees it.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// #[cfg_attr(dylint_lib = "trogon_dylint_lints", allow(serde_json_macro))]
    /// fn passthrough(document: &RawValue) -> Value { ... }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// #[cfg_attr(
    ///     dylint_lib = "trogon_dylint_lints",
    ///     allow(
    ///         serde_json_macro,
    ///         reason = "the upstream document is forwarded verbatim and has no fixed schema"
    ///     )
    /// )]
    /// fn passthrough(document: &RawValue) -> Value { ... }
    /// ```
    pub SERDE_JSON_MACRO_ALLOW_WITHOUT_REASON,
    Deny,
    "state the technical reason when suppressing `serde_json_macro`",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a direct call to a `std::env` environment-variable reader
    /// (`var`, `var_os`, `vars`, `vars_os`) outside the `trogon-std` crate.
    ///
    /// ### Why is this bad?
    ///
    /// Reading process environment variables at the call site couples logic to
    /// ambient global state: the value cannot be supplied in a test without
    /// mutating the real environment, which is process-global and races across
    /// parallel tests. `trogon-std` models the read as the `ReadEnv` trait, with
    /// `SystemEnv` in production and `InMemoryEnv` in tests, so a unit can take
    /// `&impl ReadEnv` and be driven deterministically. Calling `std::env`
    /// directly forks that contract and reintroduces the untestable global. The
    /// `SystemEnv` implementation inside `trogon-std` is the one place allowed to
    /// reach `std::env`, so the lint is silent there.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// let url = std::env::var("NATS_URL").unwrap_or_else(|_| "nats://localhost:4222".into());
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// use trogon_std::env::ReadEnv;
    ///
    /// fn nats_url(env: &impl ReadEnv) -> String {
    ///     env.var("NATS_URL").unwrap_or_else(|_| "nats://localhost:4222".into())
    /// }
    /// ```
    pub STD_ENV_ACCESS,
    Deny,
    "read environment variables through an injected `trogon_std::env::ReadEnv`, not `std::env` directly",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects `macro_rules!` definitions declared inside a function body.
    ///
    /// ### Why is this bad?
    ///
    /// Function-local macros lean on definition-site hygiene to silently
    /// capture surrounding local variables, which hides the macro's real
    /// inputs and pins the definition inside an unrelated function. At module
    /// scope every input must be passed explicitly, the macro is visible in
    /// the file structure, and it can be reused and reviewed on its own.
    ///
    /// ### Example
    ///
    /// ```rust
    /// fn build() {
    ///     let base = 1;
    ///     macro_rules! add {
    ///         ($x:expr) => { base + $x };
    ///     }
    ///     let _ = add!(2);
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust
    /// macro_rules! add {
    ///     ($base:expr, $x:expr) => { $base + $x };
    /// }
    ///
    /// fn build() {
    ///     let base = 1;
    ///     let _ = add!(base, 2);
    /// }
    /// ```
    pub FUNCTION_LOCAL_MACRO_RULES,
    Deny,
    "macro_rules! definitions must live at module scope",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects `use` declarations placed inside a function body (or any block)
    /// instead of at module level.
    ///
    /// ### Why is this bad?
    ///
    /// `use` is pure name resolution: a function-local import is never required,
    /// since every name it brings in is equally reachable by its full path or by
    /// a module-level `use` (with `as` for collisions). Hiding imports inside
    /// function bodies scatters a module's dependency surface across its
    /// functions, so what a file depends on can no longer be read from the top
    /// of the file. Keep imports at module level where they are discoverable.
    /// Macro-generated imports come from expansion and are exempt.
    ///
    /// ### Example
    ///
    /// ```rust
    /// fn render(value: u8) -> String {
    ///     use std::fmt::Write;
    ///     let mut out = String::new();
    ///     write!(out, "{value}").unwrap();
    ///     out
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust
    /// use std::fmt::Write;
    ///
    /// fn render(value: u8) -> String {
    ///     let mut out = String::new();
    ///     write!(out, "{value}").unwrap();
    ///     out
    /// }
    /// ```
    pub FUNCTION_LOCAL_USE,
    Deny,
    "declare `use` imports at module level, not inside a function body",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects unit-test modules whose logical name or resolved source file
    /// does not follow the owner's test layout, unit tests placed directly in
    /// the crate root, and reserved test modules or source files compiled into
    /// a non-test target.
    /// Public API tests belong in the crate's `tests/` directory beside `src/`,
    /// as checked by `prefer_integration_tests`; this layout governs retained
    /// tests that need private implementation access.
    ///
    /// ### Why is this bad?
    ///
    /// A module's unit tests have one place to look: its `tests` child. A suite
    /// that fits in one file sits beside the implementation it owns, without a
    /// directory that exists only to hold tests. A suite that outgrows one file
    /// moves into the owner's module directory rather than scattering more
    /// files beside the implementation, and its groups stay children of
    /// `tests`, so the owner still declares a single test module. The
    /// declaration remains inside the owner, preserving the logical child
    /// module and its access to private implementation.
    ///
    /// A child `tests` module in `parser.rs` loads sibling `parser_tests.rs`.
    /// Once the suite spans more than one file, `parser.rs` declares
    /// `#[cfg(test)] mod tests;` instead, the suite lives in `parser/tests.rs`,
    /// and each group is a `*_tests` child declared there, such as
    /// `mod parse_tests;` loading `parser/tests/parse_tests.rs`. Groups are
    /// never siblings of `tests`: a `*_tests` module declared directly in the
    /// owner is reported wherever its file sits. Crate roots use `lib_tests.rs`
    /// and `main_tests.rs`, or `src/tests.rs` with groups under `src/tests/`.
    /// Directory modules backed by `mod.rs` use `tests.rs` beside it, with
    /// groups under `tests/`. The resolved owner and body files determine
    /// placement, including when a module is renamed with `#[path]`; equivalent
    /// path spellings are accepted.
    ///
    /// Test-only names (`tests`/`*_tests`) and source filenames are reserved:
    /// a normal build reports them unless the module is removed by its test
    /// gate. A filename alone does not confer a production-code exemption.
    /// Cargo integration and benchmark targets are identified by the
    /// compiler-process `CARGO_TARGET_TMPDIR` environment variable, including
    /// custom target paths and `harness = false`. Macro-generated declarations
    /// and sources marked `@generated` or `DO NOT EDIT` are exempt.
    ///
    /// Run both normal targets and test targets. This rule only sees configured
    /// modules rustc loads; it does not inspect inactive feature/platform
    /// branches or discover unreferenced files. Test-support modules without
    /// test functions keep their ordinary names.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// // in parser.rs
    /// #[test]
    /// fn accepts_empty_input() {}
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// // in parser.rs
    /// #[cfg(test)]
    /// #[path = "parser_tests.rs"]
    /// mod tests;
    ///
    /// // in parser_tests.rs
    /// use super::parse;
    /// ```
    ///
    /// Once the suite spans more than one file:
    ///
    /// ```rust,ignore
    /// // in parser.rs
    /// #[cfg(test)]
    /// mod tests;
    ///
    /// // in parser/tests.rs
    /// use super::parse;
    ///
    /// mod parse_tests;
    ///
    /// // in parser/tests/parse_tests.rs
    /// use super::super::parse;
    /// ```
    pub TEST_MODULE_NAMING,
    Deny,
    "keep unit tests in the owner's `tests` module, in a sibling file or under the owner's module directory",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a string literal passed as the field-name argument to
    /// `tracing::Span::record`.
    ///
    /// ### Why is this bad?
    ///
    /// Telemetry identifiers are a contract shared with dashboards, alerts, and
    /// trace correlation. The semantic-convention registry is the single source
    /// of truth for that contract, and `trogon-semconv` generates a constant for
    /// every attribute key. Spelling a key inline as `"session_id"` forks that
    /// contract: a registry rename no longer reaches the call site, and a typo
    /// silently records onto a field nobody queries. Recording through the
    /// generated constant keeps every emitted key tied to the registry.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// tracing::Span::current().record("session_id", id.as_str());
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// use trogon_semconv::attribute::SESSION_ID;
    ///
    /// tracing::Span::current().record(SESSION_ID, id.as_str());
    /// ```
    pub TELEMETRY_ATTRIBUTE_LITERAL,
    Deny,
    "record telemetry fields with a generated `trogon_semconv` constant, not an inline string literal",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a string literal passed as the key argument to
    /// `opentelemetry::KeyValue::new`.
    ///
    /// ### Why is this bad?
    ///
    /// A `KeyValue` key is a telemetry attribute identifier, the same contract
    /// that `tracing::Span::record` carries (see `telemetry_attribute_literal`).
    /// The semantic-convention registry is the single source of truth for that
    /// contract, and `trogon-semconv` generates a constant for every attribute
    /// key. Spelling the key inline as `"messaging.system"` forks the contract:
    /// a registry rename no longer reaches the call site, and a typo silently
    /// emits onto an attribute nobody queries.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// KeyValue::new("messaging.system", "nats");
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// use trogon_semconv::attribute::MESSAGING_SYSTEM;
    ///
    /// KeyValue::new(MESSAGING_SYSTEM, "nats");
    /// ```
    pub TELEMETRY_KEY_VALUE_LITERAL,
    Deny,
    "build `KeyValue` keys from a generated `trogon_semconv` constant, not an inline string literal",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a string literal passed as the instrument-name argument to an
    /// `opentelemetry` `Meter` builder (`u64_counter`, `f64_histogram`, the
    /// gauge and up-down-counter variants, and their observable forms).
    ///
    /// ### Why is this bad?
    ///
    /// A metric name is a telemetry contract shared with dashboards and alerts.
    /// The semantic-convention registry is the single source of truth, and
    /// `trogon-semconv` generates a constant for every metric. Spelling the name
    /// inline as `"acp.requests"` forks that contract: a registry rename no
    /// longer reaches the call site, and a typo silently creates a second,
    /// unqueried instrument.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// meter.u64_counter("acp.requests");
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// use trogon_semconv::metric::ACP_REQUESTS;
    ///
    /// meter.u64_counter(ACP_REQUESTS);
    /// ```
    pub TELEMETRY_METRIC_NAME_LITERAL,
    Deny,
    "name metric instruments with a generated `trogon_semconv` constant, not an inline string literal",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects an `opentelemetry` `Meter` instrument builder (`u64_counter`,
    /// `f64_histogram`, the gauge and up-down-counter variants, and their
    /// observable forms) opened anywhere outside the `trogon-semconv` crate.
    ///
    /// ### Why is this bad?
    ///
    /// A metric is a contract of name, description, and unit, all defined once in
    /// the semantic-convention registry. `trogon-semconv` generates a `build_*`
    /// constructor per metric that bakes those three together. Opening the
    /// builder inline at a call site restates the description and unit by hand,
    /// where they drift from the registry (a renamed metric, a reworded
    /// description, or a dropped unit goes unnoticed). Routing every instrument
    /// through its generated constructor keeps the whole contract single-sourced.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// let requests = meter
    ///     .u64_counter(metric::ACP_REQUESTS)
    ///     .with_description("Total number of ACP requests")
    ///     .build();
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// let requests = trogon_semconv::metric::build_acp_requests(&meter);
    /// ```
    pub TELEMETRY_METRIC_CONSTRUCTION,
    Deny,
    "construct metric instruments through a generated `trogon_semconv::metric::build_*` constructor",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a string literal used as the span name in a `tracing`
    /// span-construction macro (`info_span!`, `span!`, and the other level
    /// variants) or in `#[instrument(name = "...")]`.
    ///
    /// ### Why is this bad?
    ///
    /// A span name is a telemetry contract shared with trace search and
    /// dashboards. The semantic-convention registry is the single source of
    /// truth, and `trogon-semconv` generates a constant for every span name.
    /// Spelling the name inline as `"http.server.request"` forks that contract:
    /// a registry rename no longer reaches the call site, and a typo silently
    /// produces a span nobody correlates on. Field names inside the macro are
    /// left alone; `tracing` requires those to be bare identifiers, so they
    /// cannot reference a constant.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// tracing::info_span!("http.server.request", method = %method);
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// use trogon_semconv::span::HTTP_SERVER_REQUEST;
    ///
    /// tracing::info_span!(HTTP_SERVER_REQUEST, method = %method);
    /// ```
    pub TELEMETRY_SPAN_NAME_LITERAL,
    Deny,
    "name spans with a generated `trogon_semconv` constant, not an inline string literal",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects the creation of a channel whose queue has no capacity:
    /// `std::sync::mpsc::channel`, `tokio::sync::mpsc::unbounded_channel`,
    /// `futures::channel::mpsc::unbounded`, `flume::unbounded`,
    /// `crossbeam::channel::unbounded`, and `async_channel::unbounded`.
    ///
    /// ### Why is this bad?
    ///
    /// An unbounded queue turns a throughput mismatch into a memory leak. A
    /// producer that outruns its consumer never learns that it is ahead: the
    /// send always succeeds, the queue grows for as long as the imbalance
    /// lasts, and the first symptom is the process being killed for its
    /// resident size. The imbalance does not have to be permanent to do this,
    /// because a burst arriving faster than the consumer drains is enough.
    ///
    /// A capacity is what makes the mismatch observable and survivable. When
    /// the queue is full the sender waits (or is told the queue is full), so
    /// backpressure reaches the producer, and through it whatever the producer
    /// is reading from: a socket stops being drained, a JetStream consumer
    /// stops acking, an HTTP handler stops accepting. The bound also names the
    /// worst-case memory the queue can hold, which an unbounded channel leaves
    /// as a property of the workload.
    ///
    /// Test sources are exempt: a test drives both ends of its channel, so the
    /// producer cannot outrun the consumer in a way that outlives the test.
    ///
    /// This rule is ported from the `unbounded_channel` lint in
    /// <https://github.com/li-kai/rust-lints>; the credit for it is theirs.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// let (tx, rx) = tokio::sync::mpsc::channel(EVENT_QUEUE_CAPACITY);
    /// ```
    pub UNBOUNDED_CHANNEL,
    Deny,
    "give a channel an explicit capacity, so a slow consumer applies backpressure instead of consuming memory",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a `tracing` event macro (`info!`, `warn!`, `error!`, `debug!`,
    /// `trace!`, `event!`) whose captured values are all interpolated into the
    /// message through format placeholders, with no structured field among
    /// them.
    ///
    /// ### Why is this bad?
    ///
    /// A field is queryable and a message is not. `tracing` records fields as
    /// typed key-value pairs that a subscriber can filter, index, and forward
    /// to a log backend as columns; a value baked into the message text is
    /// reachable only by whoever writes the right regular expression against
    /// the rendered string. Interpolating the value also drops its name, so
    /// the same quantity is `session {}` at one site and `for session {}` at
    /// the next, and nothing ties them together. Naming the value as a field
    /// costs the same number of tokens and keeps the message the constant part
    /// a reader scans for. A callsite that already carries at least one field
    /// is left alone: mixing a field with a formatted message is a deliberate
    /// middle ground, not an oversight. A message with no placeholders
    /// captures nothing and has nothing to structure. Test sources
    /// (`tests.rs`, `*_tests.rs`) are exempt.
    ///
    /// This rule is ported from the `unstructured_log_fields` lint in
    /// <https://github.com/li-kai/rust-lints>; the credit for it is theirs.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// tracing::info!("user {} hit {}", user_id, path);
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// tracing::info!(user_id, path, "user hit endpoint");
    /// ```
    pub UNSTRUCTURED_LOG_FIELDS,
    Deny,
    "record log values as `tracing` fields, not as format arguments in the message",
}

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Detects a decider whose `WRITE_PRECONDITION` associated const is
    /// `WritePrecondition::Any`, unless the declaration carries an `allow` that
    /// states a reason.
    ///
    /// ### Why is this bad?
    ///
    /// `Any` is the one variant that appends without checking anything first,
    /// so the decision a command made from the state it read is written even if
    /// another writer changed that state in between. That is occasionally
    /// correct, for a fact that commutes with every other fact on the stream,
    /// and it is silently wrong for anything that guards an invariant. The
    /// difference lives entirely in the *why*, which is invisible at a call
    /// site that reads `WritePrecondition::Any` and nothing else.
    ///
    /// The const already makes every decider's choice visible. This makes the
    /// one dangerous choice argued: an `allow` with a `reason` records the
    /// commutativity claim next to the code that depends on it, where a
    /// reviewer can disagree with it. A bare `allow` is reported, because
    /// silencing the question is not answering it.
    ///
    /// ### Example
    ///
    /// ```rust,ignore
    /// impl Decider for RenameSession {
    ///     const WRITE_PRECONDITION: WritePrecondition = WritePrecondition::Any;
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,ignore
    /// impl Decider for RenameSession {
    ///     const WRITE_PRECONDITION: WritePrecondition = WritePrecondition::StreamExists;
    /// }
    /// ```
    ///
    /// or, where the event genuinely commutes:
    ///
    /// ```rust,ignore
    /// impl Decider for RenameSession {
    ///     #[cfg_attr(
    ///         dylint_lib = "trogon_dylint_lints",
    ///         allow(
    ///             weakened_write_precondition,
    ///             reason = "a rename is a last-writer-wins fact that guards no invariant"
    ///         )
    ///     )]
    ///     const WRITE_PRECONDITION: WritePrecondition = WritePrecondition::Any;
    /// }
    /// ```
    pub WEAKENED_WRITE_PRECONDITION,
    Deny,
    "argue an unconditional `WritePrecondition::Any` append, or name the invariant it depends on",
}

#[derive(Default)]
struct TrogonLints {
    policy: policy_config::PolicyConfig,
    acyclic_modules: acyclic_modules::AcyclicModules,
    debug_remnants: debug_remnants::DebugRemnants,
    doc_hidden_access: doc_hidden_access::DocHiddenAccess,
    error_string_comparison: error_string_comparison::ErrorStringComparison,
    function_local_use: function_local_use::FunctionLocalUse,
    multiple_types_per_file: multiple_types_per_file::MultipleTypesPerFile,
    new_instead_of_from: new_instead_of_from::NewInsteadOfFrom,
    serde_json_macro: serde_json_macro::SerdeJsonMacro,
    secret_exposure_in_diagnostics: secret_exposure_in_diagnostics::SecretExposureInDiagnostics,
    std_env_access: std_env_access::StdEnvAccess,
    telemetry_attribute_literal: telemetry_attribute_literal::TelemetryAttributeLiteral,
    telemetry_key_value_literal: telemetry_key_value_literal::TelemetryKeyValueLiteral,
    telemetry_metric_construction: telemetry_metric_construction::TelemetryMetricConstruction,
    telemetry_metric_name_literal: telemetry_metric_name_literal::TelemetryMetricNameLiteral,
    telemetry_span_name_literal: telemetry_span_name_literal::TelemetrySpanNameLiteral,
    unstructured_log_fields: unstructured_log_fields::UnstructuredLogFields,
}

impl<'tcx> LateLintPass<'tcx> for TrogonLints {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        test_module_naming::check_crate(cx);
    }

    fn check_local(&mut self, cx: &LateContext<'tcx>, local: &'tcx LetStmt<'tcx>) {
        self.error_string_comparison.check_local(cx, local);
    }

    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        assertions_on_fixed_literals::check_expr(cx, expr);
        blocking_call_in_async::check_expr(cx, expr);
        discarded_error_source::check_expr(cx, expr);
        discarded_task_handle::check_expr(cx, expr);
        iterator_chain_in_for_header::check_expr(cx, expr);
        literal_template_replace::check_expr(cx, expr);
        process_global_mutation_in_tests::check_expr(cx, expr);
        redundant_error_mapping::check_expr(cx, expr);
        self.secret_exposure_in_diagnostics.check_expr(cx, expr);
        unbounded_channel::check_expr(cx, expr);
        self.acyclic_modules.check_expr(cx, expr);
        self.debug_remnants.check_expr(cx, expr);
        self.doc_hidden_access.check_expr(cx, expr);
        self.error_string_comparison.check_expr(cx, expr);
        self.serde_json_macro.check_expr(cx, expr);
        if self.policy.uses_telemetry_adapters() {
            self.telemetry_attribute_literal.check_expr(cx, expr);
            self.telemetry_key_value_literal.check_expr(cx, expr);
            self.telemetry_metric_construction
                .check_expr(cx, expr, self.policy.semconv_crates());
            self.telemetry_metric_name_literal.check_expr(cx, expr);
            self.telemetry_span_name_literal.check_expr(cx, expr);
        }
        if self.policy.uses_trogon_adapters() {
            self.std_env_access.check_expr(cx, expr);
        }
        self.unstructured_log_fields.check_expr(cx, expr);
    }

    fn check_fn(
        &mut self,
        cx: &LateContext<'tcx>,
        kind: FnKind<'tcx>,
        _: &'tcx FnDecl<'tcx>,
        body: &'tcx Body<'tcx>,
        span: Span,
        def_id: LocalDefId,
    ) {
        fallible_new::check_fn(cx, kind, body, span, def_id);
        self.new_instead_of_from.check_fn(cx, kind, body, span, def_id);
        prefer_integration_tests::check_fn(cx, kind, body, def_id);
    }

    fn check_stmt(&mut self, cx: &LateContext<'tcx>, stmt: &'tcx Stmt<'tcx>) {
        discarded_task_handle::check_stmt(cx, stmt);
        function_local_macro_rules::check_stmt(cx, stmt);
        self.function_local_use.check_stmt(cx, stmt);
    }

    fn check_path(&mut self, cx: &LateContext<'tcx>, path: &rustc_hir::Path<'tcx>, hir_id: HirId) {
        self.doc_hidden_access.check_path(cx, path, hir_id);
    }

    fn check_ty(&mut self, cx: &LateContext<'tcx>, ty: &'tcx Ty<'tcx, AmbigArg>) {
        self.acyclic_modules.check_ty(cx, ty);
    }

    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx Item<'tcx>) {
        self.acyclic_modules.check_item(cx, item);
        constant_outside_constants_module::check_item(cx, item);
        error_type_naming::check_item(cx, item);
        inline_module_block::check_item(cx, item);
        manual_error_impl::check_item(cx, item);
        self.multiple_types_per_file.check_item(cx, item);
        options_struct_without_default::check_item(cx, item);
        test_module_naming::check_item(cx, item);
    }

    fn check_impl_item(&mut self, cx: &LateContext<'tcx>, impl_item: &'tcx ImplItem<'tcx>) {
        if self.policy.uses_trogon_adapters() {
            weakened_write_precondition::check_impl_item(cx, impl_item);
        }
        redundant_field_getter::check_impl_item(cx, impl_item);
    }

    fn check_crate_post(&mut self, cx: &LateContext<'tcx>) {
        self.acyclic_modules.check_crate_post(cx);
        self.multiple_types_per_file.check_crate_post(cx);
        self.unstructured_log_fields.check_crate_post(cx);
    }
}

rustc_session::impl_lint_pass!(TrogonLints => [
    ACYCLIC_MODULES,
    ASSERTIONS_ON_FIXED_LITERALS,
    BLOCKING_CALL_IN_ASYNC,
    CONSTANT_OUTSIDE_CONSTANTS_MODULE,
    DEBUG_REMNANTS,
    DISCARDED_ERROR_SOURCE,
    DISCARDED_TASK_HANDLE,
    DOC_HIDDEN_ACCESS,
    ERROR_STRING_COMPARISON,
    ERROR_TYPE_NAMING,
    FALLIBLE_NEW,
    FUNCTION_LOCAL_MACRO_RULES,
    FUNCTION_LOCAL_USE,
    INLINE_MODULE_BLOCK,
    ITERATOR_CHAIN_IN_FOR_HEADER,
    LITERAL_TEMPLATE_REPLACE,
    MANUAL_ERROR_IMPL,
    MULTIPLE_TYPES_PER_FILE,
    NEW_INSTEAD_OF_FROM,
    OPTIONS_STRUCT_WITHOUT_DEFAULT,
    PREFER_INTEGRATION_TESTS,
    SECRET_EXPOSURE_IN_DIAGNOSTICS,
    PROCESS_GLOBAL_MUTATION_IN_TESTS,
    REDUNDANT_ERROR_MAPPING,
    REDUNDANT_FIELD_GETTER,
    SERDE_JSON_MACRO,
    STD_ENV_ACCESS,
    TELEMETRY_ATTRIBUTE_LITERAL,
    TELEMETRY_KEY_VALUE_LITERAL,
    TELEMETRY_METRIC_CONSTRUCTION,
    TELEMETRY_METRIC_NAME_LITERAL,
    TELEMETRY_SPAN_NAME_LITERAL,
    TEST_MODULE_NAMING,
    UNBOUNDED_CHANNEL,
    UNSTRUCTURED_LOG_FIELDS,
    WEAKENED_WRITE_PRECONDITION,
]);

rustc_session::impl_lint_pass!(multi_module_use::MultiModuleUse => [MULTI_MODULE_USE]);

rustc_session::impl_lint_pass!(redundant_module_path::RedundantModulePath => [REDUNDANT_MODULE_PATH]);

rustc_session::impl_lint_pass!(policy_lint_suppression_without_reason::PolicyLintSuppressionWithoutReason => [POLICY_LINT_SUPPRESSION_WITHOUT_REASON]);

rustc_session::impl_lint_pass!(
    serde_json_macro_allow_without_reason::SerdeJsonMacroAllowWithoutReason
        => [SERDE_JSON_MACRO_ALLOW_WITHOUT_REASON]
);

#[test]
fn ui_prefer_integration_tests() {
    dylint_testing::ui_test(env!("CARGO_PKG_NAME"), "ui_prefer_integration_tests");
}

#[test]
fn ui() {
    dylint_testing::ui_test(env!("CARGO_PKG_NAME"), "ui");
    dylint_testing::ui_test(env!("CARGO_PKG_NAME"), "ui_test_module_roots");
}

#[test]
fn ui_error_message_assertions() {
    dylint_testing::ui_test(env!("CARGO_PKG_NAME"), "ui_error_string_tests");
}

#[test]
fn ui_new_instead_of_from_without_exported_guard() {
    dylint_testing::ui::Test::src_base(env!("CARGO_PKG_NAME"), "ui_new_instead_of_from_config")
        .dylint_toml("[new_instead_of_from]\navoid_breaking_exported_api = false\n")
        .run();
}

#[test]
fn ui_doc_hidden_access_owned_crates() {
    dylint_testing::ui::Test::src_base(env!("CARGO_PKG_NAME"), "ui_doc_hidden_access_config")
        .dylint_toml("[doc_hidden_access]\nowned_crates = [\"std\", \"core\"]\n")
        .run();
}

#[test]
fn ui_portable_profile() {
    dylint_testing::ui::Test::src_base(env!("CARGO_PKG_NAME"), "ui_portable_profile")
        .dylint_toml("[trogon_dylint_lints]\nprofile = \"portable\"\n")
        .run();
}

#[test]
fn ui_telemetry_profile() {
    dylint_testing::ui::Test::src_base(env!("CARGO_PKG_NAME"), "ui_telemetry_profile")
        .dylint_toml("[trogon_dylint_lints]\nprofile = \"telemetry\"\n")
        .run();
}

#[test]
fn ui_portable_adapters() {
    dylint_testing::ui::Test::example(env!("CARGO_PKG_NAME"), "portable_adapters")
        .dylint_toml("[trogon_dylint_lints]\nprofile = \"portable\"\n")
        .rustc_flags(["--cfg=portable_profile"])
        .run();
}

#[test]
fn ui_invalid_profile() {
    dylint_testing::ui::Test::src_base(env!("CARGO_PKG_NAME"), "ui_invalid_profile")
        .dylint_toml("[trogon_dylint_lints]\nprofile = \"portable_typo\"\n")
        .run();
}

#[test]
fn ui_unknown_profile_field() {
    dylint_testing::ui::Test::src_base(env!("CARGO_PKG_NAME"), "ui_unknown_profile_field")
        .dylint_toml("[trogon_dylint_lints]\nprofiles = \"portable\"\n")
        .run();
}

#[test]
fn ui_malformed_profile() {
    dylint_testing::ui::Test::src_base(env!("CARGO_PKG_NAME"), "ui_malformed_profile")
        .dylint_toml("[trogon_dylint_lints]\nprofile = 17\n")
        .run();
}

// The telemetry lints gate on real `tracing` / `opentelemetry` types, so their
// fixtures live as example targets where they can depend on those crates; the
// dependency-free `ui` directory cannot. All examples run under a single test:
// the compiletest harness mutates process-global state, so concurrent example
// runs race.
#[test]
fn ui_examples() {
    dylint_testing::ui_test_examples(env!("CARGO_PKG_NAME"));
}
