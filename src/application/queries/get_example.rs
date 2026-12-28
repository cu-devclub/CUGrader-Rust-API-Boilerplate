use std::sync::Arc;

use async_trait::async_trait;
use uuid::Uuid;

use crate::core::domain::{DomainError, Example};
use crate::core::port::{ExampleRepository, GetExampleUseCase};

pub struct GetExampleHandler {
    repo: Arc<dyn ExampleRepository>,
}

impl GetExampleHandler {
    pub fn new(repo: Arc<dyn ExampleRepository>) -> Self {
        Self { repo }
    }
}

#[async_trait]
impl GetExampleUseCase for GetExampleHandler {
    async fn execute(&self, id: Uuid) -> Result<Example, DomainError> {
        self.repo
            .get_by_id(id)
            .await
            .map_err(|err| err.context("failed to get example"))
    }
}
