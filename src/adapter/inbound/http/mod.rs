//! axum driving adapter.

pub mod dto;
pub mod handler;
pub mod middleware;
pub mod router;
pub mod view;

pub use router::{REQUEST_TIMEOUT, RouterConfig, setup_router};
