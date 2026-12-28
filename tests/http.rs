//! Router level tests: every endpoint and error path.

mod common;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use common::{ALL, DownDatabase, Reply, app, call, get, router, send};
use cugrader_api::adapter::inbound::http::RouterConfig;
use cugrader_api::core::domain::{DomainError, Example};
use cugrader_api::core::port::{
    CreateExampleCommandDto, CreateExampleUseCase, GetExampleUseCase, ListExamplesUseCase,
};
use serde_json::json;
use uuid::Uuid;

async fn create(app: &axum::Router, body: &str) -> Reply {
    call(app, Method::POST, "/v1/examples", body).await
}

fn error_of(reply: &Reply) -> String {
    reply.json()["error"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Use cases that fail, panic or hang, as configured.
#[derive(Clone)]
enum Stub {
    Fail(DomainError),
    Panic,
    Hang,
}

impl Stub {
    async fn run<T>(&self) -> Result<T, DomainError> {
        match self {
            Self::Fail(err) => Err(err.clone()),
            Self::Panic => panic!("boom"),
            Self::Hang => std::future::pending().await,
        }
    }
}

#[async_trait]
impl CreateExampleUseCase for Stub {
    async fn execute(&self, _: CreateExampleCommandDto) -> Result<Example, DomainError> {
        self.run().await
    }
}

#[async_trait]
impl GetExampleUseCase for Stub {
    async fn execute(&self, _: Uuid) -> Result<Example, DomainError> {
        self.run().await
    }
}

#[async_trait]
impl ListExamplesUseCase for Stub {
    async fn execute(&self) -> Result<Vec<Example>, DomainError> {
        self.run().await
    }
}

fn stubbed(stub: Stub) -> axum::Router {
    let stub = Arc::new(stub);
    router(ALL, None, stub.clone(), stub.clone(), stub)
}

#[tokio::test]
async fn hello() {
    let app = app();
    let reply = get(&app, "/v1/hello").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.text(), r#"{"message":"Hello, World!"}"#);
    assert_eq!(
        reply.header("content-type"),
        "application/json; charset=utf-8"
    );
    assert_eq!(
        get(&app, "/v1/hello?name=%3Cb%3E").await.text(),
        r#"{"message":"Hello, \u003cb\u003e!"}"#
    );
    assert_eq!(
        get(&app, "/v1/hello?name=").await.json(),
        json!({"message": "Hello, !"})
    );
}

#[tokio::test]
async fn create_get_and_list() {
    let app = app();
    assert_eq!(get(&app, "/v1/examples").await.text(), "[]");

    // No Content-Type header is sent.
    let created = create(&app, r#"{"name":"  Item  ","description":" d "}"#).await;
    assert_eq!(created.status, StatusCode::CREATED);
    let body = created.json();
    assert_eq!(body["name"], "Item");
    assert_eq!(body["description"], "d");
    assert!(body["created_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(body["created_at"], body["updated_at"]);
    assert!(created.text().starts_with(r#"{"id":""#));

    let id = body["id"].as_str().unwrap();
    let fetched = get(&app, &format!("/v1/examples/{id}")).await;
    assert_eq!(fetched.status, StatusCode::OK);
    assert_eq!(fetched.json(), body);
    assert_eq!(get(&app, "/v1/examples").await.json(), json!([body]));
}

#[tokio::test]
async fn create_rejects_bad_input() {
    let app = app();
    let long_name = format!(r#"{{"name":"{}"}}"#, "é".repeat(256));
    let long_description = format!(r#"{{"name":"a","description":"{}"}}"#, "a".repeat(1025));
    let cases = [
        ("", "invalid json: "),
        ("{", "invalid json: "),
        (r#"{"name":5}"#, "invalid json: "),
        ("[]", "invalid json: "),
        ("{}", "validation failed: "),
        ("null", "validation failed: "),
        (r#"{"name":null}"#, "validation failed: "),
        (long_name.as_str(), "validation failed: "),
        (long_description.as_str(), "validation failed: "),
    ];
    for (body, prefix) in cases {
        let reply = create(&app, body).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
        assert!(
            error_of(&reply).starts_with(prefix),
            "{body}: {}",
            reply.text()
        );
    }

    let blank = create(&app, r#"{"name":"   "}"#).await;
    assert_eq!(blank.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        error_of(&blank),
        "domain validation failed: invalid input: name cannot be empty"
    );

    let exact = format!(r#"{{"name":"{}"}}"#, "é".repeat(255));
    assert_eq!(create(&app, &exact).await.status, StatusCode::CREATED);
}

#[tokio::test]
async fn accepts_bodies_over_axums_default_limit() {
    let body = format!(r#"{{"name":"a","ignored":"{}"}}"#, "x".repeat(3 << 20));
    assert_eq!(create(&app(), &body).await.status, StatusCode::CREATED);
}

#[tokio::test]
async fn get_rejects_bad_and_unknown_ids() {
    let app = app();
    for uri in ["/v1/examples/nope", "/v1/examples/%FF"] {
        let reply = get(&app, uri).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(reply.text(), r#"{"error":"invalid uuid parameter"}"#);
    }

    let reply = get(&app, &format!("/v1/examples/{}", Uuid::new_v4())).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(error_of(&reply), "failed to get example: entity not found");
}

#[tokio::test]
async fn domain_errors_map_to_statuses() {
    let cases = [
        (DomainError::NotFound, 404, "c: entity not found"),
        (
            DomainError::InvalidInput("x".into()),
            400,
            "c: invalid input: x",
        ),
        (
            DomainError::CircuitOpen,
            503,
            "c: circuit breaker is open: downstream service unavailable",
        ),
        (
            DomainError::ServiceUnavailable("x".into()),
            503,
            "c: service unavailable: x",
        ),
        (
            DomainError::Conflict,
            500,
            "internal error: c: conflict: entity already exists",
        ),
        (
            DomainError::Internal("db".into()),
            500,
            "internal error: c: db",
        ),
    ];
    for (err, status, message) in cases {
        let app = stubbed(Stub::Fail(err.context("c")));
        let id = format!("/v1/examples/{}", Uuid::nil());
        for reply in [
            get(&app, "/v1/examples").await,
            get(&app, &id).await,
            create(&app, r#"{"name":"a"}"#).await,
        ] {
            assert_eq!(reply.status.as_u16(), status);
            assert_eq!(error_of(&reply), message);
        }
    }
}

#[tokio::test]
async fn a_panic_is_an_empty_500_and_leaves_no_request_in_flight() {
    let app = stubbed(Stub::Panic);
    let reply = get(&app, "/v1/examples").await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(reply.body.is_empty());
    // The scrape itself is not counted.
    let metrics = get(&app, "/metrics").await.text();
    assert!(
        metrics.contains("\nhttp_in_flight_requests 0\n"),
        "{metrics}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_dropped_request_leaves_nothing_in_flight() {
    let app = stubbed(Stub::Hang);
    let request = get(&app, "/v1/examples");
    assert!(
        tokio::time::timeout(Duration::from_secs(1), request)
            .await
            .is_err()
    );
    let metrics = get(&app, "/metrics").await.text();
    assert!(
        metrics.contains("\nhttp_in_flight_requests 0\n"),
        "{metrics}"
    );
}

#[tokio::test(start_paused = true)]
async fn requests_time_out_after_15_seconds() {
    let app = stubbed(Stub::Hang);
    let start = tokio::time::Instant::now();
    let reply = get(&app, "/v1/examples").await;
    assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(start.elapsed().as_secs(), 15);
    let metrics = get(&app, "/metrics").await.text();
    assert!(
        metrics.contains(r#"http_requests_total{method="GET",path="/v1/examples",status="503"} 1"#)
    );
}

#[tokio::test]
async fn health_probes() {
    let app = app();
    let live = get(&app, "/healthz").await;
    assert_eq!(live.status, StatusCode::OK);
    assert_eq!(live.json()["status"], "alive");
    assert_eq!(live.json()["time"].as_str().unwrap().len(), 20);

    let ready = get(&app, "/readyz").await;
    assert_eq!(ready.status, StatusCode::OK);
    assert_eq!(
        ready.text(),
        r#"{"database":"up","status":"ready","uptime":"0s"}"#
    );
}

#[tokio::test]
async fn a_database_that_is_down() {
    let stub = Arc::new(Stub::Panic);
    let app = router(
        ALL,
        Some(Arc::new(DownDatabase)),
        stub.clone(),
        stub.clone(),
        stub,
    );
    let ready = get(&app, "/readyz").await;
    assert_eq!(ready.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        ready.text(),
        r#"{"database":"down","error":"connection refused","status":"not_ready"}"#
    );
    let health = get(&app, "/health").await;
    assert_eq!(health.status, StatusCode::OK);
    assert_eq!(health.json()["DBConnected"], false);
}

#[tokio::test]
async fn health_negotiates_the_format() {
    let app = app();
    let accept = |value: &str| {
        Request::builder()
            .uri("/health")
            .header("accept", value)
            .body(Body::empty())
            .unwrap()
    };
    let expected =
        r#"{"DBConnected":true,"ServiceName":"cugrader-api","Status":"UP","Uptime":"0s"}"#;

    assert_eq!(get(&app, "/health").await.text(), expected);
    for value in ["*/*", "application/json", "image/png"] {
        assert_eq!(send(&app, accept(value)).await.text(), expected, "{value}");
    }

    let browser = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
    let page = send(&app, accept(browser)).await;
    assert_eq!(page.header("content-type"), "text/html; charset=utf-8");
    assert!(page.text().contains("CONNECTED"));
    assert!(page.text().contains("cugrader-api"));
    assert!(!page.text().contains("{{"));
}

#[tokio::test]
async fn metrics_use_route_templates_and_skip_probes() {
    let app = app();
    get(&app, "/healthz").await;
    get(&app, "/readyz").await;
    get(&app, "/metrics").await;
    get(&app, "/v1/examples/nope").await;
    get(&app, "/missing/%41").await;
    get(&app, "/swagger/index.html").await;
    call(&app, Method::DELETE, "/v1/hello", "").await;

    let reply = get(&app, "/metrics").await;
    assert!(reply.header("content-type").starts_with("text/plain"));
    let text = reply.text();
    for line in [
        r#"http_requests_total{method="GET",path="/v1/examples/:id",status="400"} 1"#,
        r#"http_requests_total{method="GET",path="/missing/A",status="404"} 1"#,
        r#"http_requests_total{method="GET",path="/swagger/*any",status="200"} 1"#,
        r#"http_requests_total{method="DELETE",path="/v1/hello",status="404"} 1"#,
        r#"http_request_duration_seconds_bucket{method="GET",path="/v1/examples/:id",le="0.005"}"#,
        r#"http_request_duration_seconds_bucket{method="GET",path="/v1/examples/:id",le="10"}"#,
        "http_in_flight_requests 0",
    ] {
        assert!(text.contains(line), "missing {line}\n{text}");
    }
    for path in ["/healthz", "/readyz", "/metrics"] {
        assert!(!text.contains(&format!(r#"path="{path}""#)), "{path}");
    }
    #[cfg(target_os = "linux")]
    assert!(text.contains("process_resident_memory_bytes"));
}

#[tokio::test]
async fn unknown_routes_methods_and_head_are_404() {
    let app = app();
    for (method, uri) in [
        (Method::GET, "/"),
        (Method::GET, "/nope"),
        (Method::DELETE, "/v1/examples"),
        (Method::PUT, "/v1/examples/x"),
        (Method::POST, "/healthz"),
        (Method::HEAD, "/healthz"),
        (Method::HEAD, "/v1/examples"),
        (Method::GET, "/debug/pprof/heap"),
        (Method::GET, "//v1/"),
    ] {
        let reply = call(&app, method.clone(), uri, "").await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{method} {uri}");
        assert!(reply.headers.get("allow").is_none(), "{method} {uri}");
        if method != Method::HEAD {
            assert_eq!(reply.text(), "404 page not found", "{method} {uri}");
        }
    }
}

#[tokio::test]
async fn trailing_slashes_redirect() {
    let app = app();
    for (method, uri, status, location) in [
        (Method::GET, "/v1/examples/", 301, "/v1/examples"),
        (Method::POST, "/v1/examples/", 307, "/v1/examples"),
        (Method::GET, "/v1/hello/?name=a", 301, "/v1/hello?name=a"),
        (Method::GET, "/swagger", 301, "/swagger/"),
    ] {
        let reply = call(&app, method, uri, "").await;
        assert_eq!(reply.status.as_u16(), status, "{uri}");
        assert_eq!(reply.header("location"), location, "{uri}");
    }
}

#[tokio::test]
async fn swagger_ui_and_spec() {
    let app = app();
    for uri in ["/swagger/", "/swagger/index.html"] {
        let ui = get(&app, uri).await;
        assert_eq!(ui.status, StatusCode::OK);
        assert_eq!(ui.header("content-type"), "text/html; charset=utf-8");
        assert!(ui.text().contains("SwaggerUIBundle"));
    }
    let spec = get(&app, "/swagger/spec.yaml").await;
    assert_eq!(spec.status, StatusCode::OK);
    for path in ["/v1/hello:", "/v1/examples:", "/v1/examples/{id}:"] {
        assert!(spec.text().contains(path), "{path}");
    }
}

#[tokio::test]
async fn pprof_and_swagger_can_be_disabled() {
    let stub = Arc::new(Stub::Panic);
    let config = RouterConfig {
        enable_pprof: false,
        enable_swagger: false,
    };
    let app = router(config, None, stub.clone(), stub.clone(), stub);
    for uri in ["/debug/pprof/profile", "/swagger/", "/swagger"] {
        assert_eq!(get(&app, uri).await.status, StatusCode::NOT_FOUND, "{uri}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn cpu_profile() {
    let app = app();
    let reply = get(&app, "/debug/pprof/profile?seconds=1").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    assert_eq!(reply.header("content-type"), "application/octet-stream");
    assert!(!reply.body.is_empty());

    let too_long = get(&app, "/debug/pprof/profile?seconds=61").await;
    assert_eq!(too_long.status, StatusCode::BAD_REQUEST);
}

#[cfg(not(unix))]
#[tokio::test]
async fn cpu_profile_is_not_implemented() {
    let reply = get(&app(), "/debug/pprof/profile?seconds=1").await;
    assert_eq!(reply.status, StatusCode::NOT_IMPLEMENTED);
}
