// edition:2024
#![deny(unfulfilled_lint_expectations)]

pub enum Status { Ready }

#[expect(multiple_types_per_file, reason = "portable adoption retains the type layout rule")]
pub struct Job;

#[expect(unbounded_channel, reason = "portable adoption retains generic backpressure policy")]
fn main() {
    let _ = std::sync::mpsc::channel::<()>();
}
