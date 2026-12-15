#![cfg(feature = "approval")]

use claims_server_example::approval::{Directory, InMemoryDirectory};
use trogon_claims::{object_id, ActorIssuer, ActorKey, ClientId, Issuer, PrincipalKey, SubjectId};

#[test]
fn directory_scopes_users_and_services_by_issuer_and_key_kind() {
    let directory = InMemoryDirectory::from_json(
        r#"{
          "users": [
            {"iss":"first","sub":"same","id":"alice"},
            {"iss":"second","sub":"same","id":"bob"}
          ],
          "services": [
            {"iss":"first","sub":"same","id":"assistant"},
            {"iss":"first","client_id":"same","id":"workflow"},
            {"iss":"second","sub":"same","id":"other"}
          ]
        }"#,
    )
    .expect("distinct directory keys");
    let first = Issuer::try_new("first").expect("issuer");
    let second = Issuer::try_new("second").expect("issuer");
    let unknown = Issuer::try_new("unknown").expect("issuer");
    let sub = SubjectId::try_new("same").expect("subject");
    let user = |issuer| directory.account(&PrincipalKey::new(issuer, sub.clone()));
    let service = |issuer| {
        directory.service(&ActorKey::Subject {
            issuer,
            sub: sub.clone(),
        })
    };
    assert_eq!(user(first.clone()), Some(object_id!("alice")));
    assert_eq!(user(second.clone()), Some(object_id!("bob")));
    assert_eq!(user(unknown.clone()), None);
    assert_eq!(
        service(ActorIssuer::Stated(first.clone())),
        Some(object_id!("assistant"))
    );
    assert_eq!(service(ActorIssuer::Stated(second)), Some(object_id!("other")));
    assert_eq!(service(ActorIssuer::Stated(unknown)), None);
    assert_eq!(service(ActorIssuer::Unstated), None);
    assert_eq!(service(ActorIssuer::AssumedFromToken(first.clone())), None);
    assert_eq!(
        directory.service(&ActorKey::Client {
            issuer: ActorIssuer::Stated(first),
            client_id: ClientId::try_new("same").expect("client"),
        }),
        Some(object_id!("workflow"))
    );
}

#[test]
fn directory_rejects_duplicate_keys_and_malformed_entries() {
    let subject = r#"{"iss":"first","sub":"same","id":"alice"}"#;
    let client = r#"{"iss":"first","client_id":"same","id":"workflow"}"#;
    for invalid in [
        format!(r#"{{"users":[{subject},{subject}],"services":[]}}"#),
        format!(r#"{{"users":[],"services":[{client},{client}]}}"#),
        format!(r#"{{"users":[{client}],"services":[]}}"#),
        r#"{"users":[],"services":[{"iss":"first","sub":"u","client_id":"c","id":"s"}]}"#.into(),
        r#"{"users":[],"services":[{"iss":"first","sub":"u","client_id":null,"id":"s"}]}"#.into(),
        r#"{"users":[],"services":[{"sub":"u","id":"s"}]}"#.into(),
        r#"{"users":[{"iss":"first","sub":"u","id":"*"}],"services":[]}"#.into(),
        r#"{"users":[{"iss":"first","sub":"u","id":"a","extra":1}],"services":[]}"#.into(),
        r#"{"users":[{"iss":"first","sub":"u","sub":"v","id":"a"}],"services":[]}"#.into(),
        r#"{"users":[{"iss":" ","sub":"u","id":"a"}],"services":[]}"#.into(),
        r#"{"users":[],"services":[{"iss":"first","sub":" ","id":"a"}]}"#.into(),
        r#"{"users":[],"services":[],"extra":[]}"#.into(),
        r#"{"users":[]}"#.into(),
        r#"{"users":[["first","u","alice"]],"services":[]}"#.into(),
        r#"[[],[]]"#.into(),
    ] {
        assert!(
            InMemoryDirectory::from_json(&invalid).is_err(),
            "invalid directory {invalid}"
        );
    }
}

#[test]
fn bundled_directory_accepts_service_aliases() {
    let directory = InMemoryDirectory::from_json(include_str!("../directory.json")).expect("example directory");
    let issuer = ActorIssuer::Stated(Issuer::try_new("https://services.example").expect("issuer"));
    let subject = ActorKey::Subject {
        issuer: issuer.clone(),
        sub: SubjectId::try_new("app-1").expect("subject"),
    };
    let client = ActorKey::Client {
        issuer,
        client_id: ClientId::try_new("assistant-client").expect("client"),
    };
    assert_eq!(directory.service(&subject), Some(object_id!("assistant")));
    assert_eq!(directory.service(&client), directory.service(&subject));
}
