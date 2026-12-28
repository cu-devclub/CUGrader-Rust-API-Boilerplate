//! Persistence adapter.
//!
//! [`ExampleRepository`] is an in-memory implementation and is what `main`
//! wires up. [`queries`] holds the typed Postgres queries to build a database
//! backed repository on.

pub mod queries;
mod repository;

pub use repository::{DbClient, ExampleRepository};
