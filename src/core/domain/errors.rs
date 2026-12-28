use thiserror::Error;

/// Errors shared by every layer. Adapters map them to protocol responses by
/// [`ErrorKind`], so adding context never changes how an error is classified.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    /// A requested domain entity cannot be found.
    #[error("entity not found")]
    NotFound,
    /// Domain validation failed.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// An action violates authorization.
    #[error("unauthorized")]
    Unauthorized,
    /// An entity already exists.
    #[error("conflict: entity already exists")]
    Conflict,
    /// A downstream external service or database failed.
    #[error("service unavailable: {0}")]
    ServiceUnavailable(String),
    /// The circuit breaker rejected the call.
    #[error("circuit breaker is open: downstream service unavailable")]
    CircuitOpen,
    /// Any other failure.
    #[error("{0}")]
    Internal(String),
    /// Another error with a description of what was being attempted.
    #[error("{context}: {source}")]
    Context {
        context: &'static str,
        #[source]
        source: Box<DomainError>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    NotFound,
    InvalidInput,
    Unauthorized,
    Conflict,
    ServiceUnavailable,
    CircuitOpen,
    Internal,
}

impl DomainError {
    /// Wraps the error; the message becomes `"{context}: {self}"`.
    #[must_use]
    pub fn context(self, context: &'static str) -> Self {
        Self::Context {
            context,
            source: Box::new(self),
        }
    }

    /// The classification of the innermost error.
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::NotFound => ErrorKind::NotFound,
            Self::InvalidInput(_) => ErrorKind::InvalidInput,
            Self::Unauthorized => ErrorKind::Unauthorized,
            Self::Conflict => ErrorKind::Conflict,
            Self::ServiceUnavailable(_) => ErrorKind::ServiceUnavailable,
            Self::CircuitOpen => ErrorKind::CircuitOpen,
            Self::Internal(_) => ErrorKind::Internal,
            Self::Context { source, .. } => source.kind(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_keeps_the_message_chain_and_the_kind() {
        let err = DomainError::NotFound.context("failed to get example");
        assert_eq!(err.to_string(), "failed to get example: entity not found");
        assert_eq!(err.kind(), ErrorKind::NotFound);
    }
}
