use super::choice::choice_enum;

choice_enum! {
    /// How an installed skill is linked to its source.
    InstallMode {
        Auto => "auto",
        Symlink => "symlink",
        Copy => "copy",
    }
}
