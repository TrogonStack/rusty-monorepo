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
