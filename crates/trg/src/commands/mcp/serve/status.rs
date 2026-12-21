use serde::{Deserialize, Serialize};

use super::constants::HEALTH_TIMEOUT;
use crate::config::LoopbackAddr;
use crate::exit_code::ExitCode;
use crate::output::{print_json, OutputFormat};

#[derive(Deserialize, Serialize)]
struct Health {
    servers: Vec<HealthServer>,
}

#[derive(Deserialize, Serialize)]
struct HealthServer {
    name: String,
    resolved: bool,
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "status renders the daemon's state on the operator's terminal; tracing must not replace that output"
    )
)]
pub(super) async fn status(listen: LoopbackAddr, format: OutputFormat) -> ExitCode {
    match fetch(listen).await {
        Ok(health) if format.is_json() => print_json(&health, ExitCode::Success),
        Ok(health) => {
            println!("running on {listen}");
            for server in health.servers {
                let state = if server.resolved { "resolved" } else { "not used yet" };
                println!("{}\t{state}", server.name);
            }
            ExitCode::Success
        }
        Err(error) => {
            eprintln!("not running on {listen}: {error}");
            ExitCode::Failed
        }
    }
}

async fn fetch(listen: LoopbackAddr) -> Result<Health, reqwest::Error> {
    reqwest::Client::builder()
        .timeout(HEALTH_TIMEOUT)
        .build()?
        .get(format!("http://{listen}/healthz"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
}
