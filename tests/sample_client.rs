//! The outbound client against a local stand-in for the external service.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::{get, post};
use cugrader_api::adapter::outbound::client::sample::HttpClient;
use cugrader_api::core::domain::ErrorKind;
use cugrader_api::core::port::ExternalClient;
use tokio::net::TcpListener;

async fn serve(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    url
}

fn client(url: &str) -> HttpClient {
    HttpClient::new(url, Duration::from_secs(5)).unwrap()
}

#[tokio::test]
async fn posts_the_message_as_json() {
    let router = Router::new()
        .route(
            "/v1/notify",
            post(
                |axum::Json(body): axum::Json<serde_json::Value>| async move {
                    assert_eq!(body, serde_json::json!({"message": "hi"}));
                    StatusCode::NO_CONTENT
                },
            ),
        )
        .route("/healthz", get(|| async { "ok" }));
    let client = client(&serve(router).await);

    client.notify("hi").await.unwrap();
    client.check_health().await.unwrap();
}

#[tokio::test]
async fn failures_open_the_circuit() {
    let hits = Arc::new(AtomicU32::new(0));
    let counter = hits.clone();
    let router = Router::new().route(
        "/v1/notify",
        post(move || async move {
            counter.fetch_add(1, Ordering::SeqCst);
            StatusCode::BAD_GATEWAY
        }),
    );
    let client = client(&serve(router).await);

    for _ in 0..5 {
        let err = client.notify("hi").await.unwrap_err();
        assert_eq!(err.to_string(), "service unavailable: status 502");
    }
    let err = client.notify("hi").await.unwrap_err();
    assert_eq!(err.kind(), ErrorKind::CircuitOpen);
    assert_eq!(hits.load(Ordering::SeqCst), 5);
}

#[tokio::test]
async fn an_unreachable_service() {
    let client = client("http://127.0.0.1:1");
    let err = client.notify("hi").await.unwrap_err();
    assert_eq!(err.kind(), ErrorKind::ServiceUnavailable);
    assert!(
        err.to_string()
            .starts_with("service unavailable: network error: ")
    );
    assert!(client.check_health().await.is_err());
}
