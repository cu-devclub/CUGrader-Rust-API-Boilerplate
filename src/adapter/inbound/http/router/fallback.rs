//! What Gin does when no route matches: redirect a wrong trailing slash,
//! otherwise 404.

use axum::extract::Request;
use axum::http::{Method, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use super::RouterConfig;
use crate::adapter::inbound::http::middleware::{Redirected, Unmatched};

pub(super) fn handle(config: RouterConfig, request: &Request) -> Response {
    let path = request.uri().path();
    let candidate = match path.strip_suffix('/') {
        Some(trimmed) => trimmed.to_owned(),
        None => format!("{path}/"),
    };

    if route_exists(config, request.method(), &candidate) {
        redirect(request, &candidate)
    } else {
        not_found(request)
    }
}

pub(super) fn not_found(_: &Request) -> Response {
    let mut response = (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/plain")],
        "404 page not found",
    )
        .into_response();
    response.extensions_mut().insert(Unmatched);
    response
}

/// Mirrors the route table in [`super::setup_router`].
fn route_exists(config: RouterConfig, method: &Method, path: &str) -> bool {
    if method == Method::POST {
        return path == "/v1/examples";
    }
    if method != Method::GET {
        return false;
    }
    match path {
        "/healthz" | "/readyz" | "/health" | "/metrics" | "/v1/hello" | "/v1/examples" => true,
        "/debug/pprof/profile" => config.enable_pprof,
        _ => {
            (config.enable_swagger && path.starts_with("/swagger/"))
                || path
                    .strip_prefix("/v1/examples/")
                    .is_some_and(|id| !id.is_empty() && !id.contains('/'))
        }
    }
}

fn redirect(request: &Request, path: &str) -> Response {
    let location = match request.uri().query() {
        Some(query) => format!("{path}?{query}"),
        None => path.to_owned(),
    };
    let status = if request.method() == Method::GET {
        StatusCode::MOVED_PERMANENTLY
    } else {
        StatusCode::TEMPORARY_REDIRECT
    };

    // A path such as `//host` must not become a protocol relative redirect.
    if location.starts_with("//") {
        return not_found(request);
    }

    // Go's `http.Redirect` adds a short HTML body to `GET` redirects.
    let mut response = if request.method() == Method::GET {
        let link = format!(
            "<a href=\"{}\">Moved Permanently</a>.\n\n",
            escape_attribute(&location)
        );
        (status, [(header::LOCATION, location)], Html(link)).into_response()
    } else {
        (status, [(header::LOCATION, location)]).into_response()
    };
    response.extensions_mut().insert(Redirected);
    response
}

fn escape_attribute(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&#34;")
        .replace('\'', "&#39;")
}
