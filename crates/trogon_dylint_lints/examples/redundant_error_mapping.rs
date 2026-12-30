#![allow(unknown_lints, unused, dead_code)]
#![allow(multiple_types_per_file, reason = "the fixture needs one error enum per scenario")]

use std::fmt;
use std::io;
use std::num::ParseIntError;
use std::str::Utf8Error;
use std::string::FromUtf8Error;

#[derive(Debug, thiserror::Error)]
enum LoadError {
    #[error("io")]
    Io(#[source] io::Error),
    #[error("parse")]
    Parse { source: ParseIntError },
    #[error("utf8")]
    Utf8 { error: Utf8Error },
    #[error("string")]
    Text(#[from] FromUtf8Error),
    #[error("format")]
    Format { source: fmt::Error, path: String },
}

fn read() -> Result<(), io::Error> {
    Ok(())
}

fn parse() -> Result<(), ParseIntError> {
    Ok(())
}

fn decode() -> Result<(), Utf8Error> {
    Ok(())
}

fn owned() -> Result<(), FromUtf8Error> {
    Ok(())
}

fn format() -> Result<(), fmt::Error> {
    Ok(())
}

// Path form: fires.
fn path_form() -> Result<(), LoadError> {
    read().map_err(LoadError::Io)?;
    Ok(())
}

// Closure around a tuple variant: fires.
fn closure_tuple_form() -> Result<(), LoadError> {
    read().map_err(|error| LoadError::Io(error))?;
    read().map_err(|error| LoadError::Io(error))?;
    Ok(())
}

// Only the first mapping wraps a source. The other field is display-only.
fn closure_struct_form() -> Result<(), LoadError> {
    parse().map_err(|source| LoadError::Parse { source })?;
    decode().map_err(|error| LoadError::Utf8 { error: error })?;
    Ok(())
}

// Already `#[from]`, so the `map_err` alone is redundant: fires.
fn already_from() -> Result<(), LoadError> {
    owned().map_err(LoadError::Text)?;
    Ok(())
}

impl LoadError {
    // `Self::Variant` is the same mapping: fires.
    fn through_self() -> Result<(), Self> {
        read().map_err(Self::Io)?;
        Ok(())
    }
}

// The target of `?` is the closure's or async block's own error type: fires.
async fn nested_bodies() {
    let closure = || -> Result<(), LoadError> {
        read().map_err(LoadError::Io)?;
        Ok(())
    };
    let block = async {
        read().map_err(LoadError::Io)?;
        Ok::<(), LoadError>(())
    };
}

// A variant with more than one field: no warning.
fn multi_field() -> Result<(), LoadError> {
    format().map_err(|source| LoadError::Format {
        source,
        path: String::new(),
    })?;
    Ok(())
}

// The closure converts or adds context: no warning.
fn adds_context() -> Result<(), LoadError> {
    read().map_err(|error| LoadError::Io(io::Error::other(error)))?;
    format().map_err(|source| LoadError::Format {
        source,
        path: "config".to_owned(),
    })?;
    read().map_err(|error| {
        let kind = error.kind();
        LoadError::Io(io::Error::from(kind))
    })?;
    Ok(())
}

// No `?`, so nothing converts: no warning.
fn tail() -> Result<(), LoadError> {
    read().map_err(LoadError::Io)
}

fn returned() -> Result<(), LoadError> {
    return read().map_err(LoadError::Io);
}

#[derive(Debug, thiserror::Error)]
enum MirrorError {
    #[error("read")]
    TargetRead(#[source] io::Error),
    #[error("write")]
    TargetWrite(#[source] io::Error),
}

// Two variants wrap `io::Error`, so `map_err` carries the meaning: no warning.
fn ambiguous() -> Result<(), MirrorError> {
    read().map_err(MirrorError::TargetRead)?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
enum ContextError {
    #[error("plain")]
    Plain(io::Error),
    #[error("context")]
    Context {
        #[source]
        cause: io::Error,
        path: String,
    },
}

// Another variant already names `io::Error` as its source: no warning.
fn ambiguous_source_field() -> Result<(), ContextError> {
    read().map_err(ContextError::Plain)?;
    Ok(())
}

// The enum is not the error type `?` converts into: no warning.
#[derive(Debug, thiserror::Error)]
enum OuterError {
    #[error(transparent)]
    Load(#[from] LoadError),
}

fn other_target() -> Result<(), OuterError> {
    read().map_err(LoadError::Io)?;
    Ok(())
}

fn boxed_target() -> Result<(), Box<dyn std::error::Error>> {
    read().map_err(LoadError::Io)?;
    Ok(())
}

// A foreign enum cannot take `#[from]`: no warning.
fn foreign() -> Result<(), std::sync::TryLockError<()>> {
    Err::<(), ()>(()).map_err(|()| std::sync::TryLockError::WouldBlock)?;
    Err(std::sync::PoisonError::new(())).map_err(std::sync::TryLockError::Poisoned)?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
enum ManualError {
    #[error("io")]
    Io(#[source] io::Error),
    #[error("other")]
    Other,
}

impl From<io::Error> for ManualError {
    fn from(_: io::Error) -> Self {
        Self::Other
    }
}

// A hand written `From` means something else than the variant: no warning.
fn manual_from() -> Result<(), ManualError> {
    read().map_err(ManualError::Io)?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
enum FieldError {
    #[error("{0}")]
    Message(String),
}

// The wrapped type is not an `Error`, so it cannot take `#[from]`: no warning.
fn not_a_source() -> Result<(), FieldError> {
    Err(String::new()).map_err(FieldError::Message)?;
    Ok(())
}

macro_rules! mapped {
    () => {
        read().map_err(LoadError::Io)?
    };
}

// Macro code: no warning.
fn expanded() -> Result<(), LoadError> {
    mapped!();
    Ok(())
}

#[derive(Debug, thiserror::Error)]
enum TaggedError<T> {
    #[error("io")]
    Io(#[source] io::Error),
    #[error("other")]
    Other,
    #[error("tag")]
    Tag(std::marker::PhantomData<T>),
}

impl From<TaggedError<u8>> for TaggedError<u16> {
    fn from(_: TaggedError<u8>) -> Self {
        Self::Other
    }
}

// `?` converts `TaggedError<u8>` through a hand written `From`: no warning.
fn other_arguments() -> Result<(), TaggedError<u16>> {
    read().map_err(TaggedError::<u8>::Io)?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
enum GenericError<T: std::error::Error + 'static> {
    #[error("io")]
    Io(#[source] io::Error),
    #[error("other")]
    Other(#[from] T),
}

// `#[from]` on `Io` would overlap `From<T>` when `T` is `io::Error`: no warning.
fn generic_enum() -> Result<(), GenericError<fmt::Error>> {
    read().map_err(GenericError::Io)?;
    Ok(())
}

#[derive(Debug)]
enum HandWrittenError {
    Io(io::Error),
}

impl fmt::Display for HandWrittenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("io")
    }
}

#[allow(
    unknown_lints,
    manual_error_impl,
    reason = "the case needs an `Error` without thiserror"
)]
impl std::error::Error for HandWrittenError {}

// Without the thiserror derive there is no `#[from]` to add: no warning.
fn hand_written_error() -> Result<(), HandWrittenError> {
    read().map_err(HandWrittenError::Io)?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
enum OptionalError {
    #[error("raw")]
    Raw(#[source] io::Error),
    #[error("optional")]
    Optional(#[from] Option<io::Error>),
}

// `?` alone would build `Optional(Some(..))`, not `Raw`: no warning.
fn optional_from() -> Result<(), OptionalError> {
    read().map_err(OptionalError::Raw)?;
    Ok(())
}

// `?` already makes this `From` call: fires.
fn repeated_path() -> Result<(), LoadError> {
    owned().map_err(LoadError::from)?;
    owned().map_err(<LoadError as From<_>>::from)?;
    Ok(())
}

struct LoneError;

fn repeated_into() -> Result<(), LoneError> {
    Err(LoneError).map_err(Into::into)?;
    Ok(())
}

fn repeated_closure() -> Result<(), LoadError> {
    owned().map_err(|error| LoadError::from(error))?;
    owned().map_err(|error| -> LoadError { error.into() })?;
    Ok(())
}

// The source already is the target type: fires.
fn identity() -> Result<(), io::Error> {
    read().map_err(io::Error::from)?;
    Ok(())
}

// Neither a local enum nor thiserror is needed: fires.
fn repeated_boxing() -> Result<(), Box<dyn std::error::Error>> {
    read().map_err(Box::<dyn std::error::Error>::from)?;
    Ok(())
}

// `?` boxes after the mapping, so there are two conversions: no warning.
fn two_hops() -> Result<(), Box<LoadError>> {
    owned().map_err(LoadError::from)?;
    Ok(())
}

// The mapper converts into another type than `?` does: no warning.
fn other_type() -> Result<(), OuterError> {
    owned().map_err(LoadError::from)?;
    Ok(())
}

struct Message;

impl From<&str> for Message {
    fn from(_: &str) -> Self {
        Self
    }
}

impl From<&String> for Message {
    fn from(_: &String) -> Self {
        Self
    }
}

// The closure coerces to reach another `From` impl than `?` would: no warning.
fn coerced(text: &String) -> Result<(), Message> {
    Err(text).map_err(|error| <Message as From<&str>>::from(error))?;
    Ok(())
}

// No `?`: no warning.
fn repeated_tail() -> Result<(), LoadError> {
    owned().map_err(LoadError::from)
}

fn produce<E: Default>() -> Result<(), E> {
    Err(E::default())
}

#[derive(Debug, Default, thiserror::Error)]
#[error("default")]
struct DefaultError;

#[derive(Debug, thiserror::Error)]
enum DefaultedError {
    #[error("default")]
    Default(#[from] DefaultError),
}

// The annotation is what fixes `produce`'s error type: no warning.
fn annotated_repeat() -> Result<(), DefaultedError> {
    produce().map_err(|error: DefaultError| DefaultedError::from(error))?;
    Ok(())
}

fn annotated_variant() -> Result<(), DefaultedError> {
    produce().map_err(|error: DefaultError| DefaultedError::Default(error))?;
    Ok(())
}

struct IntoOnly;

impl Into<LoadError> for IntoOnly {
    fn into(self) -> LoadError {
        LoadError::Io(io::Error::other("into"))
    }
}

// `?` needs `LoadError: From<IntoOnly>`, which does not exist: no warning.
fn into_without_from() -> Result<(), LoadError> {
    Err(IntoOnly).map_err(Into::<LoadError>::into)?;
    Err(IntoOnly).map_err(|error| -> LoadError { error.into() })?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
#[error("borrowed")]
struct BorrowedCauseError<'a>(&'a str);

#[derive(Debug, thiserror::Error)]
enum BorrowedError<'a> {
    #[error("cause")]
    Cause(BorrowedCauseError<'a>),
}

// thiserror rejects `#[from]` on a borrowed source: no warning.
fn borrowed<'a>(cause: BorrowedCauseError<'a>) -> Result<(), BorrowedError<'a>> {
    Err(cause).map_err(BorrowedError::Cause)?;
    Ok(())
}

// The path is what fixes `produce`'s error type: no warning.
fn explicit_types() -> Result<(), DefaultedError> {
    produce().map_err(<DefaultedError as From<DefaultError>>::from)?;
    produce().map_err(<DefaultError as Into<DefaultedError>>::into)?;
    produce().map_err(|error| <DefaultedError as From<DefaultError>>::from(error))?;
    Ok(())
}

// Spelled out type arguments are left alone: no warning.
fn explicit_arguments() -> Result<(), LoadError> {
    owned().map_err(Into::<LoadError>::into)?;
    owned().map_err(|error| Into::<LoadError>::into(error))?;
    Ok(())
}

fn main() {}
