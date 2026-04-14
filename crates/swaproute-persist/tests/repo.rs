//! Integration tests for `QuoteRepo`.
//!
//! These tests use the `sqlx::test` attribute, which spins up a fresh database
//! per test and runs migrations from `./migrations` automatically.
//! They therefore require `DATABASE_URL` to be set in the environment
//! and point at a Postgres server where the test user has permission
//! to create and drop databases.  Per the workspace's "no mocks for
//! the database" policy, there is no in-memory fallback.

use sqlx::PgPool;
use swaproute_domain::{
    Amount, GasEstimate, Hop, PoolId, PriceImpact, Quote, QuoteStatus, Route, RouteKind,
    SwapOutput, TokenId,
};
use swaproute_persist::{NewQuote, PersistError, QuoteRepo};

/// Test fixture error carrying a human-readable message, so tests
/// can use `?` through the domain and persist error types while
/// still surfacing a useful failure string via `Debug`.
struct TestError(String);

impl core::fmt::Debug for TestError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<PersistError> for TestError {
    fn from(err: PersistError) -> Self {
        Self(format!("persist error: {err}"))
    }
}

impl From<swaproute_domain::Error> for TestError {
    fn from(err: swaproute_domain::Error) -> Self {
        Self(format!("domain error: {err}"))
    }
}

fn sample_quote() -> Result<Quote, TestError> {
    let token_in = TokenId::new([0x01; 20]);
    let token_out = TokenId::new([0x02; 20]);
    let swap = SwapOutput::new(Amount::new(996_000), PriceImpact::new(15));
    let hop = Hop::new(PoolId::new(42), token_in, token_out);
    let route = RouteKind::Single(Route::new(vec![hop])?);
    Ok(Quote::new(
        token_in,
        token_out,
        swap,
        route,
        GasEstimate::new(120_000),
        QuoteStatus::Fresh,
    ))
}

fn sample_new_quote() -> Result<NewQuote, TestError> {
    NewQuote::from_quote(&sample_quote()?, Amount::new(1_000_000)).map_err(TestError::from)
}

#[sqlx::test]
#[ignore = "requires DATABASE_URL; run with: cargo test -p swaproute-persist -- --ignored"]
async fn insert_returns_positive_id(pool: PgPool) -> Result<(), TestError> {
    let repo = QuoteRepo::new(pool);
    let params = sample_new_quote()?;
    let id = repo.insert(&params).await?;
    assert!(id > 0, "expected positive id, got {id}");
    Ok(())
}

#[sqlx::test]
#[ignore = "requires DATABASE_URL; run with: cargo test -p swaproute-persist -- --ignored"]
async fn recent_returns_newest_first(pool: PgPool) -> Result<(), TestError> {
    let repo = QuoteRepo::new(pool);
    let first = repo.insert(&sample_new_quote()?).await?;
    let second = repo.insert(&sample_new_quote()?).await?;
    let third = repo.insert(&sample_new_quote()?).await?;
    let rows = repo.recent(10).await?;
    let ids: Vec<i64> = rows.iter().map(swaproute_persist::QuoteRow::id).collect();
    assert_eq!(ids, vec![third, second, first]);
    Ok(())
}

#[sqlx::test]
#[ignore = "requires DATABASE_URL; run with: cargo test -p swaproute-persist -- --ignored"]
async fn count_reflects_insertions(pool: PgPool) -> Result<(), TestError> {
    let repo = QuoteRepo::new(pool);
    assert_eq!(repo.count().await?, 0);
    repo.insert(&sample_new_quote()?).await?;
    repo.insert(&sample_new_quote()?).await?;
    assert_eq!(repo.count().await?, 2);
    Ok(())
}

#[sqlx::test]
#[ignore = "requires DATABASE_URL; run with: cargo test -p swaproute-persist -- --ignored"]
async fn recent_honors_limit(pool: PgPool) -> Result<(), TestError> {
    let repo = QuoteRepo::new(pool);
    let params = sample_new_quote()?;
    repo.insert(&params).await?;
    repo.insert(&params).await?;
    repo.insert(&params).await?;
    let rows = repo.recent(2).await?;
    assert_eq!(rows.len(), 2);
    Ok(())
}

#[sqlx::test]
#[ignore = "requires DATABASE_URL; run with: cargo test -p swaproute-persist -- --ignored"]
async fn row_round_trips_domain_values(pool: PgPool) -> Result<(), TestError> {
    let repo = QuoteRepo::new(pool);
    repo.insert(&sample_new_quote()?).await?;
    let rows = repo.recent(1).await?;
    let row = rows
        .first()
        .ok_or_else(|| TestError("expected one row".to_owned()))?;
    assert_eq!(row.amount_in(), "1000000");
    assert_eq!(row.amount_out(), "996000");
    assert_eq!(row.price_impact_bps(), 15);
    assert_eq!(row.gas_estimate(), 120_000);
    assert_eq!(row.status(), "fresh");
    assert_eq!(row.token_in(), format!("{}", TokenId::new([0x01; 20])));
    assert_eq!(row.token_out(), format!("{}", TokenId::new([0x02; 20])));
    Ok(())
}
