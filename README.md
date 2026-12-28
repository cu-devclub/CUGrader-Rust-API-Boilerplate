# Rust axum Hexagonal REST API Boilerplate

A production-ready, clean, and developer-friendly **REST API Boilerplate** in **Rust** using **axum** and **Hexagonal Architecture (Ports & Adapters)**.

This repository is intentionally designed to be completely generic and decoupled from any specific production business logic. It provides a clean starting point featuring a simple **Hello World** endpoint and a minimal **Example** resource so you can quickly build your own microservices.

---

## 📑 Table of Contents
1. [Architecture Overview](#-architecture-overview)
2. [Tech Stack](#-tech-stack)
3. [Key Design Patterns](#-key-design-patterns)
4. [Getting Started](#-getting-started)
5. [Directory Reference](#-directory-reference)
6. [Application & Request Flow](#-application--request-flow)
7. [Endpoints Reference](#-endpoints-reference)
8. [Make Commands](#-make-commands)
9. [Adding a New Feature (Tutorial)](#-adding-a-new-feature-tutorial)
10. [Pre-commit & Security Scans](#-pre-commit--security-scans)

---

## 🏛 Architecture Overview

This boilerplate follows **Hexagonal Architecture (Ports and Adapters)**:
* **Core Domain** lives at the center with zero framework dependencies (plain Rust types and rules).
* **Ports (traits)** define clear boundaries:
  - **Inbound (Driving) Ports**: Application use cases called by driving adapters (axum handlers).
  - **Outbound (Driven) Ports**: Traits describing external dependencies (Postgres database, external REST clients).
* **Adapters** implement or call ports:
  - **Inbound Adapters**: axum HTTP routing, middleware, request DTOs, HTML status template.
  - **Outbound Adapters**: Example repository and PostgreSQL queries (`sqlx`), external HTTP client with a circuit breaker.

```mermaid
flowchart TD
    subgraph DrivingAdapters["Inbound (Driving) Adapters"]
        HTTPClient["HTTP Client / Browser"] -->|REST / JSON| AxumRouter["axum Router & Middlewares<br/>(src/adapter/inbound/http)"]
        AxumRouter --> AxumHandler["HTTP Handlers<br/>(handler/example.rs)"]
    end

    subgraph HexagonCore["Hexagon Application Core"]
        InboundPort["Inbound Ports<br/>(core/port/inbound.rs)"]
        UseCase["Application Handlers (CQRS)<br/>(commands & queries)"]
        Domain["Pure Domain Entities<br/>(core/domain/example.rs)"]
        OutboundPort["Outbound Ports<br/>(core/port/outbound.rs)"]

        AxumHandler --> InboundPort
        InboundPort --> UseCase
        UseCase --> Domain
        UseCase --> OutboundPort
    end

    subgraph DrivenAdapters["Outbound (Driven) Adapters"]
        PostgresAdapter["Persistence Adapter<br/>(adapter/outbound/postgres)"]
        SampleAdapter["External REST Client Adapter<br/>(adapter/outbound/client/sample)"]

        OutboundPort -.->|Implements| PostgresAdapter
        OutboundPort -.->|Implements| SampleAdapter

        PostgresAdapter -.->|sqlx queries, not wired by default| PostgresDB[("PostgreSQL Database")]
        SampleAdapter -->|"HTTP / JSON (circuit breaker)"| ExtService["External Microservice"]
    end
```

> **The service stores data in memory by default.** `src/main.rs` wires the in-memory `ExampleRepository`, so it starts without a database and loses its data on restart. `DATABASE_URL` is loaded but not used by `main`. The typed Postgres queries in `adapter/outbound/postgres/queries.rs` are ready for a database backed repository.

---

## 🛠 Tech Stack

| Component | Technology | Purpose |
| :--- | :--- | :--- |
| **Language** | Rust 1.99.1 (edition 2024) | Compiled, memory-safe, type-safe programming language |
| **Runtime & HTTP** | [tokio](https://tokio.rs), [axum](https://github.com/tokio-rs/axum), [tower-http](https://github.com/tower-rs/tower-http) | Async runtime, web framework, middleware |
| **API Contract** | [OpenAPI 3.0](https://swagger.io/specification/) | Hand-maintained contract in `api/openapi/server/spec.yaml` |
| **Database & Queries** | PostgreSQL 17 + [sqlx](https://github.com/launchbadge/sqlx) | Pure SQL files executed through typed functions (runtime queries) |
| **Serialisation & Validation** | [serde](https://serde.rs), [validator](https://github.com/Keats/validator) | JSON and declarative field rules |
| **Errors** | [thiserror](https://github.com/dtolnay/thiserror) | Typed domain errors |
| **HTTP Client** | [reqwest](https://github.com/seanmonstar/reqwest) | Calls to external services (HTTPS included) |
| **Testing** | Built-in `cargo test` + [mockall](https://github.com/asomers/mockall) | Unit and router-level integration tests with trait mocks |
| **Metrics** | [prometheus](https://github.com/tikv/rust-prometheus) | Service latency, throughput, and error metrics |
| **Logging** | [tracing](https://github.com/tokio-rs/tracing) | Structured logs; filter with `RUST_LOG` |
| **Profiling** | [pprof](https://github.com/tikv/pprof-rs) | CPU profiles in pprof format (Unix) |
| **Code Quality** | rustfmt, clippy, [pre-commit](https://pre-commit.com/) | Automated git commit hygiene and linting checks |
| **Security Scanning** | [Trivy](https://trivy.dev/) | Vulnerability, misconfiguration, and secret scanning |

---

## 💡 Key Design Patterns

1. **Ports and Adapters**: All infrastructure is an adapter. You can swap the storage or the web framework without modifying domain entities.
2. **Dependency Inversion Principle (DIP)**: Use cases depend on port traits (`Arc<dyn Trait>`); adapters implement those traits.
3. **CQRS (Command Query Responsibility Segregation)**:
   - `commands/`: Write operations that modify state (e.g., `CreateExampleHandler`).
   - `queries/`: Read-only operations optimized for retrieval (e.g., `GetExampleHandler`).
4. **Circuit Breaker** (`adapter/outbound/client/breaker.rs`): Prevents cascading failures. It opens when at least 5 requests in a 10 s window have a failure ratio of 0.5 or more, stays open for 5 s, then admits 3 trial requests.
5. **Graceful Shutdown**: Catches `SIGINT` / `SIGTERM` and drains active requests for at most 5 seconds.

---

## 🚀 Getting Started

```bash
cargo run                  # listens on :8080, no database needed
curl localhost:8080/v1/hello?name=Developer
make compose-dev           # API with live reload + PostgreSQL in Docker
```

| Variable | Default |
| :--- | :--- |
| `PORT` | `8080` |
| `DATABASE_URL` | `postgres://postgres:postgres@localhost:5432/cugrader?sslmode=disable` |
| `EXTERNAL_SERVICE_URL` | `http://localhost:8081` |
| `RUST_LOG` | `info` |

An empty value counts as unset. The toolchain is pinned in `rust-toolchain.toml`.

**Platform notes.** Linux (and therefore Docker) is the primary target. On Windows the MSVC toolchain needs the Visual Studio Build Tools, and the `x86_64-pc-windows-gnu` toolchain needs a MinGW-w64 installation (`dlltool` and `as` on `PATH`). Without either, use Docker.

The development container polls for changes, so live reload also works with Docker Desktop on Windows.

---

## 📂 Directory Reference

```text
.
├── src/
│   ├── main.rs                             # Bootstrap, DI wiring, graceful shutdown
│   ├── lib.rs                              # Library root
│   ├── config/                             # Config loader (env variables with defaults)
│   │
│   ├── core/
│   │   ├── domain/                         # Pure domain logic (entities, validation, errors)
│   │   │   ├── example.rs                  # Sample domain model
│   │   │   └── errors.rs                   # DomainError and ErrorKind
│   │   └── port/                           # Decoupled port traits
│   │       ├── inbound.rs                  # Use case traits (called by axum handlers)
│   │       └── outbound.rs                 # Repository and external client traits
│   │
│   ├── application/                        # CQRS use case layer
│   │   ├── commands/                       # Write use cases (with their unit tests)
│   │   └── queries/                        # Read use cases
│   │
│   └── adapter/
│       ├── inbound/
│       │   └── http/                       # axum REST driving adapter
│       │       ├── dto/                    # Request/response structs with validation
│       │       ├── handler/                # HTTP controllers (example, health, hello)
│       │       ├── middleware/             # Metrics, logging, panic recovery
│       │       ├── view/                   # JSON rendering and the embedded health.html
│       │       └── router/                 # Routes, fallback, pprof, swagger
│       │
│       └── outbound/
│           ├── postgres/                   # In-memory repository and sqlx queries
│           └── client/
│               ├── breaker.rs              # Circuit breaker
│               └── sample/                 # Generic REST client
│
├── tests/                                  # Integration tests (router, client, Postgres)
├── api/openapi/server/spec.yaml            # OpenAPI 3.0 contract (embedded in the binary)
├── db/
│   ├── migrations/                         # SQL migration files (.up.sql / .down.sql)
│   ├── queries/examples.sql                # Source SQL queries
│   └── schema.sql                          # Source PostgreSQL schema
│
├── Cargo.toml / Cargo.lock                 # Dependencies
├── rust-toolchain.toml                     # Pinned compiler version
├── build.rs                                # Enables the Postgres tests when DATABASE_URL is set
├── Dockerfile                              # Multi-stage production container (Rust -> Debian slim)
├── Dockerfile.dev                          # Live-reload container with watchexec
├── compose.yaml                            # Local Docker Compose setup (API + PostgreSQL)
├── Makefile                                # Task automation (build, test, lint, security)
├── .pre-commit-config.yaml                 # Git hooks (rustfmt, clippy, trivy)
└── .trivyignore.yaml                       # Accepted scanner findings
```

---

## 🔄 Application & Request Flow

```mermaid
sequenceDiagram
    autonumber
    actor Client as HTTP Client
    participant Axum as axum Inbound Adapter<br/>(router)
    participant MW as Recovery, Logging & Metrics Middleware
    participant Handler as ExampleHandler<br/>(handler/example.rs)
    participant UC as CreateExampleHandler<br/>(application/commands)
    participant Domain as Example Entity<br/>(core/domain)
    participant Repo as ExampleRepository<br/>(adapter/outbound/postgres)
    participant Ext as External Client (circuit breaker)

    Client->>Axum: POST /v1/examples (JSON)
    Axum->>MW: Process Request
    MW->>Handler: Route to create()
    Handler->>Handler: Decode & validate DTO (serde, validator)
    Handler->>UC: execute(CreateExampleCommandDto)
    UC->>Domain: Example::new(name, description)
    Domain-->>UC: Validated Example
    UC->>Repo: create(&example)
    Repo-->>UC: Stored
    UC->>Ext: notify("created example <id>")
    Ext-->>UC: Result (failures are ignored)
    UC-->>Handler: Example
    Handler->>Handler: Map to DTO (ExampleResponse::from)
    Handler-->>Client: 201 Created (JSON)
```

---

## 📡 Endpoints Reference

### Boilerplate & Sample Routes

| Endpoint | Method | Description | Example Request / Query |
| :--- | :--- | :--- | :--- |
| **`/v1/hello`** | `GET` | Simple Hello World endpoint | `/v1/hello?name=Developer` |
| **`/v1/examples`** | `POST` | Creates an example item | `{"name": "Item 1", "description": "Sample"}` |
| **`/v1/examples`** | `GET` | Lists all example items (unordered) | `/v1/examples` |
| **`/v1/examples/:id`** | `GET` | Retrieves an example item by UUID | `/v1/examples/550e8400-e29b-41d4-a716-446655440000` |

`name` is required (1 to 255 characters, trimmed, not blank); `description` is optional (up to 1024 characters).

### Health & Observability Endpoints

| Endpoint | Method | Purpose | Response |
| :--- | :--- | :--- | :--- |
| **`/healthz`** | `GET` | **Liveness Probe**: Confirms process is running | `200 OK`: `{"status":"alive","time":"..."}` |
| **`/readyz`** | `GET` | **Readiness Probe**: Verifies database connection | `200 OK` or `503 Service Unavailable` |
| **`/health`** | `GET` | **Dashboard**: JSON for APIs, embedded HTML status card in browsers | JSON or HTML view |
| **`/metrics`** | `GET` | **Prometheus Metrics**: Request latency, status counts, in-flight requests | Prometheus text format |
| **`/debug/pprof/profile?seconds=N`** | `GET` | **CPU Profiling** (default 30 s, at most 60 s; `501` on non-Unix) | pprof protobuf |
| **`/swagger/`** | `GET` | **Swagger UI**: Interactive OpenAPI documentation | HTML UI |

```bash
go tool pprof 'http://localhost:8080/debug/pprof/profile?seconds=10'   # or any pprof viewer
```

Heap, goroutine, allocation, block, mutex, thread-create, trace, cmdline and symbol endpoints are **not provided**: they expose Go runtime internals that Rust has no equivalent for.

The profile endpoint and `/metrics` are unauthenticated. Do not expose them publicly.

---

## ⚡ Make Commands

Run `make help` to inspect available automation tasks:

```text
Usage:
  make <target>

Targets:
  help                 Display this help screen
  build                Build the release binary (target/release/cugrader-api)
  run                  Run the API service locally
  test                 Run all tests (Postgres tests run when DATABASE_URL is set)
  test-unit            Run unit tests only
  test-integration     Run integration tests only
  fmt                  Format the code
  lint                 Check formatting and run clippy
  trivy                Scan repository vulnerabilities and misconfigurations using Trivy
  pre-commit           Run all pre-commit hooks
  docker-build         Build the production Docker image
  compose-dev          Start Docker Compose services
  compose-down         Stop Docker Compose services and delete their volumes
  clean                Clean build artifacts
```

`make lint` needs the `clippy` and `rustfmt` components (`rustup component add clippy rustfmt`).

---

## 📖 Adding a New Feature (Tutorial)

Let's walk through adding a new resource: **Tasks (`tasks` table)**.

### Step 1: Database Table & SQL Queries

Append to `db/schema.sql`:

```sql
CREATE TABLE IF NOT EXISTS tasks (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    title VARCHAR(255) NOT NULL,
    completed BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

Create `db/queries/tasks.sql`:

```sql
-- name: CreateTask :one
INSERT INTO tasks (title) VALUES ($1) RETURNING id, title, completed;

-- name: ListTasks :many
SELECT id, title, completed FROM tasks ORDER BY created_at DESC;
```

### Step 2: Domain Entity & Outbound Port

Create `src/core/domain/task.rs`:

```rust
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: Uuid,
    pub title: String,
    pub completed: bool,
}
```

Add to `src/core/domain/mod.rs`:

```rust
mod task;
pub use task::Task;
```

Append to `src/core/port/outbound.rs`:

```rust
use crate::core::domain::Task;

#[cfg_attr(test, mockall::automock)]
#[async_trait]
pub trait TaskRepository: Send + Sync {
    async fn create(&self, task: &Task) -> Result<(), DomainError>;
    async fn list(&self) -> Result<Vec<Task>, DomainError>;
}
```

### Step 3: Outbound Adapter

Create `src/adapter/outbound/postgres/task_queries.rs`, the typed functions for your SQL:

```rust
use sqlx::{PgExecutor, Row, postgres::PgRow};

use super::queries::statement;
use crate::core::domain::Task;

const TASKS_SQL: &str = include_str!("../../../../db/queries/tasks.sql");

fn task(row: &PgRow) -> sqlx::Result<Task> {
    Ok(Task {
        id: row.try_get("id")?,
        title: row.try_get("title")?,
        completed: row.try_get("completed")?,
    })
}

pub async fn create_task(db: impl PgExecutor<'_>, title: &str) -> sqlx::Result<Task> {
    let row = sqlx::query(statement(TASKS_SQL, "CreateTask"))
        .bind(title)
        .fetch_one(db)
        .await?;
    task(&row)
}

pub async fn list_tasks(db: impl PgExecutor<'_>) -> sqlx::Result<Vec<Task>> {
    let rows = sqlx::query(statement(TASKS_SQL, "ListTasks"))
        .fetch_all(db)
        .await?;
    rows.iter().map(task).collect()
}
```

Create `src/adapter/outbound/postgres/task_repository.rs`. It is in memory, like the example repository; back it with `task_queries` and a `PgPool` when you want persistence:

```rust
use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;

use crate::core::domain::{DomainError, Task};
use crate::core::port::TaskRepository;

#[derive(Default)]
pub struct InMemoryTaskRepository {
    tasks: Mutex<Vec<Task>>,
}

#[async_trait]
impl TaskRepository for InMemoryTaskRepository {
    async fn create(&self, task: &Task) -> Result<(), DomainError> {
        self.tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(task.clone());
        Ok(())
    }

    async fn list(&self) -> Result<Vec<Task>, DomainError> {
        Ok(self
            .tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }
}
```

Add to `src/adapter/outbound/postgres/mod.rs`:

```rust
pub mod task_queries;
mod task_repository;
pub use task_repository::InMemoryTaskRepository;
```

### Step 4: Inbound Port & Application Command

Append to `src/core/port/inbound.rs`:

```rust
use crate::core::domain::Task;

#[async_trait]
pub trait CreateTaskUseCase: Send + Sync {
    async fn execute(&self, title: String) -> Result<Task, DomainError>;
}
```

Create `src/application/commands/create_task.rs`:

```rust
use std::sync::Arc;

use async_trait::async_trait;
use uuid::Uuid;

use crate::core::domain::{DomainError, Task};
use crate::core::port::{CreateTaskUseCase, TaskRepository};

pub struct CreateTaskHandler {
    repo: Arc<dyn TaskRepository>,
}

impl CreateTaskHandler {
    pub fn new(repo: Arc<dyn TaskRepository>) -> Self {
        Self { repo }
    }
}

#[async_trait]
impl CreateTaskUseCase for CreateTaskHandler {
    async fn execute(&self, title: String) -> Result<Task, DomainError> {
        let task = Task {
            id: Uuid::new_v4(),
            title,
            completed: false,
        };
        self.repo
            .create(&task)
            .await
            .map_err(|err| err.context("failed to persist task"))?;
        Ok(task)
    }
}
```

Add to `src/application/commands/mod.rs`:

```rust
mod create_task;
pub use create_task::CreateTaskHandler;
```

### Step 5: HTTP Handler

Create `src/adapter/inbound/http/handler/task.rs`:

```rust
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::adapter::inbound::http::view;
use crate::core::port::CreateTaskUseCase;

#[derive(Deserialize)]
pub struct CreateTaskRequest {
    title: String,
}

#[derive(Serialize)]
struct TaskResponse {
    id: Uuid,
    title: String,
    completed: bool,
}

pub struct TaskHandler {
    create_task: Arc<dyn CreateTaskUseCase>,
}

impl TaskHandler {
    pub fn new(create_task: Arc<dyn CreateTaskUseCase>) -> Self {
        Self { create_task }
    }

    pub async fn create(
        State(handler): State<Arc<Self>>,
        Json(request): Json<CreateTaskRequest>,
    ) -> Response {
        match handler.create_task.execute(request.title).await {
            Ok(task) => view::json(
                StatusCode::CREATED,
                &TaskResponse {
                    id: task.id,
                    title: task.title,
                    completed: task.completed,
                },
            ),
            Err(err) => view::error(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string()),
        }
    }
}
```

Add to `src/adapter/inbound/http/handler/mod.rs`:

```rust
mod task;
pub use task::TaskHandler;
```

### Step 6: Route Registration & DI Wiring

In `src/adapter/inbound/http/router/mod.rs`:

1. Change the handler import to `use super::handler::{ExampleHandler, HealthHandler, TaskHandler, hello};`
2. Add the parameter `tasks: Arc<TaskHandler>,` to `setup_router`, after `examples`.
3. Register the route after the line `let mut app = health_routes...`:

```rust
app = app.merge(
    Router::new()
        .route("/v1/tasks", post(TaskHandler::create))
        .with_state(tasks),
);
```

In `router/fallback.rs`, teach the trailing-slash redirect about it by replacing `return path == "/v1/examples";` with:

```rust
return matches!(path, "/v1/examples" | "/v1/tasks");
```

In `src/main.rs`, instantiate and pass the handler as the last argument of `setup_router`:

```rust
let task_handler = Arc::new(cugrader_api::adapter::inbound::http::handler::TaskHandler::new(
    Arc::new(cugrader_api::application::commands::CreateTaskHandler::new(Arc::new(
        cugrader_api::adapter::outbound::postgres::InMemoryTaskRepository::default(),
    ))),
));
```

In `tests/common/mod.rs`, add the same value as the last argument of `setup_router`.

### Step 7: Unit Testing with mockall

Append to `src/application/commands/create_task.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::port::MockTaskRepository;

    #[tokio::test]
    async fn creates_a_task() {
        let mut repo = MockTaskRepository::new();
        repo.expect_create().times(1).returning(|_| Ok(()));

        let task = CreateTaskHandler::new(Arc::new(repo))
            .execute("Sample Task".into())
            .await
            .unwrap();

        assert_eq!(task.title, "Sample Task");
    }
}
```

Run `cargo fmt` and `make test` to verify.

---

## 🔒 Pre-commit & Security Scans

Before committing code, verify quality gates:

```bash
# Run security vulnerability & secret scan
make trivy

# Run linter
make lint

# Run all pre-commit hooks
make pre-commit
```
