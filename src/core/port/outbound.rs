use async_trait::async_trait;
use uuid::Uuid;

use crate::core::domain::{DomainError, Example};

/// Driven port for persistence.
#[cfg_attr(test, mockall::automock)]
#[async_trait]
pub trait ExampleRepository: Send + Sync {
    async fn create(&self, example: &Example) -> Result<(), DomainError>;
    async fn get_by_id(&self, id: Uuid) -> Result<Example, DomainError>;
    async fn list(&self) -> Result<Vec<Example>, DomainError>;
    async fn delete(&self, id: Uuid) -> Result<(), DomainError>;
    async fn ping(&self) -> Result<(), DomainError>;
}

/// Driven port for an external REST service.
#[cfg_attr(test, mockall::automock)]
#[async_trait]
pub trait ExternalClient: Send + Sync {
    async fn notify(&self, message: &str) -> Result<(), DomainError>;
    async fn check_health(&self) -> Result<(), DomainError>;
}
