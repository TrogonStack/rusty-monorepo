//! Reading the usage block a harness writes when a run ends.
//!
//! Three harnesses spell the same four counts three different ways, and any of them can
//! write a value that is not a count at all. Asking for a field with a chain of `and_then`
//! answered `None` to three different questions at once: the harness sent no usage block,
//! the block did not carry this field, or the field carried something no reader can add
//! up. Only the last is a harness that garbled its own accounting, and reporting it as an
//! absent count told every reader downstream that the run was simply never priced, so a
//! token average, a benchmark delta, and a cost ceiling each quietly dropped a run whose
//! numbers the harness had in fact sent.
//!
//! A garbled field is therefore carried out of the parse as a finding rather than folded
//! into the counts, and the run that carries it says so in its own warnings.

mod constants;
use constants::FOUND_VALUE_LIMIT;
use serde_json::Value;

use super::Runner;
use crate::agentskills::report::CacheTokens;

/// How one harness spells the four counts every harness reports.
///
/// Declared per runner next to the parse that uses it so the three spellings stay three
/// pieces of data rather than three copies of the same reading code, which is how the
/// harnesses drifted apart on what an unreadable value means in the first place.
pub struct UsageFieldNames {
    pub input: &'static str,
    pub output: &'static str,
    pub cache_read: &'static str,
    pub cache_write: &'static str,
}

#[path = "usage_types/__type_1_unreadableusagefield.rs"]
mod __type_1_unreadableusagefield;
pub use self::__type_1_unreadableusagefield::UnreadableUsageField;

fn describe(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(flag) => format!("the boolean {flag}"),
        Value::Number(number) => format!("the number {number}"),
        Value::String(text) => {
            if text.chars().count() > FOUND_VALUE_LIMIT {
                let head: String = text.chars().take(FOUND_VALUE_LIMIT).collect();
                format!("the string {head:?} (truncated)")
            } else {
                format!("the string {text:?}")
            }
        }
        Value::Array(_) => "an array".to_string(),
        Value::Object(_) => "an object".to_string(),
    }
}

#[path = "usage_types/__type_2_harnesstokenusage.rs"]
mod __type_2_harnesstokenusage;
pub use self::__type_2_harnesstokenusage::HarnessTokenUsage;

#[path = "usage_types/__type_3_summedcount.rs"]
mod __type_3_summedcount;
pub use self::__type_3_summedcount::SummedCount;

fn read_count(
    block: Option<&Value>,
    harness: Runner,
    field: &'static str,
    unreadable: &mut Vec<UnreadableUsageField>,
) -> Option<u64> {
    let value = block.and_then(|block| block.get(field))?;
    match value.as_u64() {
        Some(count) => Some(count),
        None => {
            unreadable.push(UnreadableUsageField {
                harness,
                field,
                found: describe(value),
            });
            None
        }
    }
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
