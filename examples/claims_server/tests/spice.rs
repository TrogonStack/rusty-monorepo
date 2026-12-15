#[path = "support/spice.rs"]
mod spice;

use std::time::Duration;

use trogon_claims::{
    param_name, relation_name, CheckContext, CheckOutcome, CheckRequest, ParamDeclaration, SubjectReference,
};
use trogon_claims_spicedb::{Consistency, SpiceDb, SpiceDbConfig};

type TestError = Box<dyn std::error::Error + Send + Sync>;

fn review(document: &str, user: &str, verified: Option<bool>) -> Result<CheckRequest, TestError> {
    let context = if let Some(value) = verified {
        let declared = ParamDeclaration::new([param_name!("verified")]);
        let mut builder = CheckContext::builder(&declared);
        builder.insert(param_name!("verified"), value)?;
        Some(builder.build())
    } else {
        None
    };
    let subject = format!("user:{user}").parse::<SubjectReference>()?;
    Ok(CheckRequest::new(
        format!("document:{document}").parse()?,
        relation_name!("approve"),
        &subject,
        context,
    ))
}

#[tokio::test]
#[ignore = "requires a fresh local SpiceDB from mise run claims:approval"]
async fn live_permissions_revisions_and_caveats() -> Result<(), TestError> {
    let endpoint = std::env::var("CLAIMS_SPICEDB_ENDPOINT")?;
    let Ok(token) = std::env::var("CLAIMS_SPICEDB_TOKEN") else {
        return Err("missing fixture token".into());
    };
    spice::seed(&endpoint, &token).await?;
    assert!(
        spice::seed(&endpoint, &token).await.is_err(),
        "a second seed must refuse to replace the schema"
    );

    let db = SpiceDb::connect(SpiceDbConfig {
        endpoint: &endpoint,
        service_credential: &token,
        deadline: Duration::from_secs(5),
    })
    .await?;
    let grant = db
        .check(&review("http", "alice", None)?, Consistency::FullyConsistent)
        .await?;
    assert_eq!(grant.outcome(), &CheckOutcome::HasPermission, "Alice is a reviewer");
    let revision = grant.checked_at();
    let denied = db
        .check(
            &review("http", "bob", None)?,
            Consistency::AtExactSnapshot(revision.clone()),
        )
        .await?;
    assert_eq!(
        denied.outcome(),
        &CheckOutcome::NoPermission,
        "Bob cannot approve this document"
    );
    assert!(denied.checked_at() == revision, "use the requested snapshot");

    let decision = db
        .check(
            &review("conditional", "alice", None)?,
            Consistency::AtLeastAsFresh(revision.clone()),
        )
        .await?;
    assert_eq!(
        decision.outcome(),
        &CheckOutcome::Conditional {
            missing: vec![param_name!("verified")]
        },
        "missing evidence leaves the decision conditional"
    );
    for (verified, expected) in [(false, CheckOutcome::NoPermission), (true, CheckOutcome::HasPermission)] {
        let request = review("conditional", "alice", Some(verified))?;
        let decision = db.check(&request, Consistency::FullyConsistent).await?;
        assert_eq!(decision.outcome(), &expected, "evaluate verified={verified}");
    }
    Ok(())
}
