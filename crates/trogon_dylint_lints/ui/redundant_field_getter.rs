// edition:2024
// compile-flags: --test --crate-type=lib
#![allow(unused)]
#![allow(inline_module_block, reason = "each case needs its own module to control visibility")]
#![allow(multiple_types_per_file, reason = "the cases share one fixture")]
#![allow(new_instead_of_from, reason = "several cases need a single-field `new`")]

use std::time::Instant;

// A verbatim `new` as visible as the getters: both fire.
pub(crate) mod verbatim {
    pub(crate) struct Endpoint {
        host: String,
        port: u16,
    }

    impl Endpoint {
        pub(crate) fn new(host: String, port: u16) -> Self {
            Self { host, port }
        }

        pub(crate) fn host(&self) -> &String {
            &self.host
        }

        // `Copy` by value: fires.
        pub(crate) fn port(&self) -> u16 {
            self.port
        }
    }

    // Tuple struct construction is a struct expression too: fires.
    pub(crate) struct Port(u16);

    impl Port {
        pub(crate) fn new(value: u16) -> Self {
            Self(value)
        }

        pub(crate) fn value(&self) -> u16 {
            self.0
        }
    }

    // A generic constructor covering every instantiation: fires.
    pub(crate) struct Holder<T> {
        value: T,
    }

    impl<T> Holder<T> {
        pub(crate) fn new(value: T) -> Self {
            Holder { value }
        }

        pub(crate) fn value(&self) -> &T {
            &self.value
        }
    }
}

// Every field is visible where the getter is: fires.
mod visible {
    pub(crate) struct Window {
        pub(crate) width: u32,
        pub(crate) height: u32,
    }

    impl Window {
        pub(crate) fn width(&self) -> u32 {
            self.width
        }
    }
}

// `set` is derived from `document`, so no constructor stores it verbatim.
mod snapshot {
    use std::time::Instant;

    pub(crate) struct JwksSnapshot {
        requested_at: Instant,
        on_demand: bool,
        document: String,
        set: Vec<String>,
    }

    impl JwksSnapshot {
        pub(crate) fn fetch(requested_at: Instant, on_demand: bool, document: String) -> Self {
            let set = document.lines().map(str::to_owned).collect();
            Self {
                requested_at,
                on_demand,
                document,
                set,
            }
        }

        pub(crate) fn document(&self) -> &String {
            &self.document
        }

        pub(crate) fn set(&self) -> &Vec<String> {
            &self.set
        }
    }
}

mod guarded {
    // A computed field guards construction.
    pub(crate) struct Computed {
        raw: u16,
        doubled: u16,
    }

    impl Computed {
        pub(crate) fn new(raw: u16, doubled: u16) -> Self {
            Self { raw, doubled: raw * 2 }
        }

        pub(crate) fn raw(&self) -> u16 {
            self.raw
        }
    }

    // A constant field guards construction.
    pub(crate) struct Constant {
        raw: u16,
        version: u16,
    }

    impl Constant {
        pub(crate) fn new(raw: u16) -> Self {
            Self { raw, version: 1 }
        }

        pub(crate) fn raw(&self) -> u16 {
            self.raw
        }
    }

    // The constructor is less visible than the getter.
    pub(crate) struct Narrow {
        raw: u16,
    }

    impl Narrow {
        fn new(raw: u16) -> Self {
            Self { raw }
        }

        pub(crate) fn raw(&self) -> u16 {
            self.raw
        }
    }

    // The parameter type admits fewer values than the field.
    pub(crate) struct Sliced {
        bytes: &'static [u8],
    }

    impl Sliced {
        pub(crate) fn new(bytes: &'static [u8; 4]) -> Self {
            Self { bytes }
        }

        pub(crate) fn bytes(&self) -> &'static [u8] {
            self.bytes
        }
    }

    // The constructor covers one instantiation only.
    pub(crate) struct Tagged<T> {
        value: T,
    }

    impl Tagged<u8> {
        pub(crate) fn new(value: u8) -> Self {
            Self { value }
        }
    }

    impl<T> Tagged<T> {
        pub(crate) fn value(&self) -> &T {
            &self.value
        }
    }

    // The constructor asks more of the argument than the struct does.
    pub(crate) struct Bounded<T> {
        value: T,
    }

    impl<T> Bounded<T> {
        pub(crate) fn new(value: T) -> Self
        where
            T: Ord,
        {
            Self { value }
        }

        pub(crate) fn value(&self) -> &T {
            &self.value
        }
    }

    // An `unsafe` constructor is itself a guard.
    pub(crate) struct Unchecked {
        raw: u16,
    }

    impl Unchecked {
        pub(crate) unsafe fn new_unchecked(raw: u16) -> Self {
            Self { raw }
        }

        pub(crate) fn raw(&self) -> u16 {
            self.raw
        }
    }

    // A test-only constructor does not open construction.
    pub(crate) struct TestBuilt {
        raw: u16,
    }

    impl TestBuilt {
        #[cfg(test)]
        pub(crate) fn new(raw: u16) -> Self {
            Self { raw }
        }

        pub(crate) fn raw(&self) -> u16 {
            self.raw
        }
    }
}

// The type is exported, so the getter lets its representation change.
pub struct Exported {
    pub raw: u16,
}

impl Exported {
    pub fn raw(&self) -> u16 {
        self.raw
    }
}

mod reexported {
    pub struct Reexported {
        pub raw: u16,
    }

    impl Reexported {
        pub fn raw(&self) -> u16 {
            self.raw
        }
    }
}
pub use reexported::Reexported;

mod shapes {
    pub(crate) trait Raw {
        fn raw(&self) -> u16;
    }

    pub(crate) struct Shape {
        pub(crate) raw: u16,
        pub(crate) name: String,
    }

    // A trait method cannot be replaced by a field.
    impl Raw for Shape {
        fn raw(&self) -> u16 {
            self.raw
        }
    }

    impl Shape {
        // Deref coercion changes the return type.
        pub(crate) fn name(&self) -> &str {
            &self.name
        }

        pub(crate) fn owned_name(&self) -> String {
            self.name.clone()
        }

        pub(crate) fn checked_raw(&self) -> u16 {
            let raw = self.raw;
            raw
        }
    }

    macro_rules! getter {
        ($name:ident) => {
            pub(crate) fn $name(&self) -> u16 {
                self.raw
            }
        };
    }

    impl Shape {
        getter!(generated);
    }

    impl Shape {
        #[cfg_attr(
            dylint_lib = "trogon_dylint_lints",
            allow(redundant_field_getter, reason = "the field is written once, at construction")
        )]
        pub(crate) fn allowed_raw(&self) -> u16 {
            self.raw
        }
    }
}

// Lifetimes are compared as written.
pub(crate) mod lifetimes {
    // `&'static str` into a `&'a str` field narrows what a caller can store:
    // quiet.
    pub(crate) struct Narrowed<'a> {
        label: &'a str,
        width: u16,
    }

    impl<'a> Narrowed<'a> {
        pub(crate) fn new(label: &'static str, width: u16) -> Self {
            Self { label, width }
        }

        pub(crate) fn label(&self) -> &&'a str {
            &self.label
        }
    }

    // The impl's own lifetime, stored unchanged: fires.
    pub(crate) struct Borrowed<'a> {
        name: &'a str,
    }

    impl<'a> Borrowed<'a> {
        pub(crate) fn new(name: &'a str) -> Self {
            Self { name }
        }

        pub(crate) fn name(&self) -> &'a str {
            self.name
        }
    }
}

#[cfg(test)]
mod tests {
    struct Probe {
        raw: u16,
    }

    impl Probe {
        fn raw(&self) -> u16 {
            self.raw
        }
    }
}

mod raw_identifiers {
    pub(crate) mod r#type {
        pub(crate) mod middle {
            pub(crate) mod leaf {
                pub(in crate::raw_identifiers::r#type) struct Value {
                    value: u16,
                }

                impl Value {
                    pub(in crate::raw_identifiers::r#type) fn new(value: u16) -> Self {
                        Self { value }
                    }

                    pub(in crate::raw_identifiers::r#type) fn value(&self) -> u16 {
                        self.value
                    }
                }
            }
        }
    }
}
