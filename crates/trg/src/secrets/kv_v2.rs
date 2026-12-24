//! The KV v2 wire shapes, defined once and shared by the client and its stubs.
//!
//! A test that hand-spells JSON can assert a shape the server never sends, and
//! one did: a soft-deleted version was mocked as `200` for a while when
//! OpenBao answers `404`. Naming the shapes here means a fixture has to be
//! built out of the same types the client parses, so the two cannot drift
//! independently.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The envelope every KV v2 endpoint wraps its payload in, and the same shape
/// a write sends up.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope<T> {
    pub data: T,
}

#[path = "kv_v2_types/__type_1_readpayload.rs"]
mod __type_1_readpayload;
pub use self::__type_1_readpayload::ReadPayload;

#[path = "kv_v2_types/__type_2_writepayload.rs"]
mod __type_2_writepayload;
pub use self::__type_2_writepayload::WritePayload;

#[path = "kv_v2_types/__type_3_listpayload.rs"]
mod __type_3_listpayload;
pub use self::__type_3_listpayload::ListPayload;

#[path = "kv_v2_types/__type_4_versionmetadata.rs"]
mod __type_4_versionmetadata;
pub use self::__type_4_versionmetadata::VersionMetadata;

#[path = "kv_v2_types/__type_5_errorbody.rs"]
mod __type_5_errorbody;
pub use self::__type_5_errorbody::ErrorBody;
