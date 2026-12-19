use trogon_claims::{CheckRequest, ObjectReference, PriorActor, RelationName};

fn reject(resource: ObjectReference, permission: RelationName, prior: PriorActor) {
    let _ = CheckRequest::new(resource, permission, &prior, None);
}

fn main() {}
