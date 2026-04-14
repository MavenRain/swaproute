//! `QuoteRepo`: async read/write operations on `quote_log`.

use sqlx::PgPool;

use crate::error::PersistError;
use crate::row::{NewQuote, QuoteRow};

/// Repository for historical quote rows.
#[derive(Debug, Clone)]
pub struct QuoteRepo {
    pool: PgPool,
}

impl QuoteRepo {
    /// Wraps an existing `PgPool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Inserts one quote row and returns its generated id.
    ///
    /// # Errors
    ///
    /// Returns [`PersistError::Sqlx`] if the query fails.
    pub async fn insert(&self, params: &NewQuote) -> Result<i64, PersistError> {
        sqlx::query_as::<_, (i64,)>(
            "INSERT INTO quote_log \
             (token_in, token_out, amount_in, amount_out, \
              price_impact_bps, gas_estimate, status) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             RETURNING id",
        )
        .bind(params.token_in())
        .bind(params.token_out())
        .bind(params.amount_in())
        .bind(params.amount_out())
        .bind(params.price_impact_bps())
        .bind(params.gas_estimate())
        .bind(params.status())
        .fetch_one(&self.pool)
        .await
        .map(|(id,)| id)
        .map_err(PersistError::from)
    }

    /// Returns the most recent `limit` rows, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`PersistError::Sqlx`] if the query fails.
    pub async fn recent(&self, limit: i64) -> Result<Vec<QuoteRow>, PersistError> {
        sqlx::query_as::<_, QuoteRow>(
            "SELECT id, created_at, token_in, token_out, \
                    amount_in, amount_out, price_impact_bps, \
                    gas_estimate, status \
             FROM quote_log \
             ORDER BY created_at DESC, id DESC \
             LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(PersistError::from)
    }

    /// Returns the total number of rows in `quote_log`.
    ///
    /// # Errors
    ///
    /// Returns [`PersistError::Sqlx`] if the query fails.
    pub async fn count(&self) -> Result<i64, PersistError> {
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM quote_log")
            .fetch_one(&self.pool)
            .await
            .map(|(n,)| n)
            .map_err(PersistError::from)
    }
}
