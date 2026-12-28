use std::sync::Arc;

use async_trait::async_trait;

use crate::core::domain::{DomainError, Example};
use crate::core::port::{
    CreateExampleCommandDto, CreateExampleUseCase, ExampleRepository, ExternalClient,
};

pub struct CreateExampleHandler {
    repo: Arc<dyn ExampleRepository>,
    external_client: Option<Arc<dyn ExternalClient>>,
}

impl CreateExampleHandler {
    pub fn new(
        repo: Arc<dyn ExampleRepository>,
        external_client: Option<Arc<dyn ExternalClient>>,
    ) -> Self {
        Self {
            repo,
            external_client,
        }
    }
}

#[async_trait]
impl CreateExampleUseCase for CreateExampleHandler {
    async fn execute(&self, cmd: CreateExampleCommandDto) -> Result<Example, DomainError> {
        let example = Example::new(&cmd.name, &cmd.description)
            .map_err(|err| err.context("domain validation failed"))?;

        // Persist to database
        self.repo
            .create(&example)
            .await
            .map_err(|err| err.context("failed to persist example"))?;

        // Notify external service (optional, demonstrative)
        if let Some(client) = &self.external_client {
            let message = format!("created example {}", example.id);
            if let Err(err) = client.notify(&message).await {
                tracing::debug!(%err, "notification failed; ignoring");
            }
        }

        Ok(example)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::domain::ErrorKind;
    use crate::core::port::{MockExampleRepository, MockExternalClient};

    fn command(name: &str) -> CreateExampleCommandDto {
        CreateExampleCommandDto {
            name: name.into(),
            description: "Sample description".into(),
        }
    }

    fn handler(repo: MockExampleRepository, client: MockExternalClient) -> CreateExampleHandler {
        CreateExampleHandler::new(Arc::new(repo), Some(Arc::new(client)))
    }

    #[tokio::test]
    async fn persists_the_example_successfully() {
        let mut repo = MockExampleRepository::new();
        repo.expect_create().times(1).returning(|_| Ok(()));
        let mut client = MockExternalClient::new();
        client.expect_notify().times(1).returning(|_| Ok(()));

        let example = handler(repo, client)
            .execute(command("Sample Item"))
            .await
            .unwrap();

        assert_eq!(example.name, "Sample Item");
        assert_eq!(example.description, "Sample description");
    }

    #[tokio::test]
    async fn returns_an_error_for_empty_name() {
        // Mocks without expectations panic if they are called.
        let err = handler(MockExampleRepository::new(), MockExternalClient::new())
            .execute(command("   "))
            .await
            .unwrap_err();

        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert_eq!(
            err.to_string(),
            "domain validation failed: invalid input: name cannot be empty"
        );
    }

    #[tokio::test]
    async fn returns_a_persistence_error() {
        let mut repo = MockExampleRepository::new();
        repo.expect_create()
            .times(1)
            .returning(|_| Err(DomainError::Internal("db error".into())));

        let err = handler(repo, MockExternalClient::new())
            .execute(command("Sample Item"))
            .await
            .unwrap_err();

        assert_eq!(err.to_string(), "failed to persist example: db error");
    }

    #[tokio::test]
    async fn ignores_a_notification_failure() {
        let mut repo = MockExampleRepository::new();
        repo.expect_create().returning(|_| Ok(()));
        let mut client = MockExternalClient::new();
        client
            .expect_notify()
            .times(1)
            .returning(|_| Err(DomainError::CircuitOpen));

        assert!(handler(repo, client).execute(command("a")).await.is_ok());
    }
}
