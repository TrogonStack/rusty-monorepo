//! Names of the streams that back KV buckets and object stores.
//!
//! JetStream stores a bucket in a stream called `KV_<bucket>` or `OBJ_<bucket>`.
//! Callers that need the stream (for retention edits, `STREAM.INFO`, ACLs) use
//! these instead of hard-coding the prefixes.

const KV_PREFIX: &str = "KV_";
const OBJECT_STORE_PREFIX: &str = "OBJ_";

/// The stream behind the KV bucket `bucket`.
#[must_use]
pub fn kv_stream_name(bucket: &str) -> String {
    format!("{KV_PREFIX}{bucket}")
}

/// The stream behind the object store `bucket`.
#[must_use]
pub fn object_store_stream_name(bucket: &str) -> String {
    format!("{OBJECT_STORE_PREFIX}{bucket}")
}

/// The bucket a KV stream name belongs to, or `None` when `stream` is not a KV stream name.
#[must_use]
pub fn kv_bucket_name(stream: &str) -> Option<&str> {
    stream.strip_prefix(KV_PREFIX).filter(|bucket| !bucket.is_empty())
}

/// The bucket an object store stream name belongs to, or `None` when `stream` is not one.
#[must_use]
pub fn object_store_bucket_name(stream: &str) -> Option<&str> {
    stream
        .strip_prefix(OBJECT_STORE_PREFIX)
        .filter(|bucket| !bucket.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_names_round_trip() {
        assert_eq!(kv_stream_name("settings"), "KV_settings");
        assert_eq!(object_store_stream_name("blobs"), "OBJ_blobs");
        assert_eq!(kv_bucket_name("KV_settings"), Some("settings"));
        assert_eq!(object_store_bucket_name("OBJ_blobs"), Some("blobs"));
    }

    #[test]
    fn other_streams_have_no_bucket() {
        assert_eq!(kv_bucket_name("OBJ_blobs"), None);
        assert_eq!(kv_bucket_name("KV_"), None);
        assert_eq!(object_store_bucket_name("events"), None);
    }
}
