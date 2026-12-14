#[cfg(feature = "server")]
use std::io::Write;

#[cfg(feature = "server")]
use protox::prost::Message;

#[cfg(feature = "server")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    writeln!(std::io::stdout(), "cargo:rerun-if-changed=identity.proto")?;
    let files = ["identity.proto"];
    let schema = protox::compile(files, ["."])?;
    let mut descriptors = tempfile::NamedTempFile::new()?;
    descriptors.write_all(&schema.encode_to_vec())?;
    connectrpc_build::Config::new()
        .files(&files)
        .descriptor_set(descriptors.path())
        .emit_rerun_directives(false)
        .include_file("_connectrpc.rs")
        .compile()?;
    Ok(())
}

#[cfg(not(feature = "server"))]
fn main() {}
