//! Values shared by the JetStream helpers.

use async_nats::jetstream::ErrorCode;

pub(super) const STREAM_NOT_FOUND: &[ErrorCode] = &[ErrorCode::STREAM_NOT_FOUND];
pub(super) const STREAM_EXISTS: &[ErrorCode] = &[ErrorCode::STREAM_NAME_EXIST];
pub(super) const CONSUMER_NOT_FOUND: &[ErrorCode] = &[ErrorCode::CONSUMER_NOT_FOUND];
pub(super) const CONSUMER_EXISTS: &[ErrorCode] = &[ErrorCode::CONSUMER_NAME_EXIST, ErrorCode::CONSUMER_ALREADY_EXISTS];
pub(super) const WRONG_LAST_SEQUENCE: &[ErrorCode] = &[
    ErrorCode::STREAM_WRONG_LAST_SEQUENCE,
    ErrorCode::STREAM_WRONG_LAST_SEQUENCE_CONSTANT,
];
