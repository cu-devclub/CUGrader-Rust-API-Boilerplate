//! Bootstrap, dependency injection and graceful shutdown.

use std::future::Future;
use std::io::IsTerminal;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::ConnectInfo;
use cugrader_api::adapter::inbound::http::handler::{ExampleHandler, HealthHandler};
use cugrader_api::adapter::inbound::http::{RouterConfig, setup_router};
use cugrader_api::adapter::outbound::client::sample::HttpClient;
use cugrader_api::adapter::outbound::postgres::ExampleRepository;
use cugrader_api::application::commands::CreateExampleHandler;
use cugrader_api::application::queries::{GetExampleHandler, ListExamplesHandler};
use cugrader_api::config::Config;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use hyper_util::service::TowerToHyperService;
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::TcpListener;
use tower::ServiceExt;
use tracing_subscriber::EnvFilter;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Hard cap on draining connections at shutdown.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);
/// How long a connection may take to send request headers, which also bounds
/// how long an idle keep-alive connection is held.
const HEADER_TIMEOUT: Duration = Duration::from_secs(60);

#[tokio::main]
async fn main() -> ExitCode {
    // Used by the container HEALTHCHECK; the image has no curl or wget.
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck().await;
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_ansi(std::io::stdout().is_terminal())
        .init();

    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!("{err}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), BoxError> {
    let config = Config::load();
    let port = &config.port;
    tracing::info!("Starting API Boilerplate on port {port}...");

    // 1. Driven (outbound) adapters
    // In production, pass a database (e.g. a `sqlx::PgPool`) to the repository.
    let repo = Arc::new(ExampleRepository::new(None));
    let sample_client = Arc::new(HttpClient::new(
        config.external_service_url.clone(),
        config.external_service_timeout,
    )?);

    // 2. Application use cases (CQRS)
    let create_example = Arc::new(CreateExampleHandler::new(repo.clone(), Some(sample_client)));
    let get_example = Arc::new(GetExampleHandler::new(repo.clone()));
    let list_examples = Arc::new(ListExamplesHandler::new(repo.clone()));

    // 3. Driving (inbound) HTTP adapters
    let health_handler = Arc::new(HealthHandler::new(Some(repo)));
    let example_handler = Arc::new(ExampleHandler::new(
        create_example,
        get_example,
        list_examples,
    ));

    // 4. Router
    let router = setup_router(
        RouterConfig {
            enable_pprof: config.enable_pprof,
            enable_swagger: config.enable_swagger,
        },
        health_handler,
        example_handler,
    )
    .map_err(|err| format!("failed to setup router: {err}"))?;

    // 5. Server with graceful shutdown. Signal handlers are installed before
    // the port opens, so no signal can arrive unhandled.
    let shutdown = shutdown_signal()?;
    let listener = listen(port.parse().map_err(|_| format!("invalid PORT {port:?}"))?)
        .map_err(|err| format!("server error: {err}"))?;

    tracing::info!("Server listening on http://localhost:{port}");
    tracing::info!("Hello endpoint: http://localhost:{port}/v1/hello?name=Developer");
    tracing::info!("Health probe: http://localhost:{port}/healthz");
    tracing::info!("Metrics: http://localhost:{port}/metrics");
    tracing::info!("Swagger UI: http://localhost:{port}/swagger/");

    serve(listener, router, shutdown).await?;
    tracing::info!("Server exiting successfully.");
    Ok(())
}

/// Listens on all IPv6 and IPv4 addresses, or IPv4 only if IPv6 is missing.
fn listen(port: u16) -> std::io::Result<TcpListener> {
    let bind = |domain, address: SocketAddr| {
        let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
        if domain == Domain::IPV6 {
            socket.set_only_v6(false)?;
        }
        // On Windows this option would allow stealing a port in use.
        #[cfg(unix)]
        socket.set_reuse_address(true)?;
        socket.set_nonblocking(true)?;
        socket.bind(&address.into())?;
        socket.listen(1024)?;
        TcpListener::from_std(socket.into())
    };

    bind(Domain::IPV6, (Ipv6Addr::UNSPECIFIED, port).into()).or_else(|err| {
        if err.kind() == std::io::ErrorKind::AddrInUse {
            return Err(err);
        }
        bind(Domain::IPV4, (Ipv4Addr::UNSPECIFIED, port).into())
    })
}

/// Resolves on SIGINT or SIGTERM.
#[cfg(unix)]
fn shutdown_signal() -> std::io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
    })
}

/// Resolves on Ctrl-C.
#[cfg(windows)]
fn shutdown_signal() -> std::io::Result<impl Future<Output = ()>> {
    let mut ctrl_c = tokio::signal::windows::ctrl_c()?;
    Ok(async move {
        ctrl_c.recv().await;
    })
}

/// Serves until `shutdown` resolves, then drains for at most [`SHUTDOWN_GRACE`].
async fn serve(
    listener: TcpListener,
    router: Router,
    shutdown: impl Future<Output = ()>,
) -> Result<(), BoxError> {
    let mut server = http1::Builder::new();
    server
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_TIMEOUT);
    let connections = GracefulShutdown::new();
    let mut shutdown = std::pin::pin!(shutdown);

    loop {
        let (stream, peer) = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(err) => {
                    tracing::warn!(%err, "accept failed");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
            () = &mut shutdown => break,
        };

        let router = router.clone();
        let service =
            tower::service_fn(move |mut request: hyper::Request<hyper::body::Incoming>| {
                request.extensions_mut().insert(ConnectInfo(peer));
                router.clone().oneshot(request)
            });
        let connection =
            server.serve_connection(TokioIo::new(stream), TowerToHyperService::new(service));
        let connection = connections.watch(connection);
        tokio::spawn(async move {
            if let Err(err) = connection.await {
                tracing::debug!(%err, "connection error");
            }
        });
    }

    drop(listener);
    tracing::info!("Shutting down server gracefully...");
    tokio::time::timeout(SHUTDOWN_GRACE, connections.shutdown())
        .await
        .map_err(|_| "Server forced to shutdown: deadline exceeded".into())
}

/// Exit status 0 if `/healthz` on this host answers 200.
async fn healthcheck() -> ExitCode {
    let url = format!("http://127.0.0.1:{}/healthz", Config::load().port);
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build();
    let healthy = match client {
        Ok(client) => client
            .get(url)
            .send()
            .await
            .is_ok_and(|response| response.status().is_success()),
        Err(_) => false,
    };
    if healthy {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
