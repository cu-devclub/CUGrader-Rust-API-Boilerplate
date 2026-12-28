//! Cross cutting HTTP concerns.

mod logging;
pub mod metrics;
mod recovery;

pub use logging::log_requests;
pub use metrics::{Metrics, record_metrics};
pub use recovery::handle_panic;

/// Response marker: no route matched, so there is no route template.
#[derive(Clone, Copy)]
pub struct Unmatched;

/// Response marker: a trailing slash redirect. Like Gin, it is neither logged
/// nor counted.
#[derive(Clone, Copy)]
pub struct Redirected;
