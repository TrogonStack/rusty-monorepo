#![allow(unknown_lints, dead_code)]
#![allow(multiple_types_per_file, reason = "each mapping needs its own error type")]

use std::io;

#[derive(Debug, thiserror::Error)]
#[error("read failed")]
struct ReadError {
    source: io::Error,
}

#[derive(Debug, thiserror::Error)]
#[error("write failed")]
struct WriteError(#[source] io::Error);

#[derive(Debug, thiserror::Error)]
#[error("decode failed")]
struct DecodeError(#[from] io::Error);

async fn read(input: io::Result<()>) -> Result<(), ReadError> {
    input.map_err(|source| ReadError { source })?;
    Ok(())
}

fn write(input: io::Result<()>) -> Result<(), WriteError> {
    input.map_err(WriteError)?;
    Ok(())
}

fn decode(input: io::Result<()>) -> Result<(), DecodeError> {
    input.map_err(|err| DecodeError(err))?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
#[error("read failed: {0}")]
struct DisplayError(io::Error);

fn display_only(input: io::Result<()>) -> Result<(), DisplayError> {
    input.map_err(DisplayError)?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
#[error("optional cause")]
struct OptionalError(#[source] Option<io::Error>);

fn optional(input: Result<(), Option<io::Error>>) -> Result<(), OptionalError> {
    input.map_err(OptionalError)?;
    Ok(())
}

fn counted(input: io::Result<()>, failures: &mut usize) -> Result<(), ReadError> {
    input.map_err(|source| {
        *failures += 1;
        ReadError { source }
    })?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
#[error("sanitized")]
struct SanitizedError(#[source] io::Error);

impl From<io::Error> for SanitizedError {
    fn from(error: io::Error) -> Self {
        Self(error.kind().into())
    }
}

// Using `?` alone would discard the original message.
fn unsanitized(input: io::Result<()>) -> Result<(), SanitizedError> {
    input.map_err(SanitizedError)?;
    Ok(())
}

fn main() {}
