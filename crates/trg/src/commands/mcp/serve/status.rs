use serde::Serialize;

use super::constants::HEALTH_TIMEOUT;
use crate::config::LoopbackAddr;
use crate::exit_code::ExitCode;
use crate::output::{print_json, OutputFormat};

/// What `/-/readiness?verbose` said: ready or not, and each check behind it.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Report {
    ready: bool,
    checks: Vec<Check>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Check {
    name: String,
    pass: bool,
}

impl Report {
    /// Reads the verbose body: one `name pass|fail` line per check. Lines in
    /// any other shape are skipped rather than guessed at, and a body with no
    /// check at all is not the gateway's, whatever its status.
    fn parse(ready: bool, body: &str) -> Option<Self> {
        let checks = body
            .lines()
            .filter_map(|line| {
                let (name, verdict) = line.trim().rsplit_once(' ')?;
                let pass = match verdict {
                    "pass" => true,
                    "fail" => false,
                    _ => return None,
                };
                Some(Check {
                    name: name.trim().to_owned(),
                    pass,
                })
            })
            .collect::<Vec<_>>();
        (!checks.is_empty()).then_some(Self { ready, checks })
    }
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
        Ok(readiness) => {
            let code = if readiness.ready {
                ExitCode::Success
            } else {
                ExitCode::Failed
            };
            if format.is_json() {
                return print_json(&readiness, code);
            }
            let state = if readiness.ready { "ready" } else { "not ready" };
            println!("{state} on {listen}");
            for check in &readiness.checks {
                println!("{}\t{}", check.name, if check.pass { "pass" } else { "fail" });
            }
            code
        }
        Err(error) => {
            eprintln!("not running on {listen}: {error}");
            ExitCode::Failed
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum FetchError {
    #[error(transparent)]
    Http(#[from] reqwest::Error),
    #[error("the answer to /-/readiness?verbose is not the gateway's")]
    Unrecognized,
}

async fn fetch(listen: LoopbackAddr) -> Result<Report, FetchError> {
    let response = reqwest::Client::builder()
        .timeout(HEALTH_TIMEOUT)
        .build()?
        .get(format!("http://{listen}/-/readiness?verbose"))
        .send()
        .await?;
    let ready = response.status().is_success();
    let body = response.text().await?;
    Report::parse(ready, &body).ok_or(FetchError::Unrecognized)
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
