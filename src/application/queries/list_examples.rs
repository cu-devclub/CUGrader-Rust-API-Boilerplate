use std::sync::Arc;

use async_trait::async_trait;

use crate::core::domain::{DomainError, Example};
use crate::core::port::{ExampleRepository, ListExamplesUseCase};

pub struct ListExamplesHandler {
    repo: Arc<dyn ExampleRepository>,
}

impl ListExamplesHandler {
    pub fn new(repo: Arc<dyn ExampleRepository>) -> Self {
        Self { repo }
    }
}

#[async_trait]
impl ListExamplesUseCase for ListExamplesHandler {
    async fn execute(&self) -> Result<Vec<Example>, DomainError> {
        self.repo
            .list()
            .await
            .map_err(|err| err.context("failed to list examples"))
    }
}
