use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::DomainError;

/// A generic sample domain entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Example {
    /// Creates and validates a new entity. Both strings are trimmed.
    pub fn new(name: &str, description: &str) -> Result<Self, DomainError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(DomainError::InvalidInput("name cannot be empty".into()));
        }

        let now = Utc::now();
        Ok(Self {
            id: Uuid::new_v4(),
            name: name.to_owned(),
            description: description.trim().to_owned(),
            created_at: now,
            updated_at: now,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_name_and_description() {
        let example = Example::new("  Item \n", "\t text ").unwrap();
        assert_eq!(example.name, "Item");
        assert_eq!(example.description, "text");
        assert_eq!(example.created_at, example.updated_at);
        assert!(!example.id.is_nil());
    }

    #[test]
    fn rejects_blank_name() {
        for name in ["", "   ", "\u{3000}\t"] {
            let err = Example::new(name, "d").unwrap_err();
            assert_eq!(err.to_string(), "invalid input: name cannot be empty");
        }
    }

    #[test]
    fn allows_empty_description() {
        assert_eq!(Example::new("a", "").unwrap().description, "");
    }
}
