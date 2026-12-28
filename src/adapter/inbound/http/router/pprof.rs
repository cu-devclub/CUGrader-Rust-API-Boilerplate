//! `/debug/pprof/profile`: a CPU profile in pprof's protobuf format.
//!
//! Go's other endpoints (heap, goroutine, block, mutex, trace and so on) come
//! from the Go runtime and have no faithful Rust equivalent, so they are not
//! provided.

use axum::Router;

use super::get_only;

const DEFAULT_SECONDS: u64 = 30;
const MAX_SECONDS: u64 = 60;

pub(super) fn routes() -> Router {
    Router::new().route("/debug/pprof/profile", get_only(profile::handle))
}

/// Missing, malformed or non-positive values mean the default, as in Go.
/// `None` if the request exceeds the bound.
fn seconds(query: Option<&str>) -> Option<u64> {
    let requested = query
        .unwrap_or("")
        .split('&')
        .find_map(|pair| pair.strip_prefix("seconds="))
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|&seconds| seconds > 0)
        .unwrap_or(DEFAULT_SECONDS);
    (requested <= MAX_SECONDS).then_some(requested)
}

#[cfg(unix)]
mod profile {
    use std::time::{Duration, Instant};

    use axum::http::{StatusCode, Uri, header};
    use axum::response::{IntoResponse, Response};
    use pprof::protos::Message;
    use tokio::sync::oneshot;

    use super::{MAX_SECONDS, seconds};
    use crate::adapter::inbound::http::view;

    pub(super) async fn handle(uri: Uri) -> Response {
        let Some(seconds) = seconds(uri.query()) else {
            return view::error(
                StatusCode::BAD_REQUEST,
                &format!("seconds must be at most {MAX_SECONDS}"),
            );
        };

        // A plain thread, so that shutting down never waits for a profile.
        let (sender, receiver) = oneshot::channel();
        std::thread::spawn(move || {
            if let Some(result) = sample(Duration::from_secs(seconds), || sender.is_closed()) {
                let _ = sender.send(result);
            }
        });

        match receiver.await {
            Ok(Ok(profile)) => (
                [
                    (header::CONTENT_TYPE, "application/octet-stream"),
                    (
                        header::CONTENT_DISPOSITION,
                        "attachment; filename=\"profile\"",
                    ),
                ],
                profile,
            )
                .into_response(),
            Ok(Err(err)) => view::error(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("could not enable CPU profiling: {err}"),
            ),
            Err(_) => view::error(StatusCode::INTERNAL_SERVER_ERROR, "profiler stopped"),
        }
    }

    /// `None` if the client went away. Only one profile can run at a time.
    fn sample(duration: Duration, abandoned: impl Fn() -> bool) -> Option<pprof::Result<Vec<u8>>> {
        let guard = match pprof::ProfilerGuardBuilder::default()
            .frequency(100)
            .blocklist(&["libc", "libgcc", "pthread", "vdso"])
            .build()
        {
            Ok(guard) => guard,
            Err(err) => return Some(Err(err)),
        };

        let start = Instant::now();
        while start.elapsed() < duration {
            if abandoned() {
                return None;
            }
            std::thread::sleep(
                Duration::from_millis(100).min(duration - start.elapsed().min(duration)),
            );
        }

        let encoded = guard.report().build().and_then(|report| {
            let profile = report.pprof()?;
            Ok(profile.write_to_bytes().unwrap_or_default())
        });
        Some(encoded)
    }
}

#[cfg(not(unix))]
mod profile {
    use axum::http::{StatusCode, Uri};
    use axum::response::Response;

    use super::seconds;
    use crate::adapter::inbound::http::view;

    pub(super) async fn handle(uri: Uri) -> Response {
        let _ = seconds(uri.query());
        view::error(
            StatusCode::NOT_IMPLEMENTED,
            "CPU profiling is only available on Unix",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_are_defaulted_and_bounded() {
        assert_eq!(seconds(None), Some(30));
        assert_eq!(seconds(Some("seconds=abc")), Some(30));
        assert_eq!(seconds(Some("seconds=0")), Some(30));
        assert_eq!(seconds(Some("a=1&seconds=5")), Some(5));
        assert_eq!(seconds(Some("seconds=60")), Some(60));
        assert_eq!(seconds(Some("seconds=61")), None);
    }
}
