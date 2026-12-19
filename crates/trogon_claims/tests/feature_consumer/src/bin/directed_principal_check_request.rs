use trogon_claims::{CheckRequest, ObjectReference, RelationName, UnverifiedDirectedPrincipal};

fn reject(resource: ObjectReference, permission: RelationName, hint: UnverifiedDirectedPrincipal) {
    let _ = CheckRequest::new(resource, permission, &hint, None);
}

fn main() {}
