//! Swagger UI and the embedded OpenAPI document.

use axum::Router;
use axum::http::{Uri, header};
use axum::response::{Html, IntoResponse, Response};

use super::get_only;

const SPEC: &str = include_str!("../../../../../api/openapi/server/spec.yaml");

const UI: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>API Boilerplate - Swagger UI</title>
  <link rel="stylesheet" href="https://unpkg.com/swagger-ui-dist@5/swagger-ui.css" />
</head>
<body>
  <div id="swagger-ui"></div>
  <script src="https://unpkg.com/swagger-ui-dist@5/swagger-ui-bundle.js"></script>
  <script>
    window.onload = () => {
      window.ui = SwaggerUIBundle({
        url: '/swagger/spec.yaml',
        dom_id: '#swagger-ui',
      });
    };
  </script>
</body>
</html>"##;

pub(super) fn routes() -> Router {
    Router::new()
        .route("/swagger/", get_only(serve))
        .route("/swagger/{*any}", get_only(serve))
}

async fn serve(uri: Uri) -> Response {
    if uri.path() == "/swagger/spec.yaml" {
        return ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], SPEC).into_response();
    }
    Html(UI).into_response()
}
