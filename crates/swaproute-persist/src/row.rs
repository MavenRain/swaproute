//! Database row and insert-parameter types.
//!
//! `QuoteRow` mirrors a single row in `quote_log`; `NewQuote` is
//! the validated bundle of fields handed to `QuoteRepo::insert`.
//! Both types keep their fields private and expose read-only
//! accessors, in line with the workspace's "no public struct
//! fields" rule.

use chrono::{DateTime, Utc};
use sqlx::Row;
use sqlx::postgres::PgRow;
use swaproute_domain::quote::{Quote, QuoteStatus};
use swaproute_domain::Amount;

use crate::error::PersistError;

/// A row read from the `quote_log` table.
#[derive(Debug, Clone)]
pub struct QuoteRow {
    id: i64,
    created_at: DateTime<Utc>,
    token_in: String,
    token_out: String,
    amount_in: String,
    amount_out: String,
    price_impact_bps: i32,
    gas_estimate: i64,
    status: String,
}

impl QuoteRow {
    #[must_use]
    pub fn id(&self) -> i64 {
        self.id
    }

    #[must_use]
    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    #[must_use]
    pub fn token_in(&self) -> &str {
        &self.token_in
    }

    #[must_use]
    pub fn token_out(&self) -> &str {
        &self.token_out
    }

    #[must_use]
    pub fn amount_in(&self) -> &str {
        &self.amount_in
    }

    #[must_use]
    pub fn amount_out(&self) -> &str {
        &self.amount_out
    }

    #[must_use]
    pub fn price_impact_bps(&self) -> i32 {
        self.price_impact_bps
    }

    #[must_use]
    pub fn gas_estimate(&self) -> i64 {
        self.gas_estimate
    }

    #[must_use]
    pub fn status(&self) -> &str {
        &self.status
    }
}

impl sqlx::FromRow<'_, PgRow> for QuoteRow {
    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            created_at: row.try_get("created_at")?,
            token_in: row.try_get("token_in")?,
            token_out: row.try_get("token_out")?,
            amount_in: row.try_get("amount_in")?,
            amount_out: row.try_get("amount_out")?,
            price_impact_bps: row.try_get("price_impact_bps")?,
            gas_estimate: row.try_get("gas_estimate")?,
            status: row.try_get("status")?,
        })
    }
}

/// Validated insert parameters for `quote_log`.
#[derive(Debug, Clone)]
pub struct NewQuote {
    token_in: String,
    token_out: String,
    amount_in: String,
    amount_out: String,
    price_impact_bps: i32,
    gas_estimate: i64,
    status: String,
}

impl NewQuote {
    /// Builds a `NewQuote` from a domain `Quote` and the originating
    /// `amount_in` (which the domain `Quote` does not carry).
    ///
    /// # Errors
    ///
    /// Returns [`PersistError::ValueTooLarge`] if the price impact
    /// or gas estimate exceeds the signed column type's range.
    pub fn from_quote(quote: &Quote, amount_in: Amount) -> Result<Self, PersistError> {
        let price_impact_bps = i32::try_from(quote.swap().price_impact().raw())
            .map_err(|_| PersistError::ValueTooLarge { field: "price_impact_bps" })?;
        let gas_estimate = i64::try_from(quote.gas_estimate().raw())
            .map_err(|_| PersistError::ValueTooLarge { field: "gas_estimate" })?;
        Ok(Self {
            token_in: format!("{}", quote.token_in()),
            token_out: format!("{}", quote.token_out()),
            amount_in: amount_in.raw().to_string(),
            amount_out: quote.swap().amount_out().raw().to_string(),
            price_impact_bps,
            gas_estimate,
            status: status_tag(quote.status()).to_owned(),
        })
    }

    #[must_use]
    pub fn token_in(&self) -> &str {
        &self.token_in
    }

    #[must_use]
    pub fn token_out(&self) -> &str {
        &self.token_out
    }

    #[must_use]
    pub fn amount_in(&self) -> &str {
        &self.amount_in
    }

    #[must_use]
    pub fn amount_out(&self) -> &str {
        &self.amount_out
    }

    #[must_use]
    pub fn price_impact_bps(&self) -> i32 {
        self.price_impact_bps
    }

    #[must_use]
    pub fn gas_estimate(&self) -> i64 {
        self.gas_estimate
    }

    #[must_use]
    pub fn status(&self) -> &str {
        &self.status
    }
}

fn status_tag(status: QuoteStatus) -> &'static str {
    match status {
        QuoteStatus::Fresh => "fresh",
        QuoteStatus::Stale(_) => "stale",
        QuoteStatus::Expired => "expired",
    }
}
