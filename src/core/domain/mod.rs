//! Pure domain logic: entities, validation and errors.

mod errors;
mod example;

pub use errors::{DomainError, ErrorKind};
pub use example::Example;
