#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A live JSON-RPC-over-stdio session with a real MCP server, opened only after
/// `real_mcp_server::admit_real_server` has let the command through.
///
/// This holds a process that was admitted specifically because it runs as the operator,
/// outside anything a run confines. Many real MCP servers are started through a wrapper
/// (`npx`, `uvx`, a shell script) that forks the actual server as a grandchild, so the
/// session leads its own process group and signals the whole group rather than just the
/// wrapper's pid; `Drop` is the backstop that tears the group down on every path that ends
/// the session without a clean `finish`, so a failed or timed-out recording cannot leave
/// that process, or anything it forked, running behind `trg`.
pub struct RealMcpServerSession {
    pub(super) child: Child,
    pub(super) group: ProcessGroupGuard,
    pub(super) stdin: Option<ChildStdin>,
    pub(super) responses: mpsc::Receiver<String>,
    pub(super) command_label: String,
    pub(super) next_id: i64,
    pub(super) process: CliSpan,
    pub(super) content: ContentCapture,
}

impl Drop for RealMcpServerSession {
    fn drop(&mut self) {
        self.group.terminate();
        let _ = self.child.wait();
    }
}

impl RealMcpServerSession {
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            debug_remnants,
            reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
        )
    )]
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            unbounded_channel,
            reason = "Stdout must drain independently of synchronous stdin writes and graceful shutdown; blocking this reader can deadlock full-duplex server pipes."
        )
    )]
    pub fn spawn(command: &RealServerCommand) -> Result<Self, RecordingError> {
        let command_label = command.to_string();
        let mut cmd = Command::new(command.program());
        cmd.args(command.args())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        group::lead_own_group(&mut cmd);
        let process = CliSpan::start(command.program());
        process.inject(&mut cmd);
        let mut child = cmd.spawn().map_err(|source| {
            process.spawn_failed();
            RecordingError::Spawn {
                command: command_label.clone(),
                source,
            }
        })?;
        process.spawned(child.id());
        let group = ProcessGroupGuard::led_by(&child);

        let stdin = child.stdin.take().expect("spawned with a piped stdin");
        let stdout = child.stdout.take().expect("spawned with a piped stdout");
        let stderr = child.stderr.take().expect("spawned with a piped stderr");

        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(line) => {
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        let stderr_label = command_label.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                eprintln!("record-mcp: {stderr_label}: {line}");
            }
        });

        Ok(Self {
            child,
            group,
            stdin: Some(stdin),
            responses: rx,
            command_label,
            next_id: 1,
            process,
            content: ContentCapture::from_env(),
        })
    }

    /// The `initialize` / `notifications/initialized` handshake every MCP session opens
    /// with, mirroring the shape `mock_server.rs` answers on the other end of this same
    /// exchange.
    pub fn initialize(&mut self, timeout: Duration) -> Result<(), RecordingError> {
        let id = self.reserve_id();
        let span = McpRequestSpan::start(self.process.span(), &McpRequest::Initialize, id, self.content);
        let result = span.span().clone().in_scope(|| self.handshake(id, timeout));
        span.finish_with(&result);
        result
    }

    pub(super) fn handshake(&mut self, id: i64, timeout: Duration) -> Result<(), RecordingError> {
        let request = RpcRequest {
            jsonrpc: "2.0",
            id,
            method: "initialize",
            params: InitializeParams {
                protocol_version: PROTOCOL_VERSION,
                capabilities: BTreeMap::new(),
                client_info: ClientInfo {
                    name: "trg-record-mcp",
                    version: env!("CARGO_PKG_VERSION"),
                },
            },
        };
        self.send(&request)?;
        self.await_response(id, "initialize", timeout)?;

        let notification = InitializedNotification {
            jsonrpc: "2.0",
            method: "notifications/initialized",
        };
        self.send(&notification)?;
        Ok(())
    }

    pub fn call_tool(
        &mut self,
        tool: &ToolName,
        input: &Value,
        timeout: Duration,
    ) -> Result<RecordedToolAnswer, RecordingError> {
        let id = self.reserve_id();
        let span = McpRequestSpan::start(
            self.process.span(),
            &McpRequest::ToolCall { tool, input },
            id,
            self.content,
        );
        let request = RpcRequest {
            jsonrpc: "2.0",
            id,
            method: "tools/call",
            params: ToolCallParams {
                name: tool.as_str(),
                arguments: input,
            },
        };
        let result = span.span().clone().in_scope(|| {
            self.send(&request)?;
            self.await_response(id, "tools/call", timeout)
        });
        match result {
            Ok(result) => {
                let answer = RecordedToolAnswer::from_result(&result);
                span.answered(&answer);
                Ok(answer)
            }
            Err(error) => {
                span.failed(&error);
                Err(error)
            }
        }
    }

    /// Close stdin and wait for the server to exit on its own, killing it if it overstays
    /// `timeout`. Mirrors the poll-and-kill idiom `runner::capture_subprocess` uses for its
    /// one-shot subprocesses, adapted here for a session that has already had its back and
    /// forth rather than a single run to completion.
    pub fn finish(mut self, timeout: Duration) -> Result<(), RecordingError> {
        let span = tracing::info_span!(parent: self.process.span(), "finish", "otel.status_code" = Empty, { ERROR_TYPE } = Empty);
        let _entered = span.enter();
        drop(self.stdin.take());
        let deadline = Instant::now() + timeout;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    self.process.exited(&status);
                    self.group.stop_leftovers();
                    return Ok(());
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        self.process.failed(TIMEOUT_KILLED);
                        self.group.terminate();
                        let _ = self.child.kill();
                        let _ = self.child.wait();
                        return Ok(());
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Err(source) => {
                    let error = RecordingError::Wait {
                        command: self.command_label.clone(),
                        source,
                    };
                    record_error(&span, &error.error_type());
                    self.process.failed(&error.error_type());
                    return Err(error);
                }
            }
        }
    }

    pub(super) fn reserve_id(&mut self) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub(super) fn send(&mut self, value: &impl Serialize) -> Result<(), RecordingError> {
        let mut line = serde_json::to_string(value).expect("a json-rpc envelope always serializes");
        line.push('\n');
        // `stdin` is only ever taken by `finish`, which consumes the session; nothing after
        // that can reach `send` again.
        let stdin = self.stdin.as_mut().expect("session stdin taken before finish");
        stdin
            .write_all(line.as_bytes())
            .map_err(|source| RecordingError::Write {
                command: self.command_label.clone(),
                source,
            })
    }

    /// Answer a request the server sent us mid-session, so it is never left waiting on one:
    /// `ping` is the one method every MCP client is expected to answer regardless of the
    /// capabilities it declared, and anything else is refused with the standard JSON-RPC
    /// "method not found" so the server's own wait ends rather than hangs.
    pub(super) fn answer_server_request(
        &mut self,
        server_method: &str,
        request_id: Value,
    ) -> Result<(), RecordingError> {
        if server_method == "ping" {
            self.send(&RpcSuccess {
                jsonrpc: "2.0",
                id: request_id,
                result: BTreeMap::new(),
            })
        } else {
            self.send(&RpcError {
                jsonrpc: "2.0",
                id: request_id,
                error: RpcErrorDetails {
                    code: -32601,
                    message: "method not found",
                },
            })
        }
    }

    pub(super) fn await_response(&mut self, id: i64, method: &str, timeout: Duration) -> Result<Value, RecordingError> {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(RecordingError::Timeout {
                    command: self.command_label.clone(),
                    method: method.to_string(),
                    timeout_secs: timeout.as_secs(),
                });
            }
            let line = match self.responses.recv_timeout(remaining) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(RecordingError::Timeout {
                        command: self.command_label.clone(),
                        method: method.to_string(),
                        timeout_secs: timeout.as_secs(),
                    })
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(RecordingError::ServerExited {
                        command: self.command_label.clone(),
                        method: method.to_string(),
                    })
                }
            };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let value: Value = match serde_json::from_str(trimmed) {
                Ok(value) => value,
                Err(_) => continue,
            };
            // The client and server id spaces are independent: a server-to-client request
            // can carry the same id we happen to be waiting on, so a message is a response
            // to it only by having no `method`, never by id alone.
            if let Some(server_method) = value.get("method").and_then(Value::as_str) {
                if let Some(request_id) = value.get("id") {
                    self.answer_server_request(server_method, request_id.clone())?;
                }
                continue;
            }
            if value.get("id").and_then(Value::as_i64) != Some(id) {
                continue;
            }
            if let Some(error) = value.get("error") {
                return Err(RecordingError::ServerError {
                    command: self.command_label.clone(),
                    method: method.to_string(),
                    code: error.get("code").and_then(Value::as_i64).unwrap_or_default(),
                    message: error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                });
            }
            return Ok(value.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}
