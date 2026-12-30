use std::fmt::Display;

use crate::agentskills::settings::warning::ConfigWarning;
use crate::exit_code::ExitCode;

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
pub fn out(text: impl Display) {
    println!("{text}");
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
pub fn err(text: impl Display) {
    eprintln!("{text}");
}

pub fn failure(message: impl Display, fix: Option<String>) -> ExitCode {
    err(format!("error: {message}"));
    if let Some(fix) = fix {
        err(format!("  fix: {fix}"));
    }
    ExitCode::Failed
}

pub fn warnings(found: &[ConfigWarning]) {
    for warning in found {
        err(format!("warning: {warning}"));
        if let Some(fix) = warning.fix() {
            err(format!("  fix: {fix}"));
        }
    }
}
