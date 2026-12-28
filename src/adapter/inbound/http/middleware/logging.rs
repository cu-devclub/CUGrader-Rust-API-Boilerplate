use std::net::SocketAddr;
use std::time::Instant;

use axum::extract::{ConnectInfo, Request};
use axum::middleware::Next;
use axum::response::Response;

use super::Redirected;

/// One log line per request.
pub async fn log_requests(request: Request, next: Next) -> Response {
    let start = Instant::now();
    let method = request.method().clone();
    let uri = request.uri().clone();
    let client = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        // The listener is dual stack; show IPv4 clients as IPv4.
        .map(|ConnectInfo(addr)| addr.ip().to_canonical());

    let response = next.run(request).await;

    if response.extensions().get::<Redirected>().is_none() {
        tracing::info!(
            status = response.status().as_u16(),
            latency = ?start.elapsed(),
            client = client.map(tracing::field::display),
            %method,
            path = %uri.path_and_query().map_or(uri.path(), |p| p.as_str()),
            "request"
        );
    }
    response
}
