//! Axum REST API for the swaproute routing engine.
//!
//! Library entry point: exposes the router builder and shared
//! context so integration tests can exercise handlers without
//! spinning up a full TCP server.

pub mod dto;
pub mod error;
pub mod metrics;
pub mod routes;
pub mod stream;
pub mod ws;

pub use error::ApiError;
pub use metrics::Metrics;
pub use routes::{AppContext, AppState, router};
