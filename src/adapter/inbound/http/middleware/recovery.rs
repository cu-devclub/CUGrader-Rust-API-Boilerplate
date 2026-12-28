use std::any::Any;

use axum::body::Body;
use axum::http::{Response, StatusCode};

/// Turns a panic in a handler into an empty 500, like `gin.Recovery()`.
pub fn handle_panic(panic: Box<dyn Any + Send + 'static>) -> Response<Body> {
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("unknown panic");
    tracing::error!(panic = message, "recovered from a panic");

    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
    response
}
