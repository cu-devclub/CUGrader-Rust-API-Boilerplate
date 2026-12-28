use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use async_trait::async_trait;
use uuid::Uuid;

use crate::core::domain::{DomainError, Example};
use crate::core::port;

/// Raw database ping capability.
#[async_trait]
pub trait DbClient: Send + Sync {
    async fn ping(&self) -> Result<(), DomainError>;
}

#[async_trait]
impl DbClient for sqlx::PgPool {
    async fn ping(&self) -> Result<(), DomainError> {
        sqlx::query("SELECT 1")
            .execute(self)
            .await
            .map(|_| ())
            .map_err(|err| DomainError::ServiceUnavailable(err.to_string()))
    }
}

/// In-memory [`port::ExampleRepository`] with an optional database pinger.
///
/// In production, back the methods with [`super::queries`] and a `PgPool`.
#[derive(Default)]
pub struct ExampleRepository {
    db: Option<Arc<dyn DbClient>>,
    store: RwLock<HashMap<Uuid, Example>>,
}

impl ExampleRepository {
    pub fn new(db: Option<Arc<dyn DbClient>>) -> Self {
        Self {
            db,
            store: RwLock::default(),
        }
    }
}

// The lock is never held across an `.await`, and every critical section is a
// single map operation, so a poisoned lock still guards a consistent map.
#[async_trait]
impl port::ExampleRepository for ExampleRepository {
    async fn create(&self, example: &Example) -> Result<(), DomainError> {
        self.store
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(example.id, example.clone());
        Ok(())
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Example, DomainError> {
        self.store
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .cloned()
            .ok_or(DomainError::NotFound)
    }

    async fn list(&self) -> Result<Vec<Example>, DomainError> {
        let store = self.store.read().unwrap_or_else(PoisonError::into_inner);
        Ok(store.values().cloned().collect())
    }

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        self.store
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id)
            .map(|_| ())
            .ok_or(DomainError::NotFound)
    }

    async fn ping(&self) -> Result<(), DomainError> {
        match &self.db {
            Some(db) => db.ping().await,
            None => Ok(()), // Healthy fallback in memory mode
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::port::ExampleRepository as _;

    #[tokio::test]
    async fn stores_lists_and_deletes() {
        let repo = ExampleRepository::new(None);
        let example = Example::new("a", "b").unwrap();

        repo.create(&example).await.unwrap();
        assert_eq!(repo.get_by_id(example.id).await.unwrap(), example);
        assert_eq!(repo.list().await.unwrap(), vec![example.clone()]);
        repo.delete(example.id).await.unwrap();
        assert_eq!(repo.delete(example.id).await, Err(DomainError::NotFound));
        assert!(repo.ping().await.is_ok());
    }
}
