/// Different servers carry different userinfo, so no single credential applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConflictingUrlCredentials;
