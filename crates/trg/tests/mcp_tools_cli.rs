use std::fs;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use assert_cmd::Command;
use serde_json::{json, Value};
use tiny_http::{Header, Method, Response, Server};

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
        .args(["mcp", "search", "Greet", "--input-schema", "--output-format", "json"])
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
