use super::choice::choice_enum;

choice_enum! {
    /// Which git submodules are fetched along with a repository.
    SubmodulePolicy {
        SameHost => "same-host",
        All => "all",
    }
}
