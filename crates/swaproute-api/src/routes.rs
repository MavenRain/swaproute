//! Axum route handlers and router construction.

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::Router;
use futures_util::future::OptionFuture;
use serde::{Deserialize, Serialize};
use swaproute_domain::quote::Quote;
use swaproute_domain::Amount;
use swaproute_persist::{NewQuote, PgPool, QuoteRepo};
use swaproute_router::{find_best_quote, PoolGraph};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::dto::{
    HistoryEntryDto, ParsedQuoteRequest, PoolDto, QuoteRequest, QuoteResponse, TokenDto,
    pools_dto, tokens_dto,
};
use crate::error::ApiError;
use crate::metrics::Metrics;
use crate::ws::ws_quotes;

/// Shared application state: a 'static reference to the pool graph.
///
/// Built once at startup via `Box::leak` to avoid `Arc`.
pub type AppState = &'static AppContext;

/// All shared state accessible to handlers.
pub struct AppContext {
    pub graph: PoolGraph,
    pub pools: Vec<swaproute_domain::Pool>,
    pub tokens: Vec<swaproute_domain::TokenId>,
    pub persist: Option<QuoteRepo>,
    pub metrics: Metrics,
}

impl AppContext {
    /// Builds the context from the mock pool set with no persistence.
    #[must_use]
    pub fn from_mock() -> Self {
        let pools = swaproute_mock::pools();
        let tokens: Vec<_> = swaproute_mock::tokens().to_vec();
        let graph = PoolGraph::build(pools.clone());
        Self { graph, pools, tokens, persist: None, metrics: Metrics::new() }
    }

    /// Builds the context from the mock pool set, backed by a
    /// live Postgres pool for the `/quote` log and `/history`
    /// endpoint.
    #[must_use]
    pub fn from_mock_with_db(pool: PgPool) -> Self {
        let pools = swaproute_mock::pools();
        let tokens: Vec<_> = swaproute_mock::tokens().to_vec();
        let graph = PoolGraph::build(pools.clone());
        Self {
            graph,
            pools,
            tokens,
            persist: Some(QuoteRepo::new(pool)),
            metrics: Metrics::new(),
        }
    }
}

/// Constructs the axum router with all endpoints wired up.
///
/// A permissive CORS layer is attached so the Elm dev frontend
/// (served from a different origin) can hit every endpoint without
/// preflight failures.  The API intentionally has no auth, so
/// permissive CORS is acceptable for this portfolio build.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/metrics", get(metrics))
        .route("/tokens", get(list_tokens))
        .route("/pools", get(list_pools))
        .route("/quote", post(quote))
        .route("/history", get(history))
        .route("/ws/quotes", get(ws_quotes))
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
        .with_state(state)
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct HealthBody {
    status: &'static str,
}

async fn health() -> (StatusCode, Json<HealthBody>) {
    (StatusCode::OK, Json(HealthBody { status: "ok" }))
}

/// Prometheus scrape endpoint.
///
/// Returns the current counter values in the text exposition
/// format, served as `text/plain; version=0.0.4; charset=utf-8`
/// so scrapers recognize the payload without content negotiation.
async fn metrics(State(ctx): State<AppState>) -> ([(axum::http::header::HeaderName, &'static str); 1], String) {
    (
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        ctx.metrics.render(),
    )
}

async fn list_tokens(State(ctx): State<AppState>) -> Json<Vec<TokenDto>> {
    Json(tokens_dto(&ctx.tokens, swaproute_mock::token_label))
}

async fn list_pools(State(ctx): State<AppState>) -> Json<Vec<PoolDto>> {
    Json(pools_dto(&ctx.pools))
}

async fn quote(
    State(ctx): State<AppState>,
    Json(req): Json<QuoteRequest>,
) -> Result<Json<QuoteResponse>, ApiError> {
    let parsed = ParsedQuoteRequest::try_from(req)
        .inspect_err(|_| ctx.metrics.record_quote_error())?;
    tracing::debug!(
        amount_in = %parsed.amount_in,
        max_hops = %parsed.max_hops,
        "quote request received"
    );
    let quote = find_best_quote(
        &ctx.graph,
        parsed.token_in,
        parsed.token_out,
        parsed.amount_in,
        parsed.max_hops,
    )
    .inspect_err(|_| ctx.metrics.record_quote_error())?;
    ctx.metrics.record_quote_success();
    tracing::info!(
        amount_out = %quote.swap().amount_out(),
        price_impact = %quote.swap().price_impact(),
        "quote resolved"
    );
    log_quote(ctx, &quote, parsed.amount_in).await;
    Ok(Json(QuoteResponse::from(&quote)))
}

/// Best-effort quote log: if a persistence layer is attached,
/// insert a row for this quote and ignore any failure so the
/// response path never fails because of logging.
async fn log_quote(ctx: AppState, quote: &Quote, amount_in: Amount) {
    let fut: OptionFuture<_> = ctx
        .persist
        .as_ref()
        .and_then(|repo| {
            NewQuote::from_quote(quote, amount_in)
                .ok()
                .map(|params| async move { repo.insert(&params).await.ok() })
        })
        .into();
    let _ = fut.await;
}

#[derive(Debug, Deserialize)]
struct HistoryParams {
    limit: Option<u16>,
}

async fn history(
    State(ctx): State<AppState>,
    Query(params): Query<HistoryParams>,
) -> Result<Json<Vec<HistoryEntryDto>>, ApiError> {
    let repo = ctx.persist.as_ref().ok_or(ApiError::PersistDisabled)?;
    let limit = i64::from(params.limit.unwrap_or(20).clamp(1, 100));
    repo.recent(limit)
        .await
        .map_err(ApiError::from)
        .map(|rows| Json(rows.iter().map(HistoryEntryDto::from).collect()))
}
