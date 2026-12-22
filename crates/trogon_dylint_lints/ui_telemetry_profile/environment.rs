// edition:2024
fn main() {
    // The telemetry profile does not require the Trogon-specific environment
    // adapter, so this remains available to a workspace with another boundary.
    let _ = std::env::var("APPLICATION_MODE");
}
