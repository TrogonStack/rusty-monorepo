// edition:2024
// compile-flags: --test
#![allow(dead_code)]

pub(crate) struct InvoiceId(u64);

#[cfg(test)]
pub struct Fixture;

pub(/* scope */ crate) enum InvoiceState {
    Paid,
    Open,
}

#[expect(multiple_types_per_file, reason = "the builder is maintained alongside the identifier")]
pub struct InvoiceIdBuilder;

pub struct Invoice {
    id: InvoiceId,
    state: InvoiceState,
}

// Loading the same declarations twice must produce just one warning for LineItem.
#[allow(multiple_types_per_file, reason = "only the second load checks the shared file")]
#[path = "auxiliary/multiple_types_per_file_shared.rs"]
mod first;
#[path = "auxiliary/multiple_types_per_file_shared.rs"]
mod second;

#[cfg(all(test, not(any())))]
pub struct CombinedFixture;

#[cfg(any(test, any()))]
#[allow(inline_module_block, reason = "check compound test gates on parent modules")]
mod support {
    pub struct Fixture;
}

#[cfg(any(test, all()))]
#[expect(multiple_types_per_file, reason = "this alternative also applies to production")]
pub struct AlwaysAvailable;

#[cfg_attr(not(test), cfg(any()))]
pub struct ConditionalFixture;

#[cfg_attr(not(test), cfg_attr(all(), cfg(any(test, feature = "optional"))))]
pub enum NestedConditionalFixture {}

#[cfg_attr(not(test), cfg(all()))]
#[expect(multiple_types_per_file, reason = "the production predicate is true")]
pub struct AvailableOutsideTests;

#[cfg_attr(all(), cfg(test))]
pub enum ActiveFixture {}

#[cfg_attr(not(test), cfg(any()))]
#[allow(inline_module_block, reason = "exercise an inactive cfg_attr on the parent module")]
mod support_only {
    pub struct NestedFixture;
}

#[cfg_attr(test, derive(Debug))]
#[expect(multiple_types_per_file, reason = "a conditional derive leaves the production type available")]
pub struct Production;
