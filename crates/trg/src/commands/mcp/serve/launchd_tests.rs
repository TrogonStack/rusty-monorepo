use super::*;

fn render(listen: Option<LoopbackAddr>, environment: &[(String, String)]) -> String {
    plist(&Agent {
        executable: Path::new("/opt/trg & co/bin/trg"),
        config: Path::new("/home/me/.config/trg/config.toml"),
        listen,
        stdout: Path::new("/logs/out.log"),
        stderr: Path::new("/logs/err.log"),
        environment,
    })
}

#[test]
fn the_agent_restarts_itself_and_starts_at_login() {
    let text = render(None, &[]);
    assert!(text.contains("<key>KeepAlive</key>\n  <true/>"), "{text}");
    assert!(text.contains("<key>RunAtLoad</key>\n  <true/>"), "{text}");
    assert!(text.contains(LAUNCHD_LABEL), "{text}");
}

#[test]
fn the_binary_and_config_are_absolute_and_escaped() {
    let text = render(None, &[]);
    assert!(text.contains("<string>/opt/trg &amp; co/bin/trg</string>"), "{text}");
    let order = ["--config", "/home/me/.config/trg/config.toml", "mcp", "serve"];
    let mut at = 0;
    for argument in order {
        at += text[at..]
            .find(argument)
            .unwrap_or_else(|| panic!("{argument} in order: {text}"));
    }
    assert!(!text.contains("--listen"), "{text}");
}

#[test]
fn a_listen_override_and_telemetry_environment_are_carried() {
    let listen: LoopbackAddr = "127.0.0.1:9000".parse().expect("loopback");
    let text = render(
        Some(listen),
        &[("OTEL_EXPORTER_OTLP_ENDPOINT".into(), "http://127.0.0.1:4318".into())],
    );
    assert!(text.contains("<string>--listen</string>"), "{text}");
    assert!(text.contains("<string>127.0.0.1:9000</string>"), "{text}");
    assert!(text.contains("<key>OTEL_EXPORTER_OTLP_ENDPOINT</key>"), "{text}");
}

#[test]
fn logs_go_where_the_operator_can_find_them() {
    let text = render(None, &[]);
    assert!(
        text.contains("<key>StandardOutPath</key>\n  <string>/logs/out.log</string>"),
        "{text}"
    );
    assert!(
        text.contains("<key>StandardErrorPath</key>\n  <string>/logs/err.log</string>"),
        "{text}"
    );
}

#[test]
fn a_job_that_was_not_loaded_is_not_a_failure_to_unload() {
    assert!(is_not_loaded("Boot-out failed: 3: No such process"));
    assert!(is_not_loaded(
        "Could not find service \"com.trogonstack.trg.mcp-serve\" in domain for user gui: 501"
    ));
    assert!(!is_not_loaded("Boot-out failed: 5: Input/output error"));
}

#[test]
fn only_path_and_telemetry_settings_are_inherited() {
    let vars = [
        ("PATH", "/opt/bin"),
        ("OTEL_X", "1"),
        ("HOME", "/h"),
        ("TRG_GATEWAY_TOKEN", "t"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b.to_string()));
    let names: Vec<_> = inherited(vars).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["PATH", "OTEL_X"]);
}

#[test]
fn the_plist_is_readable_by_its_owner_only_even_when_it_already_existed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("agent.plist");
    std::fs::write(&path, "old").expect("seed");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("loosen");

    write_private(&path, "new").expect("write");

    assert_eq!(std::fs::read_to_string(&path).expect("read"), "new");
    assert_eq!(
        std::fs::metadata(&path).expect("meta").permissions().mode() & 0o777,
        0o600
    );
    let fresh = dir.path().join("fresh.plist");
    write_private(&fresh, "x").expect("write");
    assert_eq!(
        std::fs::metadata(&fresh).expect("meta").permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn a_failed_plist_write_keeps_the_previous_agent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("agent.plist");
    std::fs::write(&path, "old").expect("seed");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o500)).expect("lock the directory");

    let result = write_private(&path, "new");

    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).expect("unlock the directory");
    assert!(result.is_err());
    assert_eq!(std::fs::read_to_string(&path).expect("read"), "old");
}

#[test]
fn a_successful_plist_write_leaves_only_the_plist() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("agent.plist");

    write_private(&path, "new").expect("write");

    let entries: Vec<_> = std::fs::read_dir(dir.path())
        .expect("list")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert_eq!(entries, ["agent.plist"]);
}

#[test]
fn a_link_at_the_plist_path_is_replaced_not_followed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("elsewhere");
    std::fs::write(&target, "untouched").expect("seed");
    let path = dir.path().join("agent.plist");
    std::os::unix::fs::symlink(&target, &path).expect("link");

    write_private(&path, "new").expect("write");

    assert_eq!(std::fs::read_to_string(&target).expect("read"), "untouched");
    assert!(!std::fs::symlink_metadata(&path).expect("meta").file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(&path).expect("read"), "new");
}
