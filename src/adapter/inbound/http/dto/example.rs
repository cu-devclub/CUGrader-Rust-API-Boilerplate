use std::fmt;

use chrono::{DateTime, Utc};
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde::{Serialize, de};
use uuid::Uuid;
use validator::Validate;

use crate::adapter::inbound::http::view::serialize_timestamp;
use crate::core::domain::Example;

/// Payload of `POST /v1/examples`. Lengths count characters.
#[derive(Debug, Default, PartialEq, Eq, Validate)]
pub struct CreateExampleRequest {
    #[validate(length(min = 1, max = 255))]
    pub name: String,
    #[validate(length(max = 1024))]
    pub description: String,
}

impl CreateExampleRequest {
    /// Decodes the first JSON value in `body` the way Gin's `ShouldBindJSON`
    /// does: anything after it is ignored.
    pub fn from_json(body: &[u8]) -> Result<Self, serde_json::Error> {
        // Go replaces invalid UTF-8 instead of rejecting it.
        let text = String::from_utf8_lossy(body);
        Self::deserialize(&mut serde_json::Deserializer::from_str(&text))
    }
}

// Hand written to keep the semantics of Go's `encoding/json`: keys match
// case-insensitively, the last duplicate wins, a missing or `null` field
// leaves the value unchanged, and a top level `null` is an empty request.
impl<'de> Deserialize<'de> for CreateExampleRequest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RequestVisitor;

        impl<'de> Visitor<'de> for RequestVisitor {
            type Value = CreateExampleRequest;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CreateExampleRequest::default())
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut request = CreateExampleRequest::default();
                while let Some(key) = map.next_key::<String>()? {
                    let field = if key.eq_ignore_ascii_case("name") {
                        &mut request.name
                    } else if key.eq_ignore_ascii_case("description") {
                        &mut request.description
                    } else {
                        map.next_value::<IgnoredAny>()?;
                        continue;
                    };
                    if let Some(value) = map.next_value::<Option<String>>()? {
                        *field = value;
                    }
                }
                Ok(request)
            }
        }

        deserializer.deserialize_any(RequestVisitor)
    }
}

/// JSON representation of an example.
#[derive(Debug, Serialize)]
pub struct ExampleResponse {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    #[serde(serialize_with = "serialize_timestamp")]
    pub created_at: DateTime<Utc>,
    #[serde(serialize_with = "serialize_timestamp")]
    pub updated_at: DateTime<Utc>,
}

impl From<Example> for ExampleResponse {
    fn from(example: Example) -> Self {
        Self {
            id: example.id,
            name: example.name,
            description: example.description,
            created_at: example.created_at,
            updated_at: example.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(body: &str) -> Result<(String, String), serde_json::Error> {
        CreateExampleRequest::from_json(body.as_bytes()).map(|r| (r.name, r.description))
    }

    #[test]
    fn decodes_like_go() {
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(parse("{}").unwrap(), pair("", ""));
        assert_eq!(parse("null").unwrap(), pair("", ""));
        assert_eq!(parse(r#"{"name":null,"x":[1]}"#).unwrap(), pair("", ""));
        assert_eq!(parse(r#"{"NAME":"a"} junk"#).unwrap(), pair("a", ""));
        assert_eq!(parse(r#"{"name":"a","name":"b"}"#).unwrap(), pair("b", ""));
        assert_eq!(parse(r#"{"name":"a","name":null}"#).unwrap(), pair("a", ""));
        for bad in ["", "[]", "\"a\"", "1", r#"{"name":1}"#, "{"] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn lengths_count_characters() {
        let request =
            |name: String, description: String| CreateExampleRequest { name, description };
        assert!(
            request("é".repeat(255), "é".repeat(1024))
                .validate()
                .is_ok()
        );
        assert!(request("é".repeat(256), String::new()).validate().is_err());
        assert!(request("a".into(), "é".repeat(1025)).validate().is_err());
        assert!(request(String::new(), String::new()).validate().is_err());
    }
}
