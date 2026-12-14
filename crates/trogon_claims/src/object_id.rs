use std::borrow::Cow;

use trogon_claims_syntax::{validate_object_id, OBJECT_ID_MAX_BYTES};

use crate::errors::ValueKind;
use crate::value_object::string_value_object;

string_value_object!(ObjectId, ValueKind::ObjectId, validate_object_id);

impl ObjectId {
    #[doc(hidden)]
    pub const fn from_static_unchecked(value: &'static str) -> Self {
        assert!(validate_object_id(value).is_ok(), "invalid object id literal");
        Self(Cow::Borrowed(value))
    }
}

impl ObjectId {
    pub fn from_bytes_base64url_unpadded(bytes: &[u8]) -> Result<Self, crate::errors::ValueObjectError> {
        Self::try_new(crate::base64url::encode_unpadded(bytes))
    }

    /// Encodes a nonempty fixed-size byte array as an unpadded base64url ID.
    /// The array length must fit the 1024-byte encoded limit at compile time.
    /// Use [`Self::from_bytes_base64url_unpadded`] for a dynamically sized slice.
    ///
    /// ```compile_fail,E0080
    /// use trogon_claims::ObjectId;
    /// let _ = ObjectId::from_array_base64url_unpadded(&[]);
    /// ```
    ///
    /// ```compile_fail,E0080
    /// use trogon_claims::ObjectId;
    /// let _ = ObjectId::from_array_base64url_unpadded(&[0; 769]);
    /// ```
    pub fn from_array_base64url_unpadded<const N: usize>(bytes: &[u8; N]) -> Self {
        const {
            assert!(N > 0, "an object ID requires at least one byte");
            assert!(N <= OBJECT_ID_MAX_BYTES * 3 / 4, "encoded object ID is too long");
        }
        Self(Cow::Owned(crate::base64url::encode_unpadded(bytes)))
    }
}
