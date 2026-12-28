//! Hexagonal (ports and adapters) REST API boilerplate.
//!
//! Dependencies point inwards: `adapter` -> `application` -> `core`. The
//! `core` module must never depend on axum, sqlx or reqwest.

pub mod adapter;
pub mod application;
pub mod config;
pub mod core;
