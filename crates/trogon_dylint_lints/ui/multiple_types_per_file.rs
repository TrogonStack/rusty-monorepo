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
