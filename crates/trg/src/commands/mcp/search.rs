use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use clap::Args;
use futures_util::{stream, StreamExt};
use rmcp::model::{JsonObject, Tool};
use serde::Serialize;

use super::client::connect;
use crate::config;
use crate::exit_code::ExitCode;
use crate::output::{print_json, OutputFormat};
use crate::wiring::wire_server;

const MAX_CONCURRENT_SERVERS: usize = 8;
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Args, Debug, Clone)]
pub struct SearchArgs {
    /// Case-insensitive substring of a tool name or description.
    pub query: String,
    /// Include each matching tool's JSON input schema.
    #[arg(long)]
    pub input_schema: bool,
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub output_format: OutputFormat,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Match {
    server: String,
    name: Cow<'static, str>,
    description: Option<Cow<'static, str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    input_schema: Option<Arc<JsonObject>>,
}

impl SearchArgs {
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            debug_remnants,
            reason = "search writes the result to stdout and per-server failures to stderr"
        )
    )]
    pub async fn run(&self, config_path: &Path) -> ExitCode {
        let servers = match config::pending_mcp_servers(config_path) {
            Ok(servers) => servers,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::Failed;
            }
        };
        let query = self.query.to_lowercase();
        let mut matches = Vec::new();
        let mut status = ExitCode::Success;
        let mut inventory = stream::iter(servers)
            .map(|(name, pending)| async move {
                let result = tokio::time::timeout(DISCOVERY_TIMEOUT, discover(&name, pending))
                    .await
                    .map_err(|_| "discovery timed out".to_owned())
                    .and_then(|result| result);
                (name, result)
            })
            .buffer_unordered(MAX_CONCURRENT_SERVERS);
        while let Some((server, result)) = inventory.next().await {
            match result {
                Ok(tools) => matches.extend(
                    tools
                        .into_iter()
                        .filter(|tool| {
                            tool.name.to_lowercase().contains(&query)
                                || tool
                                    .description
                                    .as_deref()
                                    .is_some_and(|d| d.to_lowercase().contains(&query))
                        })
                        .map(|tool| Match {
                            server: server.clone(),
                            name: tool.name,
                            description: tool.description,
                            input_schema: self.input_schema.then_some(tool.input_schema),
                        }),
                ),
                Err(error) => {
                    eprintln!("{server}: {error}");
                    status = ExitCode::Failed;
                }
            }
        }
        matches.sort_by(|a, b| (&a.server, &a.name).cmp(&(&b.server, &b.name)));
        if self.output_format.is_json() {
            return print_json(&matches, status);
        }
        for row in matches {
            println!(
                "{}\t{}\t{}",
                row.server,
                row.name,
                row.description.as_deref().unwrap_or_default()
            );
            if let Some(schema) = row.input_schema {
                println!("{}", serde_json::Value::Object((*schema).clone()));
            }
        }
        status
    }
}

async fn discover(name: &str, pending: Result<config::PendingMcp, config::ConfigError>) -> Result<Vec<Tool>, String> {
    let ctx = wire_server(name.to_owned(), pending.map_err(|e| e.to_string())?, true)
        .await
        .map_err(|e| e.to_string())?;
    let mut client = connect(&ctx).await.map_err(|e| e.to_string())?;
    let tools = if client.peer_info().is_some_and(|info| info.capabilities.tools.is_some()) {
        client.list_all_tools().await.map_err(|e| e.to_string())
    } else {
        Ok(Vec::new())
    };
    let _ = client.close().await;
    tools
}
