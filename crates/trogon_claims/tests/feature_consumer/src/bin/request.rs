use trogon_claims::request;
use trogon_claims::{ClaimText, MutualTls};

fn main() {
    let _proof = request::PresentedProof::<MutualTls>::new("fixture");
    let _requirement = request::StepUpRequirement::try_new(vec![ClaimText::from("mfa")], None).unwrap();
}
