#[cfg(feature = "spicedb")]
use crate::object_id::ObjectId;
#[cfg(feature = "spicedb")]
use crate::object_type::ObjectType;
use crate::role_claim_type::RoleClaimType;
use crate::role_name::RoleName;
#[cfg(feature = "spicedb")]
use crate::subject_mapping::SubjectMapping;

pub trait ClaimSet {}

#[cfg(feature = "spicedb")]
pub trait HasSubject: ClaimSet {
    const SUBJECT_TYPE: ObjectType;
    type Mapping: SubjectMapping;

    fn subject(&self) -> SubjectRef<'_>;
}

/// A typed claim set selects its role assertions when constructing the set.
/// Only the roles exposed here participate in typed membership queries.
///
/// ```
/// use trogon_claims::{HasRoles, Principal, RoleName};
///
/// fn contains<C: HasRoles>(principal: &Principal<C>, role: &RoleName) -> bool {
///     principal.is_in_role(role)
/// }
/// ```
///
/// A claim set without role assertions has no membership query.
///
/// ```compile_fail,E0599
/// use trogon_claims::{ClaimSet, Principal, RoleName};
///
/// struct NoRoles;
/// impl ClaimSet for NoRoles {}
///
/// fn contains(principal: &Principal<NoRoles>, role: &RoleName) -> bool {
///     principal.is_in_role(role)
/// }
/// ```
pub trait HasRoles: ClaimSet {
    fn roles(&self) -> &[RoleName];
}

pub trait RoleQuery: ClaimSet {
    fn contains_role(&self, selector: &RoleClaimType, role: &RoleName) -> bool;
}

impl<C: HasRoles> RoleQuery for C {
    fn contains_role(&self, _selector: &RoleClaimType, role: &RoleName) -> bool {
        self.roles().contains(role)
    }
}

#[cfg(feature = "spicedb")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubjectRef<'a> {
    object_type: ObjectType,
    id: &'a ObjectId,
}

#[cfg(feature = "spicedb")]
impl<'a> SubjectRef<'a> {
    pub fn new(object_type: ObjectType, id: &'a ObjectId) -> Self {
        Self { object_type, id }
    }

    pub fn object_type(&self) -> &ObjectType {
        &self.object_type
    }

    pub fn id(&self) -> &ObjectId {
        self.id
    }
}
