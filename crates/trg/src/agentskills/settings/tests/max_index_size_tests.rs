use crate::agentskills::settings::max_index_size::MaxIndexSize;

fn bytes(text: &str) -> Option<u64> {
    MaxIndexSize::from_toml(&toml::Value::String(text.to_string())).map(|size| size.bytes())
}

#[test]
fn sizes_are_read_with_binary_and_decimal_units() {
    assert_eq!(bytes("1MiB"), Some(1_048_576));
    assert_eq!(bytes("512KiB"), Some(524_288));
    assert_eq!(bytes("1kb"), Some(1_000));
    assert_eq!(bytes("2 MB"), Some(2_000_000));
    assert_eq!(bytes("0.5MiB"), Some(524_288));
    assert_eq!(bytes("64MiB"), Some(67_108_864));
    assert_eq!(bytes("2097152"), Some(2_097_152));
    assert_eq!(bytes("100b"), Some(100));
}

#[test]
fn nonsense_and_out_of_range_sizes_are_refused() {
    for text in [
        "", "0", "0MiB", "65MiB", "1.5", "1.5b", "-1", "1 parsec", "MiB", "1.MiB", "1..5MiB", "1MiB!",
    ] {
        assert_eq!(bytes(text), None, "{text:?} was accepted");
    }
}

#[test]
fn a_toml_integer_is_a_byte_count_in_range() {
    assert_eq!(
        MaxIndexSize::from_toml(&toml::Value::Integer(4096)).map(|s| s.bytes()),
        Some(4096)
    );
    assert!(MaxIndexSize::from_toml(&toml::Value::Integer(0)).is_none());
    assert!(MaxIndexSize::from_toml(&toml::Value::Integer(-5)).is_none());
    assert!(MaxIndexSize::from_toml(&toml::Value::Integer(67_108_865)).is_none());
    assert!(MaxIndexSize::from_toml(&toml::Value::Float(1.5)).is_none());
    assert!(MaxIndexSize::from_toml(&toml::Value::Boolean(true)).is_none());
}

#[test]
fn what_is_typed_is_stored_the_way_it_was_spelled() {
    assert_eq!(
        MaxIndexSize::from_input("2097152").unwrap().to_json(),
        serde_json::Value::from(2_097_152)
    );
    assert_eq!(
        MaxIndexSize::from_input(" 8MiB ").unwrap().to_json(),
        serde_json::Value::from("8MiB")
    );
    assert_eq!(MaxIndexSize::default().bytes(), 1_048_576);
}
