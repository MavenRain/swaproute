//! Postgres persistence for the swaproute routing engine.
//!
//! Provides a thin `QuoteRepo` wrapping `sqlx::PgPool` plus a
//! `QuoteRow` / `NewQuote` DTO pair for round-tripping historical
//! quotes through the `quote_log` table.
//!
//! sqlx is inherently async, so this crate does not wrap its
//! effects in comp-cat-rs `Io`.  The handlers in `swaproute-api`
//! call these methods directly via `.await`, matching the WebSocket
//! adapter's sync/async compromise.
//!
//! Queries are built with the string form of `sqlx::query_as` rather
//! than the `query!` macro, so the build does not require a live
//! database.  The tradeoff is that SQL typos surface at runtime.

pub mod error;
pub mod repo;
pub mod row;

pub use error::PersistError;
pub use repo::QuoteRepo;
pub use row::{NewQuote, QuoteRow};

pub use sqlx::PgPool;

/// Runs the embedded migrations against the given pool.
///
/// # Errors
///
/// Returns a [`PersistError::Migrate`] if any migration fails to
/// apply.
pub async fn migrate(pool: &PgPool) -> Result<(), PersistError> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(PersistError::from)
}
