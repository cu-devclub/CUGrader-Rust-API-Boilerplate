//! Helpers for driving the router without a network.

use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use cugrader_api::adapter::inbound::http::handler::{Checker, ExampleHandler, HealthHandler};
use cugrader_api::adapter::inbound::http::{RouterConfig, setup_router};
use cugrader_api::adapter::outbound::postgres::ExampleRepository;
use cugrader_api::application::commands::CreateExampleHandler;
use cugrader_api::application::queries::{GetExampleHandler, ListExamplesHandler};
use cugrader_api::core::domain::DomainError;
use cugrader_api::core::port::{CreateExampleUseCase, GetExampleUseCase, ListExamplesUseCase};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

pub const ALL: RouterConfig = RouterConfig {
    enable_pprof: true,
    enable_swagger: true,
};

/// The production wiring, minus the external client.
pub fn app() -> Router {
    let repo = Arc::new(ExampleRepository::new(None));
    router(
        ALL,
        Some(repo.clone()),
        Arc::new(CreateExampleHandler::new(repo.clone(), None)),
        Arc::new(GetExampleHandler::new(repo.clone())),
        Arc::new(ListExamplesHandler::new(repo)),
    )
}

pub fn router(
    config: RouterConfig,
    checker: Option<Arc<dyn Checker>>,
    create: Arc<dyn CreateExampleUseCase>,
    get: Arc<dyn GetExampleUseCase>,
    list: Arc<dyn ListExamplesUseCase>,
) -> Router {
    setup_router(
        config,
        Arc::new(HealthHandler::new(checker)),
        Arc::new(ExampleHandler::new(create, get, list)),
    )
    .expect("router")
}

/// A checker that always fails.
pub struct DownDatabase;

#[async_trait]
impl Checker for DownDatabase {
    async fn ping(&self) -> Result<(), DomainError> {
        Err(DomainError::Internal("connection refused".into()))
    }
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.text()))
    }

    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    }
}

pub async fn send(app: &Router, request: Request<Body>) -> Reply {
    let response = app.clone().oneshot(request).await.expect("infallible");
    let (parts, body) = response.into_parts();
    Reply {
        status: parts.status,
        headers: parts.headers,
        body: body.collect().await.expect("body").to_bytes().to_vec(),
    }
}

pub async fn call(app: &Router, method: Method, uri: &str, body: &str) -> Reply {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::from(body.to_owned()))
        .expect("request");
    send(app, request).await
}

pub async fn get(app: &Router, uri: &str) -> Reply {
    call(app, Method::GET, uri, "").await
}
