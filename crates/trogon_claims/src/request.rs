//! Shared HTTP request extensions and authentication requirements.
//!
//! Insert a [`PresentedProof`] only after verifying the proof on this request.
//! Refinement compares its thumbprint with the identity's confirmation claim.

pub use crate::credential_outcome::{CredentialOutcome, RejectReason};
pub use crate::presented_proof::PresentedProof;
pub use crate::refinement_extract::{BindingStep, DelegationStep, ExtractRefinement, KindStep};
pub use crate::request_extensions::{
    insert_credential_outcome, insert_presented_proof, insert_principal, insert_shared_principal,
};
pub use crate::step_up::{StepUpRequired, StepUpRequirement, StepUpRequirementError};
pub use crate::unauthenticated::Unauthenticated;
