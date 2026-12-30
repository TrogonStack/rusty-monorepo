use super::choice::choice_enum;

choice_enum! {
    /// What to do with symlinks found while discovering skills.
    SymlinkPolicy {
        Follow => "follow",
        Reject => "reject",
    }
}
