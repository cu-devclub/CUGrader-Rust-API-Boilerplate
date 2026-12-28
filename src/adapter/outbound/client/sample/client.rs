use std::time::Duration;

use async_trait::async_trait;
use reqwest::StatusCode;

use crate::adapter::outbound::client::breaker::{BreakerError, CircuitBreaker, Settings};
use crate::core::domain::DomainError;
use crate::core::port::ExternalClient;

/// Outbound REST client wrapped with a circuit breaker.
pub struct HttpClient {
    base_url: String,
    http: reqwest::Client,
    breaker: CircuitBreaker,
}

impl HttpClient {
    pub fn new(base_url: impl Into<String>, timeout: Duration) -> reqwest::Result<Self> {
        Ok(Self {
            base_url: base_url.into(),
            http: reqwest::Client::builder().timeout(timeout).build()?,
            breaker: CircuitBreaker::new(Settings {
                max_requests: 3,
                interval: Duration::from_secs(10),
                timeout: Duration::from_secs(5),
                ready_to_trip: |counts| {
                    counts.requests >= 5
                        && f64::from(counts.total_failures) / f64::from(counts.requests) >= 0.5
                },
            }),
        })
    }

    async fn post_notification(&self, message: &str) -> Result<(), DomainError> {
        let response = self
            .http
            .post(format!("{}/v1/notify", self.base_url))
            .json(&serde_json::json!({ "message": message }))
            .send()
            .await
            .map_err(|err| DomainError::ServiceUnavailable(format!("network error: {err}")))?;

        let status = response.status();
        if !status.is_success() {
            return Err(DomainError::ServiceUnavailable(format!(
                "status {}",
                status.as_u16()
            )));
        }
        Ok(())
    }
}

#[async_trait]
impl ExternalClient for HttpClient {
    async fn notify(&self, message: &str) -> Result<(), DomainError> {
        self.breaker
            .call(self.post_notification(message))
            .await
            .map_err(|err| match err {
                BreakerError::Open | BreakerError::TooManyRequests => DomainError::CircuitOpen,
                BreakerError::Inner(inner) => inner,
            })
    }

    async fn check_health(&self) -> Result<(), DomainError> {
        let response = self
            .http
            .get(format!("{}/healthz", self.base_url))
            .send()
            .await
            .map_err(|err| DomainError::Internal(err.to_string()))?;

        if response.status() != StatusCode::OK {
            return Err(DomainError::Internal(format!(
                "health check failed with status {}",
                response.status().as_u16()
            )));
        }
        Ok(())
    }
}
