use crate::claim::Claim;
use crate::claim_set::{ClaimSet, RoleQuery};
use crate::claim_type::ClaimType;
use crate::claim_value::ClaimValue;
use crate::role_claim_type::RoleClaimType;
use crate::role_name::RoleName;

#[cfg(any(feature = "json", feature = "serde"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) enum ClaimShape {
    Scalar,
    Array,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DynamicClaims {
    pub(crate) claims: Vec<Claim>,
    pub(crate) unprojected: Vec<ClaimType>,
    #[cfg(any(feature = "json", feature = "serde"))]
    pub(crate) source_shapes: Vec<(ClaimType, ClaimShape)>,
}

impl DynamicClaims {
    pub fn from_claims(claims: Vec<Claim>) -> Self {
        Self {
            claims,
            unprojected: Vec::new(),
            #[cfg(any(feature = "json", feature = "serde"))]
            source_shapes: Vec::new(),
        }
    }

    pub fn claims(&self) -> &[Claim] {
        &self.claims
    }

    pub fn find_first(&self, claim_type: &ClaimType) -> Option<&Claim> {
        self.claims.iter().find(|claim| claim.claim_type() == claim_type)
    }

    pub fn find_all<'a>(&'a self, claim_type: &'a ClaimType) -> impl Iterator<Item = &'a Claim> + 'a {
        self.claims.iter().filter(move |claim| claim.claim_type() == claim_type)
    }

    pub fn has_claim(&self, claim_type: &ClaimType) -> bool {
        self.find_first(claim_type).is_some()
    }

    pub fn unprojected(&self) -> &[ClaimType] {
        &self.unprojected
    }
}

impl ClaimSet for DynamicClaims {}

impl RoleQuery for DynamicClaims {
    fn contains_role(&self, selector: &RoleClaimType, role: &RoleName) -> bool {
        if self.unprojected().contains(selector.claim_type()) {
            return false;
        }
        let mut values = self.find_all(selector.claim_type()).map(Claim::value);
        let Some(first) = values.next() else {
            return false;
        };
        let match_role = |found: bool, value: &ClaimValue| match value {
            ClaimValue::Text(text) if !text.as_str().is_empty() => Some(found || text.as_str() == role.as_str()),
            _ => None,
        };
        match first {
            ClaimValue::List(items) => {
                if values.next().is_some() {
                    return false;
                }
                items.iter().try_fold(false, match_role).unwrap_or(false)
            }
            _ => std::iter::once(first)
                .chain(values)
                .try_fold(false, match_role)
                .unwrap_or(false),
        }
    }
}
