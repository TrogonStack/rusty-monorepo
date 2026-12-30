// edition:2024
// compile-flags: --test --crate-type=lib
#![allow(test_module_naming, inline_module_block, reason = "this fixture isolates constants in helper type signatures")]

pub fn exported() -> u8 { 7 }
const fn private_length() -> usize { 2 }

#[cfg(test)]
mod tests {
    struct LiteralLength { values: [u8; 2] }
    struct PrivateLength { values: [u8; super::private_length()] }

    #[test]
    fn literal_length_can_move() {
        let fixture = LiteralLength { values: [super::exported(); 2] };
        assert_eq!(fixture.values[0], 7);
    }

    #[test]
    fn private_length_stays_here() {
        let fixture = PrivateLength { values: [super::exported(); 2] };
        assert_eq!(fixture.values[0], 7);
    }
}
