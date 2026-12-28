//! Routes and middleware stack.

mod fallback;
mod pprof;
mod swagger;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::handler::Handler;
use axum::http::{StatusCode, header};
use axum::middleware::from_fn;
use axum::middleware::{from_fn_with_state, map_response};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get, post};
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::timeout::TimeoutLayer;

use super::handler::{ExampleHandler, HealthHandler, hello};
use super::middleware::{Metrics, handle_panic, log_requests, record_metrics};

/// Longest a request may take (the pprof profile is exempt).
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy)]
pub struct RouterConfig {
    pub enable_pprof: bool,
    pub enable_swagger: bool,
}

/// `GET` only. axum would also answer `HEAD`; Gin does not.
fn get_only<H, T, S>(handler: H) -> MethodRouter<S>
where
    H: Handler<T, S>,
    T: 'static,
    S: Clone + Send + Sync + 'static,
{
    get(handler).head(move |request: Request| async move { fallback::not_found(&request) })
}

/// Builds the application router with all routes and middleware.
pub fn setup_router(
    config: RouterConfig,
    health: Arc<HealthHandler>,
    examples: Arc<ExampleHandler>,
) -> prometheus::Result<Router> {
    let metrics = Arc::new(Metrics::new()?);

    // 1. Health and observability
    let health_routes = Router::new()
        .route("/healthz", get_only(HealthHandler::liveness))
        .route("/readyz", get_only(HealthHandler::readiness))
        .route("/health", get_only(HealthHandler::overview))
        .with_state(health);

    // 2. Prometheus metrics
    let metrics_routes = Router::new()
        .route("/metrics", get_only(serve_metrics))
        .with_state(Arc::clone(&metrics));

    // 3. Application routes (v1)
    let api_routes = Router::new()
        .route(
            "/v1/examples",
            post(ExampleHandler::create).merge(get_only(ExampleHandler::list)),
        )
        .route("/v1/examples/{id}", get_only(ExampleHandler::get_by_id))
        .with_state(examples)
        .route("/v1/hello", get_only(hello));

    let mut app = health_routes.merge(metrics_routes).merge(api_routes);

    // 4. Swagger UI
    if config.enable_swagger {
        app = app.merge(swagger::routes());
    }

    // Gin reads bodies of any size; the request timeout bounds them in time.
    let mut app = app
        .layer(DefaultBodyLimit::disable())
        .layer(TimeoutLayer::with_status_code(
            StatusCode::SERVICE_UNAVAILABLE,
            REQUEST_TIMEOUT,
        ));

    // 5. Profiling, outside the request timeout
    if config.enable_pprof {
        app = app.merge(pprof::routes());
    }

    let unmatched = move |request: Request| async move { fallback::handle(config, &request) };

    // The last layer added is the outermost one.
    let app = app
        .fallback(unmatched)
        .method_not_allowed_fallback(unmatched)
        .layer(from_fn_with_state(metrics, record_metrics))
        .layer(from_fn(log_requests))
        .layer(CatchPanicLayer::custom(handle_panic));

    // The `Allow` header is added outside the layers above, so removing it
    // takes a second router around them.
    Ok(Router::new()
        .fallback_service(app)
        .layer(map_response(drop_allow_header)))
}

/// axum adds `Allow` when only the method is wrong; Gin answers a plain 404.
async fn drop_allow_header(mut response: Response) -> Response {
    response.headers_mut().remove(header::ALLOW);
    response
}

async fn serve_metrics(State(metrics): State<Arc<Metrics>>) -> Response {
    match metrics.encode() {
        Ok(body) => (
            [(
                header::CONTENT_TYPE,
                "text/plain; version=0.0.4; charset=utf-8",
            )],
            body,
        )
            .into_response(),
        Err(err) => {
            tracing::error!(%err, "failed to encode metrics");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
