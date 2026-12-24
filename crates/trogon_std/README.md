# trogon-std

Small, dependency-free standard abstractions shared by Trogon Rust crates.

## Environment access

Use `ReadEnv` for code that reads environment values. Generic implementations are statically dispatched, so production code does not pay for a trait-object lookup.

```rust
use trogon_std::env::{ReadEnv, SystemEnv};

fn read_endpoint(env: &impl ReadEnv) -> Option<String> {
    env.var("NATS_URL").ok()
}

let env = SystemEnv;
let _endpoint = read_endpoint(&env);
```

Enable `test-support` for `InMemoryEnv` in isolated tests.
