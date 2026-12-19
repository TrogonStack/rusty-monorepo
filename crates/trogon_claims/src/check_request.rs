use crate::authorization_subject::AuthorizationSubject;
use crate::caveat_context::CheckContext;
use crate::object_reference::ObjectReference;
use crate::relation_name::RelationName;
use crate::subject_reference::SubjectReference;

#[derive(Clone, Debug, PartialEq)]
pub struct CheckRequest {
    resource: ObjectReference,
    permission: RelationName,
    subject: SubjectReference,
    context: Option<CheckContext>,
}

impl CheckRequest {
    /// Supply an authorization subject derived from a trusted identity.
    /// An unverified identity hint cannot stand in for that subject.
    ///
    /// ```compile_fail,E0277
    /// use trogon_claims::{CheckRequest, ObjectReference, RelationName, UnverifiedDirectedPrincipal};
    /// fn check(resource: ObjectReference, permission: RelationName, hint: UnverifiedDirectedPrincipal) {
    ///     let _ = CheckRequest::new(resource, permission, &hint, None);
    /// }
    /// ```
    ///
    /// Prior actors supply audit history only.
    ///
    /// ```compile_fail,E0277
    /// use trogon_claims::{CheckRequest, ObjectReference, PriorActor, RelationName};
    /// fn check(resource: ObjectReference, permission: RelationName, prior: PriorActor) {
    ///     let _ = CheckRequest::new(resource, permission, &prior, None);
    /// }
    /// ```
    pub fn new(
        resource: ObjectReference,
        permission: RelationName,
        subject: &impl AuthorizationSubject,
        context: Option<CheckContext>,
    ) -> Self {
        Self {
            resource,
            permission,
            subject: subject.subject_reference(),
            context,
        }
    }

    pub fn resource(&self) -> &ObjectReference {
        &self.resource
    }

    pub fn permission(&self) -> &RelationName {
        &self.permission
    }

    pub fn subject(&self) -> &SubjectReference {
        &self.subject
    }

    pub fn context(&self) -> Option<&CheckContext> {
        self.context.as_ref()
    }
}
