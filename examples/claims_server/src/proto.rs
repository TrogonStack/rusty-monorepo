#![cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        constant_outside_constants_module,
        doc_hidden_access,
        reason = "ConnectRPC generates method constants beside the service and calls its dedicated codegen APIs"
    )
)]

connectrpc::include_generated!();
