use std::time::Duration;

use async_nats::jetstream::stream::{Config, DiscardPolicy, StorageType};

use super::*;

fn stream(name: &str) -> Config {
    Config {
        name: name.to_string(),
        ..Default::default()
    }
}

#[test]
fn identical_configs_do_not_drift() {
    let config = Config {
        subjects: vec!["a.>".into()],
        max_age: Duration::from_secs(60),
        ..stream("s")
    };
    assert!(compare(&config, &config, StreamField::ALL, &Fields::All).is_empty());
}

#[test]
fn fields_left_at_default_are_not_compared() {
    let desired = stream("s");
    let live = Config {
        max_age: Duration::from_secs(3600),
        num_replicas: 3,
        storage: StorageType::Memory,
        ..stream("s")
    };
    assert!(compare(&desired, &live, StreamField::ALL, &Fields::NonDefault).is_empty());
}

#[test]
fn declared_fields_are_compared_with_expected_and_actual() {
    let desired = Config {
        max_age: Duration::from_secs(60),
        ..stream("s")
    };
    let live = Config {
        max_age: Duration::from_secs(120),
        ..stream("s")
    };
    let drift = compare(&desired, &live, StreamField::ALL, &Fields::NonDefault);
    assert_eq!(
        drift,
        vec![FieldDrift {
            field: StreamField::MaxAge,
            expected: "60s".into(),
            actual: "120s".into(),
        }]
    );
    assert_eq!(format_drift(&drift), "max_age: expected 60s, found 120s");
}

#[test]
fn non_positive_limits_are_all_unlimited() {
    let desired = Config {
        max_bytes: -1,
        max_messages: -1,
        ..stream("s")
    };
    let live = Config {
        max_bytes: 0,
        max_messages: -1,
        ..stream("s")
    };
    assert!(compare(&desired, &live, StreamField::ALL, &Fields::All).is_empty());

    let limited = Config {
        max_bytes: 10,
        ..stream("s")
    };
    let drift = compare(&limited, &live, StreamField::ALL, &Fields::NonDefault);
    assert_eq!(drift.len(), 1);
    assert_eq!(drift[0].field, StreamField::MaxBytes);
    assert_eq!(drift[0].actual, "unlimited");
}

#[test]
fn zero_replicas_means_one() {
    let desired = Config {
        num_replicas: 1,
        ..stream("s")
    };
    let live = Config {
        num_replicas: 0,
        ..stream("s")
    };
    assert!(compare(&desired, &live, StreamField::ALL, &Fields::All).is_empty());
}

#[test]
fn subjects_compare_as_a_set_and_empty_means_the_name() {
    let desired = Config {
        subjects: vec!["b".into(), "a".into()],
        ..stream("s")
    };
    let live = Config {
        subjects: vec!["a".into(), "b".into()],
        ..stream("s")
    };
    assert!(compare(&desired, &live, StreamField::ALL, &Fields::NonDefault).is_empty());

    let implicit = stream("s");
    let named = Config {
        subjects: vec!["s".into()],
        ..stream("s")
    };
    assert!(compare(
        &implicit,
        &named,
        StreamField::ALL,
        &Fields::Only(vec![StreamField::Subjects])
    )
    .is_empty());
}

#[test]
fn description_none_equals_empty() {
    let desired = Config {
        description: None,
        ..stream("s")
    };
    let live = Config {
        description: Some(String::new()),
        ..stream("s")
    };
    assert!(compare(&desired, &live, StreamField::ALL, &Fields::All).is_empty());
}

#[test]
fn only_enforces_defaults_the_caller_names() {
    let desired = stream("s");
    let live = Config {
        storage: StorageType::Memory,
        discard: DiscardPolicy::New,
        ..stream("s")
    };
    let drift = compare(
        &desired,
        &live,
        StreamField::ALL,
        &Fields::Only(vec![StreamField::Storage]),
    );
    assert_eq!(drift.len(), 1);
    assert_eq!(drift[0].field, StreamField::Storage);
}

#[test]
fn candidates_bound_the_comparison() {
    let desired = Config {
        max_age: Duration::from_secs(1),
        ..stream("s")
    };
    let live = stream("s");
    assert!(compare(&desired, &live, &[StreamField::MaxBytes], &Fields::All).is_empty());
}

#[test]
fn apply_copies_only_the_named_field() {
    let desired = Config {
        max_age: Duration::from_secs(5),
        num_replicas: 3,
        ..stream("s")
    };
    let mut target = Config {
        num_replicas: 1,
        ..stream("s")
    };
    StreamField::MaxAge.apply(&mut target, &desired);
    assert_eq!(target.max_age, Duration::from_secs(5));
    assert_eq!(target.num_replicas, 1);
}

#[test]
fn immutable_fields() {
    let immutable: Vec<_> = StreamField::ALL.iter().filter(|f| f.is_immutable()).collect();
    assert_eq!(
        immutable,
        [&StreamField::Retention, &StreamField::Storage, &StreamField::Mirror]
    );
}
