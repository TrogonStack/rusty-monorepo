use std::fs;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use assert_cmd::Command;
use serde_json::{json, Value};
use tiny_http::{Header, Method, Response, Server};

// The versions mcp.datadoghq.com accepts on `initialize` as of December 2026.
// It answers any other version with -32022 instead of negotiating down.
const SUPPORTED_PROTOCOL_VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

struct Endpoint {
    address: String,
    server: std::sync::Arc<Server>,
    worker: Option<JoinHandle<()>>,
}

impl Endpoint {
    fn start() -> Self {
        let server = std::sync::Arc::new(Server::http("127.0.0.1:0").expect("bind fixture"));
        let address = format!("http://{}/mcp", server.server_addr());
        let worker = thread::spawn({
            let server = server.clone();
            move || {
                while let Ok(mut request) = server.recv() {
                    if request.url() == "/mcp/offline" {
                        request.respond(Response::empty(503)).expect("answer offline");
                        continue;
                    }
                    if *request.method() != Method::Post {
                        request.respond(Response::empty(405)).expect("answer non-POST");
                        continue;
                    }
                    let rpc: Value = serde_json::from_reader(request.as_reader()).expect("JSON-RPC body");
                    let Some(id) = rpc.get("id") else {
                        request.respond(Response::empty(202)).expect("notification");
                        continue;
                    };
                    let requested = &rpc["params"]["protocolVersion"];
                    if rpc["method"] == "initialize"
                        && !SUPPORTED_PROTOCOL_VERSIONS.iter().any(|version| requested == version)
                    {
                        let reply = json!({"jsonrpc":"2.0","id":id,"error":{
                            "code": -32022,
                            "message": "unsupported protocol version",
                            "data": {"requested": requested, "supported": SUPPORTED_PROTOCOL_VERSIONS}
                        }});
                        request
                            .respond(
                                Response::from_string(reply.to_string()).with_header(
                                    Header::from_bytes("Content-Type", "application/json").expect("header"),
                                ),
                            )
                            .expect("fixture rejection");
                        continue;
                    }
                    let result = match rpc["method"].as_str() {
                        Some("initialize") => json!({
                            "protocolVersion": rpc["params"]["protocolVersion"],
                            "serverInfo": {"name":"fixture","version":"1"},
                            "capabilities": {"tools":{}}
                        }),
                        Some("tools/list") if rpc["params"]["cursor"] == "more" => json!({"tools":[
                            {"name":"echo","description":"Find a greeting","inputSchema":{"type":"object"}}
                        ]}),
                        Some("tools/list") => json!({"nextCursor":"more","tools":[
                            {"name":"unrelated","inputSchema":{"type":"object"}}
                        ]}),
                        Some("tools/call") => {
                            assert!(
                                request
                                    .headers()
                                    .iter()
                                    .any(|header| header.field.equiv("Authorization")
                                        && header.value.as_str() == "fixture"),
                                "use the configured header"
                            );
                            match rpc["params"]["name"].as_str() {
                                Some("echo") => json!({"content": [], "structuredContent": rpc["params"]["arguments"]}),
                                Some("refuse") => {
                                    json!({"content":[{"type":"text","text":"rejected"}], "isError": true})
                                }
                                other => panic!("unexpected tool {other:?}"),
                            }
                        }
                        other => panic!("unexpected method {other:?}"),
                    };
                    let reply = json!({"jsonrpc":"2.0","id":id,"result":result});
                    request
                        .respond(
                            Response::from_string(reply.to_string())
                                .with_header(Header::from_bytes("Content-Type", "application/json").expect("header")),
                        )
                        .expect("fixture reply");
                }
            }
        });
        Self {
            address,
            server,
            worker: Some(worker),
        }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.server.unblock();
        self.worker.take().expect("worker").join().expect("fixture");
    }
}

fn server_entry(name: &str, url: &str) -> String {
    format!("[mcp.servers.{name}]\nurl = {url:?}\n[mcp.servers.{name}.headers]\nAuthorization = \"fixture\"\n")
}

fn trg(config: &tempfile::NamedTempFile) -> Command {
    let mut cmd = Command::cargo_bin("trg").expect("trg binary");
    cmd.arg("--config").arg(config.path());
    cmd.timeout(Duration::from_secs(15));
    cmd
}

#[test]
fn search_keeps_paginated_matches_when_a_configured_server_is_unavailable() {
    let first = Endpoint::start();
    let second = Endpoint::start();
    let config = tempfile::NamedTempFile::new().expect("temp config");
    fs::write(
        config.path(),
        [
            server_entry("a", &first.address),
            server_entry("b", &second.address),
            server_entry("offline", &format!("{}/offline", first.address)),
        ]
        .concat(),
    )
    .expect("fixture configuration");

    let out = trg(&config)
        .args([
            "mcp",
            "search",
            "--query",
            "Greet",
            "--input-schema",
            "--output-format",
            "json",
        ])
        .output()
        .expect("run search");
    assert_eq!(
        out.status.code(),
        Some(1),
        "partial inventory: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows: Value = serde_json::from_slice(&out.stdout).expect("search rows");
    assert_eq!(
        rows,
        json!([
            {"server":"a","name":"echo","description":"Find a greeting","inputSchema":{"type":"object"}},
            {"server":"b","name":"echo","description":"Find a greeting","inputSchema":{"type":"object"}}
        ])
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("offline"),
        "name the incomplete server"
    );
}

#[test]
fn search_requires_a_named_query_before_loading_servers() {
    let config = tempfile::NamedTempFile::new().expect("temp config");
    fs::write(config.path(), "[").expect("write invalid config");
    for args in [vec![], vec!["weather"]] {
        let output = trg(&config)
            .args(["mcp", "search"])
            .args(args)
            .output()
            .expect("run search");
        assert_eq!(output.status.code(), Some(2), "expected argument parsing to fail");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("--query"),
            "show the required query option"
        );
        assert!(output.stdout.is_empty(), "rejected searches produce no matches");
    }
}

#[test]
fn search_with_an_explicit_empty_query_lists_all_tools() {
    let endpoint = Endpoint::start();
    let config = tempfile::NamedTempFile::new().expect("temp config");
    fs::write(config.path(), server_entry("local", &endpoint.address)).expect("fixture config");
    let output = trg(&config)
        .args(["mcp", "search", "--query", "", "--output-format", "json"])
        .output()
        .expect("run search");
    assert!(
        output.status.success(),
        "empty query should list every tool: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let rows: Value = serde_json::from_slice(&output.stdout).expect("search rows");
    assert_eq!(
        rows,
        json!([
            {"server":"local","name":"echo","description":"Find a greeting"},
            {"server":"local","name":"unrelated","description":null}
        ])
    );
}

#[test]
fn call_preserves_structured_output_and_tool_errors_for_pipelines() {
    let endpoint = Endpoint::start();
    let config = tempfile::NamedTempFile::new().expect("temp config");
    fs::write(config.path(), server_entry("local", &endpoint.address)).expect("fixture config");
    let arguments = json!({"nested": [42, "a\nb"]});
    let result = trg(&config)
        .args(["mcp", "call", "--server", "local", "--tool", "echo"])
        .write_stdin(arguments.to_string())
        .output()
        .expect("run call");
    assert!(
        result.status.success(),
        "call failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let document: Value = serde_json::from_slice(&result.stdout).expect("one JSON result");
    assert_eq!(document["structuredContent"], arguments);

    let refused = trg(&config)
        .args(["mcp", "call", "--server", "local", "--tool", "refuse"])
        .write_stdin("{}")
        .output()
        .expect("refused call");
    assert_eq!(refused.status.code(), Some(1));
    let document: Value = serde_json::from_slice(&refused.stdout).expect("tool error is still an MCP result");
    assert_eq!(document["isError"], true);
    assert_eq!(document["content"][0]["text"], "rejected");

    for invalid in ["", "[]", "{} {}", "{"] {
        let result = trg(&config)
            .args(["mcp", "call", "--server", "local", "--tool", "echo"])
            .write_stdin(invalid)
            .output()
            .expect("invalid call");
        assert_eq!(result.status.code(), Some(1), "invalid input {invalid:?}");
        assert!(result.stdout.is_empty(), "invalid calls produce no tool result");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("JSON object"),
            "expected an input diagnostic"
        );
    }
}

#[test]
fn failed_discovery_and_calls_do_not_echo_the_configured_endpoint() {
    let unused = std::net::TcpListener::bind("127.0.0.1:0").expect("reserve endpoint");
    let address = format!(
        "http://{}/private-endpoint-marker?routing=private-endpoint-marker",
        unused.local_addr().expect("address")
    );
    drop(unused);
    for (name, config_text) in [
        ("oauth", format!("[mcp.servers.oauth]\nurl = {address:?}\n")),
        ("static", server_entry("static", &address)),
    ] {
        let config = tempfile::NamedTempFile::new().expect("config");
        fs::write(config.path(), config_text).expect("fixture configuration");
        for args in [
            vec!["mcp", "search", "--query", "anything"],
            vec!["mcp", "call", "--server", name, "--tool", "echo"],
        ] {
            let output = trg(&config).args(args).write_stdin("{}").output().expect("run CLI");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1));
            assert!(stderr.contains(name), "identify the failed server");
            assert!(
                !stderr.contains("private-endpoint-marker"),
                "keep connection URLs and query parameters out of diagnostics"
            );
        }
    }
}

#[test]
fn call_requires_a_named_tool() {
    let config = tempfile::NamedTempFile::new().expect("temp config");
    for args in [vec!["--server", "local"], vec!["--server", "local", "echo"]] {
        let output = trg(&config)
            .args(["mcp", "call"])
            .args(args)
            .write_stdin("{}")
            .output()
            .expect("run CLI");
        assert_eq!(
            output.status.code(),
            Some(2),
            "invalid invocation must fail argument parsing"
        );
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("--tool"),
            "show the required tool option"
        );
        assert!(output.stdout.is_empty(), "rejected calls produce no tool result");
    }
}
