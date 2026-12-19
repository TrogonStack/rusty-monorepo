// edition:2024
// rustc-env:OUT_DIR=ui/auxiliary/multiple_types_per_file_out
#![allow(dead_code)]

enum Repr {
    Known,
    Custom(String),
}

pub(self) struct RootPrivate;

#[cfg(all())]
pub struct ClaimType(Repr);
#[cfg(any())]
pub enum ClaimType {}

impl ClaimType {
    pub fn known() -> Self {
        Self(Repr::Known)
    }
}

impl Default for ClaimType {
    fn default() -> Self {
        Self::known()
    }
}

pub type Alias = ClaimType;
pub use ClaimType as Renamed;

#[allow(inline_module_block, reason = "exercise restricted visibility syntax in the same physical file")]
mod nested {
    pub(super) struct ParentOnly;
    pub(self) enum Local {}
    pub(in crate) struct Restricted;
}

macro_rules! declare_type {
    ($name:ident) => {
        pub struct $name;
    };
}
declare_type!(Generated);

#[path = "auxiliary/multiple_types_per_file_generated.rs"]
mod generated;

#[path = "auxiliary/multiple_types_per_file_out/bindings.rs"]
mod bindings;

fn main() {
    pub struct Temporary;
    pub(crate) enum LocalState {}
}
