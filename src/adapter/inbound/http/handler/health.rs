use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{SecondsFormat, Utc};
use serde::Serialize;

use crate::adapter::inbound::http::view::{self, HealthPage, format_uptime};
use crate::core::domain::DomainError;
use crate::core::port::ExampleRepository;

const PING_TIMEOUT: Duration = Duration::from_secs(2);
const MIME_JSON: &str = "application/json";
const MIME_HTML: &str = "text/html";

/// A dependency that readiness can be checked against.
#[async_trait]
pub trait Checker: Send + Sync {
    async fn ping(&self) -> Result<(), DomainError>;
}

#[async_trait]
impl<T: ExampleRepository> Checker for T {
    async fn ping(&self) -> Result<(), DomainError> {
        ExampleRepository::ping(self).await
    }
}

/// Liveness, readiness and the health overview.
pub struct HealthHandler {
    start_time: Instant,
    db_checker: Option<Arc<dyn Checker>>,
}

// Field order is the key order of the Go responses (sorted map keys).
#[derive(Serialize)]
struct Liveness {
    status: &'static str,
    time: String,
}

#[derive(Serialize)]
struct NotReady {
    database: &'static str,
    error: String,
    status: &'static str,
}

#[derive(Serialize)]
struct Ready {
    database: &'static str,
    status: &'static str,
    uptime: String,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Overview<'a> {
    #[serde(rename = "DBConnected")]
    db_connected: bool,
    service_name: &'a str,
    status: &'a str,
    uptime: &'a str,
}

impl HealthHandler {
    pub fn new(db_checker: Option<Arc<dyn Checker>>) -> Self {
        Self {
            start_time: Instant::now(),
            db_checker,
        }
    }

    async fn check_database(&self) -> Result<(), String> {
        let Some(checker) = &self.db_checker else {
            return Ok(());
        };
        match tokio::time::timeout(PING_TIMEOUT, checker.ping()).await {
            Ok(result) => result.map_err(|err| err.to_string()),
            Err(_) => Err("context deadline exceeded".to_owned()),
        }
    }

    fn uptime(&self) -> String {
        format_uptime(self.start_time.elapsed())
    }

    /// `/healthz`: 200 whenever the process is running.
    pub async fn liveness() -> Response {
        view::json(
            StatusCode::OK,
            &Liveness {
                status: "alive",
                time: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
            },
        )
    }

    /// `/readyz`: 200 only if the dependencies are reachable.
    pub async fn readiness(State(handler): State<Arc<Self>>) -> Response {
        match handler.check_database().await {
            Err(error) => view::json(
                StatusCode::SERVICE_UNAVAILABLE,
                &NotReady {
                    database: "down",
                    error,
                    status: "not_ready",
                },
            ),
            Ok(()) => view::json(
                StatusCode::OK,
                &Ready {
                    database: "up",
                    status: "ready",
                    uptime: handler.uptime(),
                },
            ),
        }
    }

    /// `/health`: JSON, or an HTML dashboard for browsers.
    pub async fn overview(State(handler): State<Arc<Self>>, headers: HeaderMap) -> Response {
        let db_connected = handler.check_database().await.is_ok();
        let uptime = handler.uptime();
        let (service_name, status) = ("cugrader-api", "UP");

        let accept = headers
            .get(header::ACCEPT)
            .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
            .unwrap_or_default();

        if negotiate_format(&accept, &[MIME_JSON, MIME_HTML]) == Some(MIME_HTML) {
            return view::health_page(&HealthPage {
                service_name,
                status,
                db_connected,
                uptime: &uptime,
            })
            .into_response();
        }

        view::json(
            StatusCode::OK,
            &Overview {
                db_connected,
                service_name,
                status,
                uptime: &uptime,
            },
        )
    }
}

/// Gin's `NegotiateFormat`: the first entry of `Accept` that matches an offer
/// wins (quality values are ignored); without an `Accept` header, the first
/// offer.
fn negotiate_format<'a>(accept: &str, offered: &[&'a str]) -> Option<&'a str> {
    let mut accepted = accept
        .split(',')
        .map(|part| match part.find(';') {
            Some(i) if i > 0 => &part[..i],
            _ => part,
        })
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .peekable();

    if accepted.peek().is_none() {
        return offered.first().copied();
    }

    accepted.find_map(|want| {
        offered.iter().copied().find(|offer| {
            let (want, offer) = (want.as_bytes(), offer.as_bytes());
            for (w, o) in want.iter().zip(offer) {
                if *w == b'*' || *o == b'*' {
                    return true;
                }
                if w != o {
                    return false;
                }
            }
            want.len() <= offer.len()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiates_like_gin() {
        let pick = |accept| negotiate_format(accept, &[MIME_JSON, MIME_HTML]);
        assert_eq!(pick(""), Some(MIME_JSON));
        assert_eq!(pick("*/*"), Some(MIME_JSON));
        assert_eq!(
            pick("text/html,application/xhtml+xml,*/*;q=0.8"),
            Some(MIME_HTML)
        );
        assert_eq!(pick("text/*"), Some(MIME_HTML));
        assert_eq!(pick("application/xml, application/json"), Some(MIME_JSON));
        assert_eq!(pick("image/png"), None);
    }
}
