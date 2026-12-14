use trogon_claims_syntax::validate_non_empty;

use crate::claim_text::ClaimText;
use crate::constants::LOCAL_AUTHORITY;
use crate::errors::ValueKind;
use crate::value_object::string_value_object;

string_value_object!(shared Issuer, ValueKind::Issuer, validate_non_empty);

impl Issuer {
    pub(crate) const fn local_authority() -> Self {
        Self(ClaimText::literal(LOCAL_AUTHORITY))
    }
}
