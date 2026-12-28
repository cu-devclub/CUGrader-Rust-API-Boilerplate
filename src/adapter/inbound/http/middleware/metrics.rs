use std::sync::Arc;
use std::time::Instant;

use axum::extract::{MatchedPath, Request, State};
use axum::middleware::Next;
use axum::response::Response;
use percent_encoding::percent_decode_str;
use prometheus::{
    HistogramOpts, HistogramVec, IntCounterVec, IntGauge, Opts, Registry, TextEncoder,
};

use super::{Redirected, Unmatched};

/// The HTTP metrics and the registry `/metrics` exposes.
pub struct Metrics {
    registry: Registry,
    requests: IntCounterVec,
    duration: HistogramVec,
    in_flight: IntGauge,
}

impl Metrics {
    pub fn new() -> prometheus::Result<Self> {
        let registry = Registry::new();
        let requests = IntCounterVec::new(
            Opts::new(
                "http_requests_total",
                "Total number of HTTP requests processed by status code and method.",
            ),
            &["method", "path", "status"],
        )?;
        let duration = HistogramVec::new(
            HistogramOpts::new(
                "http_request_duration_seconds",
                "Histogram of response latency for HTTP requests.",
            )
            .buckets(prometheus::DEFAULT_BUCKETS.to_vec()),
            &["method", "path"],
        )?;
        let in_flight = IntGauge::new(
            "http_in_flight_requests",
            "Current number of in-flight HTTP requests.",
        )?;

        registry.register(Box::new(requests.clone()))?;
        registry.register(Box::new(duration.clone()))?;
        registry.register(Box::new(in_flight.clone()))?;
        #[cfg(target_os = "linux")]
        registry.register(Box::new(
            prometheus::process_collector::ProcessCollector::for_self(),
        ))?;

        Ok(Self {
            registry,
            requests,
            duration,
            in_flight,
        })
    }

    /// The Prometheus text exposition of all metrics.
    pub fn encode(&self) -> prometheus::Result<String> {
        TextEncoder::new().encode_to_string(&self.registry.gather())
    }

    pub fn in_flight(&self) -> i64 {
        self.in_flight.get()
    }
}

/// Decrements the gauge however the request ends, including when its future
/// is dropped or unwinds.
struct InFlight(IntGauge);

impl InFlight {
    fn enter(gauge: &IntGauge) -> Self {
        gauge.inc();
        Self(gauge.clone())
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.dec();
    }
}

/// Probes and scrapes are left out to reduce noise.
fn is_skipped(path: &str) -> bool {
    matches!(path, "/metrics" | "/healthz" | "/readyz")
}

/// The route template in the Go service's notation (`/v1/examples/:id`).
fn route_label(template: &str) -> String {
    match template {
        "/swagger/" | "/swagger/{*any}" => "/swagger/*any".to_owned(),
        _ => template.replace('{', ":").replace('}', ""),
    }
}

pub async fn record_metrics(
    State(metrics): State<Arc<Metrics>>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().clone();
    let template = request
        .extensions()
        .get::<MatchedPath>()
        .map(|path| route_label(path.as_str()));
    let raw_path = percent_decode_str(request.uri().path())
        .decode_utf8_lossy()
        .into_owned();

    let expected = template.as_deref().unwrap_or(&raw_path);
    if is_skipped(expected) && template.is_some() {
        return next.run(request).await;
    }

    let guard = InFlight::enter(&metrics.in_flight);
    let start = Instant::now();
    let response = next.run(request).await;
    drop(guard);

    // A matched path with the wrong method reports the raw path.
    let path = match template {
        Some(template) if response.extensions().get::<Unmatched>().is_none() => template,
        _ => raw_path,
    };
    if !is_skipped(&path) && response.extensions().get::<Redirected>().is_none() {
        metrics
            .requests
            .with_label_values(&[method.as_str(), &path, response.status().as_str()])
            .inc();
        metrics
            .duration
            .with_label_values(&[method.as_str(), &path])
            .observe(start.elapsed().as_secs_f64());
    }
    response
}
