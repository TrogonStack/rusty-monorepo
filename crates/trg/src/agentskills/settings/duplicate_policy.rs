use super::choice::choice_enum;

choice_enum! {
    /// What to do when two skills share a name.
    DuplicatePolicy {
        First => "first",
        Error => "error",
    }
}
