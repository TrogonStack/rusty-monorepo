//! Seed only a fresh, disposable SpiceDB. The application uses a read-only adapter.

use std::net::SocketAddr;
use std::time::Duration;

use spicedb_grpc_tonic::v1::permissions_service_client::PermissionsServiceClient;
use spicedb_grpc_tonic::v1::relationship_update::Operation;
use spicedb_grpc_tonic::v1::schema_service_client::SchemaServiceClient;
use spicedb_grpc_tonic::v1::{
    ContextualizedCaveat, ObjectReference, ReadSchemaRequest, Relationship, RelationshipUpdate, SubjectReference,
    WriteRelationshipsRequest, WriteSchemaRequest,
};
use tonic::metadata::MetadataValue;
use tonic::service::interceptor::InterceptedService;
use tonic::service::Interceptor;
use tonic::transport::{Channel, Endpoint};
use tonic::{Code, Request};

pub fn object(kind: &str, id: &str) -> ObjectReference {
    ObjectReference {
        object_type: kind.into(),
        object_id: id.into(),
    }
}

pub fn grant(
    resource: ObjectReference,
    relation: &str,
    subject: ObjectReference,
    caveat: Option<&str>,
) -> RelationshipUpdate {
    RelationshipUpdate {
        operation: Operation::Create.into(),
        relationship: Some(Relationship {
            resource: Some(resource),
            relation: relation.into(),
            subject: Some(SubjectReference {
                object: Some(subject),
                ..Default::default()
            }),
            optional_caveat: caveat.map(|name| ContextualizedCaveat {
                caveat_name: name.into(),
                context: None,
            }),
            optional_expires_at: None,
        }),
    }
}

fn relationships() -> WriteRelationshipsRequest {
    let alice = object("user", "alice");
    let mut updates = vec![
        grant(alice.clone(), "agent", object("service", "assistant"), None),
        grant(alice.clone(), "agent", object("service", "workflow"), None),
        grant(object("document", "protected"), "reviewer", object("user", "bob"), None),
        grant(
            object("document", "conditional"),
            "reviewer",
            alice.clone(),
            Some("is_verified"),
        ),
    ];
    for document in [
        "http",
        "rpc",
        "via-http",
        "via-rpc",
        "chain-http",
        "chain-rpc",
        "self",
        "protected",
        "missing",
        "revoked-direct",
        "revoked-delegated",
        "revoked-after-check",
    ] {
        updates.push(grant(object("document", document), "reviewer", alice.clone(), None));
    }
    WriteRelationshipsRequest {
        updates,
        ..Default::default()
    }
}

pub type Writer<I> = PermissionsServiceClient<InterceptedService<Channel, I>>;

pub async fn seed(
    endpoint: &str,
    token: &str,
) -> Result<Writer<impl Interceptor>, Box<dyn std::error::Error + Send + Sync>> {
    let address: SocketAddr = endpoint
        .strip_prefix("http://")
        .ok_or("expected an HTTP test endpoint")?
        .parse()?;
    if !address.ip().is_loopback() {
        return Err("the SpiceDB fixture requires a loopback address".into());
    }

    let deadline = Duration::from_secs(5);
    let channel = Endpoint::from_shared(format!("http://{address}"))?
        .connect_timeout(deadline)
        .timeout(deadline)
        .connect()
        .await?;
    let mut bearer = MetadataValue::try_from(format!("Bearer {token}"))?;
    bearer.set_sensitive(true);
    let authenticate = move |mut request: Request<()>| {
        request.metadata_mut().insert("authorization", bearer.clone());
        Ok(request)
    };
    let mut schema = SchemaServiceClient::with_interceptor(channel.clone(), authenticate.clone());
    match schema.read_schema(ReadSchemaRequest {}).await {
        Err(status) if status.code() == Code::NotFound => {}
        Err(status) => return Err(status.into()),
        Ok(_) => return Err("refusing to overwrite an existing SpiceDB schema".into()),
    }
    schema
        .write_schema(WriteSchemaRequest {
            schema: include_str!("approval.zed").into(),
        })
        .await?;
    let mut writer = PermissionsServiceClient::with_interceptor(channel, authenticate);
    writer.write_relationships(relationships()).await?;
    Ok(writer)
}
