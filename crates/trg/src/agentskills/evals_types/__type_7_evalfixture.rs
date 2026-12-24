#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A `files` entry on an `EvalCase`.
///
/// The wire form stays a bare string for the common, writable case: a suite authored
/// before read-only fixtures existed must keep parsing, and must keep round-tripping
/// as a string rather than being rewritten into the object form the first time the
/// suite is saved back out. Only a fixture that opts into `read_only` pays for the
/// object form.
#[derive(Debug, Clone, PartialEq, Eq, Hash, JsonSchema)]
#[schemars(schema_with = "eval_fixture_schema")]
pub struct EvalFixture {
    pub(super) path: RelativeSkillPath,
    pub(super) mutability: FixtureMutability,
}

impl EvalFixture {
    pub fn path(&self) -> &RelativeSkillPath {
        &self.path
    }

    pub fn as_str(&self) -> &str {
        self.path.as_str()
    }

    pub fn as_path(&self) -> &Path {
        self.path.as_path()
    }

    pub fn is_read_only(&self) -> bool {
        self.mutability.is_read_only()
    }
}

impl fmt::Display for EvalFixture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.path, f)
    }
}

impl<'de> Deserialize<'de> for EvalFixture {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct EvalFixtureVisitor;

        impl<'de> Visitor<'de> for EvalFixtureVisitor {
            type Value = EvalFixture;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a relative path string, or an object with \"path\" and optional \"mode\"")
            }

            fn visit_str<E>(self, value: &str) -> std::result::Result<Self::Value, E>
            where
                E: de::Error,
            {
                let path = RelativeSkillPath::deserialize(de::value::StrDeserializer::new(value))?;
                Ok(EvalFixture {
                    path,
                    mutability: FixtureMutability::Writable,
                })
            }

            fn visit_string<E>(self, value: String) -> std::result::Result<Self::Value, E>
            where
                E: de::Error,
            {
                self.visit_str(&value)
            }

            fn visit_map<A>(self, map: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: de::MapAccess<'de>,
            {
                #[derive(Deserialize)]
                #[serde(rename_all = "snake_case", deny_unknown_fields)]
                struct EvalFixtureObject {
                    path: RelativeSkillPath,
                    #[serde(default)]
                    mode: FixtureMutability,
                }

                let object = EvalFixtureObject::deserialize(de::value::MapAccessDeserializer::new(map))?;
                Ok(EvalFixture {
                    path: object.path,
                    mutability: object.mode,
                })
            }
        }

        deserializer.deserialize_any(EvalFixtureVisitor)
    }
}

impl Serialize for EvalFixture {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self.mutability {
            // A writable fixture must keep serializing as a bare string: rewriting it into
            // object form the first time a suite round-trips through this type would change
            // the file on disk for every suite that has never heard of read-only fixtures.
            FixtureMutability::Writable => serializer.serialize_str(self.path.as_str()),
            FixtureMutability::ReadOnly => {
                let mut state = serializer.serialize_struct("EvalFixture", 2)?;
                state.serialize_field("path", &self.path)?;
                state.serialize_field("mode", &self.mutability)?;
                state.end()
            }
        }
    }
}

#[cfg(test)]
impl EvalFixture {
    pub fn writable(path: RelativeSkillPath) -> Self {
        EvalFixture {
            path,
            mutability: FixtureMutability::Writable,
        }
    }

    pub fn read_only(path: RelativeSkillPath) -> Self {
        EvalFixture {
            path,
            mutability: FixtureMutability::ReadOnly,
        }
    }
}
