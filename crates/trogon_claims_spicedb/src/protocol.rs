use prost_types::Struct;
use spicedb_grpc_tonic::v1;
use spicedb_grpc_tonic::v1::consistency::Requirement;
use trogon_claims::{CheckOutcome, CheckRequest};

use crate::{Consistency, Decision, SpiceDbError, ZedToken};

fn revision(value: ZedToken) -> v1::ZedToken {
    v1::ZedToken { token: value.0 }
}

pub(super) fn encode(
    request: &CheckRequest,
    consistency: Consistency,
) -> Result<v1::CheckPermissionRequest, SpiceDbError> {
    let requirement = match consistency {
        Consistency::MinimizeLatency => Requirement::MinimizeLatency(true),
        Consistency::FullyConsistent => Requirement::FullyConsistent(true),
        Consistency::AtLeastAsFresh(token) => Requirement::AtLeastAsFresh(revision(token)),
        Consistency::AtExactSnapshot(token) => Requirement::AtExactSnapshot(revision(token)),
    };
    Ok(v1::CheckPermissionRequest {
        consistency: Some(v1::Consistency {
            requirement: Some(requirement),
        }),
        resource: Some(v1::ObjectReference {
            object_type: request.resource().object_type().as_str().to_owned(),
            object_id: request.resource().object_id().as_str().to_owned(),
        }),
        permission: request.permission().as_str().to_owned(),
        subject: Some(v1::SubjectReference {
            object: Some(v1::ObjectReference {
                object_type: request.subject().object_type().as_str().to_owned(),
                object_id: request.subject().object_id().as_str().to_owned(),
            }),
            optional_relation: String::new(),
        }),
        context: request.context().map(Struct::try_from).transpose()?,
        with_tracing: false,
    })
}

pub(super) fn decode(response: v1::CheckPermissionResponse) -> Result<Decision, SpiceDbError> {
    let token = response.checked_at.ok_or(SpiceDbError::InvalidToken)?;
    let checked_at = ZedToken::try_new(token.token)?;
    let missing = response
        .partial_caveat_info
        .as_ref()
        .map(|info| info.missing_required_context.as_slice())
        .unwrap_or_default();
    let outcome = CheckOutcome::try_from_wire(response.permissionship, missing.iter().map(String::as_str))?;
    match &outcome {
        CheckOutcome::Conditional { missing } if missing.is_empty() => return Err(SpiceDbError::InvalidCaveat),
        CheckOutcome::HasPermission | CheckOutcome::NoPermission if response.partial_caveat_info.is_some() => {
            return Err(SpiceDbError::InvalidCaveat);
        }
        _ => {}
    }
    Ok(Decision { checked_at, outcome })
}
