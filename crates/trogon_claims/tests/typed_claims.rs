#![cfg(feature = "json")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use trogon_claims::ingest::IngestClaims;
use trogon_claims::{
    AuthenticationType, ClaimSet, Identity, IngestError, IngestProfile, NameClaimType, PrincipalKey, RawClaims,
    RoleClaimType, SubjectId, WellKnownClaim,
};

struct IdentityClaims {
    subject: SubjectId,
}

impl ClaimSet for IdentityClaims {}

impl IngestClaims for IdentityClaims {
    fn try_from_raw(_raw: &RawClaims, key: &PrincipalKey) -> Result<Self, IngestError> {
        Ok(Self {
            subject: key.sub().clone(),
        })
    }
}

#[test]
fn typed_claims_keep_the_identity_subject_without_backend_mapping() {
    let raw =
        RawClaims::from_slice(br#"{"iss":"https://issuer.example.com","sub":"user@example.com#fragment"}"#).unwrap();
    let profile = IngestProfile::new(
        AuthenticationType::try_new("jwt").unwrap(),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    );
    let ingested = Identity::<IdentityClaims>::ingest(&raw, &profile).unwrap();
    assert_eq!(
        ingested.identity().claims().subject.as_str(),
        "user@example.com#fragment"
    );
    assert_eq!(ingested.identity().key().sub().as_str(), "user@example.com#fragment");
}

#[cfg(feature = "spicedb")]
mod spicedb {
    use super::*;
    use trogon_claims::{HasSubject, ObjectId, ObjectType, SubjectMapping, SubjectRef, Verbatim};
    struct UserClaims {
        subject: ObjectId,
    }

    impl ClaimSet for UserClaims {}

    impl HasSubject for UserClaims {
        const SUBJECT_TYPE: ObjectType = ObjectType::from_static_unchecked("user");
        type Mapping = Verbatim;

        fn subject(&self) -> SubjectRef<'_> {
            SubjectRef::new(Self::SUBJECT_TYPE, &self.subject)
        }
    }

    impl IngestClaims for UserClaims {
        fn try_from_raw(_raw: &RawClaims, key: &PrincipalKey) -> Result<Self, IngestError> {
            let subject = <<Self as HasSubject>::Mapping as SubjectMapping>::map(key.sub())
                .map_err(|error| IngestError::claim_for(WellKnownClaim::Sub, error))?;
            Ok(Self { subject })
        }
    }

    fn profile() -> IngestProfile {
        IngestProfile::new(
            AuthenticationType::try_new("jwt").unwrap(),
            NameClaimType::new(WellKnownClaim::PreferredUsername.into()),
            RoleClaimType::new(WellKnownClaim::Roles.into()),
        )
    }

    #[test]
    fn a_typed_claim_set_exposes_its_mapped_subject() {
        let raw = RawClaims::from_slice(br#"{"iss":"https://issuer.example.com","sub":"user-42"}"#).unwrap();
        let ingested = Identity::<UserClaims>::ingest(&raw, &profile()).unwrap();
        let subject = ingested.identity().subject();
        assert_eq!(subject.object_type().as_str(), "user");
        assert_eq!(subject.id().as_str(), "user-42");
    }

    #[test]
    fn a_subject_the_mapping_refuses_fails_ingest() {
        let raw = RawClaims::from_slice(br#"{"iss":"https://issuer.example.com","sub":"*"}"#).unwrap();
        let error = Identity::<UserClaims>::ingest(&raw, &profile()).err().unwrap();
        assert!(matches!(error, IngestError::Claim { .. }));
    }
}

mod role_queries {
    use super::*;
    use std::sync::Arc;
    use trogon_claims::{AuthenticatedPrincipal, ClaimValueError, HasRoles, Principal, RoleName};

    struct ApplicationClaims {
        roles: Vec<RoleName>,
    }

    impl ClaimSet for ApplicationClaims {}

    impl HasRoles for ApplicationClaims {
        fn roles(&self) -> &[RoleName] {
            &self.roles
        }
    }

    impl IngestClaims for ApplicationClaims {
        fn try_from_raw(raw: &RawClaims, _key: &PrincipalKey) -> Result<Self, IngestError> {
            let claim = WellKnownClaim::Roles;
            let roles = raw
                .get(&claim.into())
                .and_then(|v| v.as_array())
                .ok_or_else(|| IngestError::claim_for(claim, ClaimValueError::Missing))?
                .into_iter()
                .map(|value| {
                    let text = value.as_string().ok_or_else(|| {
                        IngestError::claim_for(claim, ClaimValueError::WrongType { expected: "string" })
                    })?;
                    RoleName::try_new(text).map_err(|error| IngestError::claim_for(claim, error))
                })
                .collect::<Result<_, _>>()?;
            Ok(Self { roles })
        }
    }

    fn identity(body: &[u8]) -> Identity<ApplicationClaims> {
        let profile = IngestProfile::new(
            AuthenticationType::try_new("jwt").unwrap(),
            NameClaimType::new(WellKnownClaim::Sub.into()),
            RoleClaimType::new(WellKnownClaim::Roles.into()),
        );
        Identity::ingest(&RawClaims::from_slice(body).unwrap(), &profile)
            .unwrap()
            .into_identity()
    }

    fn contains<C: HasRoles>(principal: &Principal<C>, role: &RoleName) -> bool {
        principal.is_in_role(role)
    }

    #[test]
    fn typed_role_queries_follow_authenticated_identities_across_refinements() {
        let primary = identity(br#"{"iss":"a","sub":"1","roles":["writer","editor"],"groups":["admin"]}"#);
        let other = identity(br#"{"iss":"b","sub":"2","roles":["auditor"],"act":{"sub":"3","roles":["admin"]}}"#);
        let editor = RoleName::try_new("editor").unwrap();
        let auditor = RoleName::try_new("auditor").unwrap();
        let admin = RoleName::try_new("admin").unwrap();
        assert!(primary.as_authenticated().unwrap().is_in_role(&editor));
        assert!(!primary.as_authenticated().unwrap().is_in_role(&auditor));
        assert!(!Principal::<ApplicationClaims>::anonymous().is_in_role(&editor));
        let principal = Principal::new(primary)
            .with_identity(Identity::Anonymous)
            .with_identity(other);
        assert!(contains(&principal, &editor));
        assert!(contains(&principal, &auditor));
        assert!(!contains(&principal, &admin));
        assert!(!contains(&principal, &RoleName::try_new("Editor").unwrap()));
        let authenticated = AuthenticatedPrincipal::try_new(Arc::new(principal)).unwrap();
        assert!(authenticated.is_in_role(&auditor));
        let direct = authenticated.try_direct().unwrap();
        assert!(direct.is_in_role(&editor));
        assert!(direct.is_in_role(&auditor));
        assert!(!direct.is_in_role(&admin));
    }
}
