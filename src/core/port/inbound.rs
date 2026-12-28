use async_trait::async_trait;
use uuid::Uuid;

use crate::core::domain::{DomainError, Example};

/// Parameters for creating an example.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateExampleCommandDto {
    pub name: String,
    pub description: String,
}

/// Driving port for creating examples.
#[async_trait]
pub trait CreateExampleUseCase: Send + Sync {
    async fn execute(&self, cmd: CreateExampleCommandDto) -> Result<Example, DomainError>;
}

/// Driving port for fetching an example by ID.
#[async_trait]
pub trait GetExampleUseCase: Send + Sync {
    async fn execute(&self, id: Uuid) -> Result<Example, DomainError>;
}

/// Driving port for listing all examples.
#[async_trait]
pub trait ListExamplesUseCase: Send + Sync {
    async fn execute(&self) -> Result<Vec<Example>, DomainError>;
}
