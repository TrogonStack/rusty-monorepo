use super::choice::choice_enum;

choice_enum! {
    /// Where skills are installed by default.
    InstallScope {
        Project => "project",
        Global => "global",
    }
}
