//! Pure streaming quote computation with live-pool drift.
//!
//! Expresses the per-tick quote production as a synchronous
//! `comp_cat_rs::effect::stream::Stream` so the logic is
//! unit-testable without a runtime, WebSocket, or mocks.
//!
//! The tokio WebSocket handler in [`crate::ws`] collects frames
//! from this stream and paces their emission with tokio timers;
//! `run` is called at the sync/async boundary inside the handler,
//! preserving the "delay run" pattern used elsewhere in the crate.
//!
//! # Drift model
//!
//! Each tick applies a deterministic, pure function of the tick
//! index and pool identifier to every pool's reserves, then
//! rebuilds the `PoolGraph` from the drifted pool set before
//! running `find_best_quote`.  The drift factor is bounded in
//! `[-0.5%, +0.5%]` per axis and is zero at tick 0, so the
//! stream's first frame matches the unperturbed quote while
//! subsequent frames vary by a few basis points.
//!
//! Keeping drift as a pure function of `tick` (rather than a
//! shared mutable pool table) avoids `Arc<Mutex<_>>` and lets
//! the stream remain a plain `Stream<RouterError, QuoteFrame>`
//! that can be tested without a runtime.
//!
//! Because the `pull` method on `Stream` is private in
//! `comp-cat-rs` 0.5.1, the handler collects all frames up front
//! via `take(n).collect().run()`; drifting per tick inside the
//! unfold closure is equivalent to a live-pool feed under this
//! collection strategy.

use std::sync::Arc;

use comp_cat_rs::effect::io::Io;
use comp_cat_rs::effect::stream::Stream;
use swaproute_domain::{Amount, Pool};
use swaproute_router::{find_best_quote, PoolGraph, RouterError};

use crate::dto::{ParsedQuoteRequest, QuoteResponse};

/// A single tick of the quote stream: the tick index paired with
/// the computed `QuoteResponse`.
pub type QuoteFrame = (usize, QuoteResponse);

/// Builds an infinite synchronous stream of `(index, quote)` frames
/// with tick-indexed pool drift applied to each frame.
///
/// The caller is expected to bound the stream via `take(n)` before
/// running it.  Each emitted frame rebuilds a fresh `PoolGraph`
/// from a drifted copy of `pools`, then re-runs `find_best_quote`,
/// so successive frames carry the small per-tick reserve
/// perturbations described in the module docs.
///
/// The pool slice must be `'static` because the unfold closure is
/// required to be `Send + Sync + 'static` by `Stream::unfold`.
#[must_use]
pub fn quote_stream(
    pools: &'static [Pool],
    parsed: &ParsedQuoteRequest,
) -> Stream<RouterError, QuoteFrame> {
    let token_in = parsed.token_in;
    let token_out = parsed.token_out;
    let amount_in = parsed.amount_in;
    let max_hops = parsed.max_hops;
    Stream::unfold(
        0usize,
        Arc::new(move |tick: usize| {
            Io::suspend(move || {
                let drifted: Vec<Pool> = pools.iter()
                    .map(|pool| drift_pool(pool, tick))
                    .collect();
                let graph = PoolGraph::build(drifted);
                find_best_quote(&graph, token_in, token_out, amount_in, max_hops)
                    .map(|quote| Some(((tick, QuoteResponse::from(&quote)), tick + 1)))
            })
        }),
    )
}

// ---------------------------------------------------------------------------
// Drift
// ---------------------------------------------------------------------------

/// Maximum single-axis drift, expressed in basis points away from 10 000.
///
/// A value of `50` means each reserve is scaled by a factor in
/// `[9 950, 10 050]`, i.e. a `±0.5%` perturbation, small enough
/// that route selection remains stable for the mock pool set.
const MAX_DRIFT_BPS: u128 = 50;

/// Returns a drifted copy of a pool with reserves scaled by a
/// tick-and-pool-dependent factor.
///
/// `tick == 0` yields an exact clone so the first frame of the
/// stream reports the baseline quote.
fn drift_pool(pool: &Pool, tick: usize) -> Pool {
    let pool_id_raw = pool.id().raw();
    let factor_a = drift_factor(pool_id_raw, tick, 0);
    let factor_b = drift_factor(pool_id_raw, tick, 1);
    Pool::new(
        pool.id(),
        pool.token_a(),
        pool.token_b(),
        Amount::new(scale(pool.reserve_a().raw(), factor_a)),
        Amount::new(scale(pool.reserve_b().raw(), factor_b)),
        *pool.curve(),
    )
}

/// Multiplies `raw` by `factor_bps / 10 000`, saturating on overflow.
///
/// For the mock pool set (largest reserve about `5 * 10^12`), the
/// intermediate product fits comfortably in `u128`, so the
/// saturation is purely defensive against unusually large reserves.
fn scale(raw: u128, factor_bps: u128) -> u128 {
    raw.saturating_mul(factor_bps) / 10_000
}

/// Produces a drift factor in basis points for a given pool, tick,
/// and reserve axis.
///
/// Returns `10 000` (an identity scale) at `tick == 0`.  For later
/// ticks, the offset cycles through `[0, 2 * MAX_DRIFT_BPS]` based
/// on a mixing hash of the pool id, tick, and axis, so the two
/// axes of the same pool drift independently.
fn drift_factor(pool_id: u64, tick: usize, axis: u64) -> u128 {
    let t = u128::try_from(tick).unwrap_or(0);
    if t == 0 {
        10_000
    } else {
        let p = u128::from(pool_id);
        let a = u128::from(axis);
        let cycle = 2 * MAX_DRIFT_BPS + 1;
        let offset = p.wrapping_mul(13)
            .wrapping_add(t.wrapping_mul(7))
            .wrapping_add(a.wrapping_mul(31))
            % cycle;
        10_000 - MAX_DRIFT_BPS + offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;
    use swaproute_domain::HopCount;

    fn leaked_pools() -> &'static [Pool] {
        static CELL: OnceLock<Vec<Pool>> = OnceLock::new();
        CELL.get_or_init(swaproute_mock::pools).as_slice()
    }

    fn sample_request() -> ParsedQuoteRequest {
        ParsedQuoteRequest {
            token_in: swaproute_mock::link(),
            token_out: swaproute_mock::dai(),
            amount_in: Amount::new(100_000_000),
            max_hops: HopCount::new(4),
        }
    }

    #[test]
    fn emits_requested_number_of_frames() -> Result<(), String> {
        let pools = leaked_pools();
        let frames = quote_stream(pools, &sample_request())
            .take(3)
            .collect()
            .run()
            .map_err(|e| format!("{e}"))?;
        assert_eq!(frames.len(), 3);
        Ok(())
    }

    #[test]
    fn frame_indices_are_sequential() -> Result<(), String> {
        let pools = leaked_pools();
        let frames = quote_stream(pools, &sample_request())
            .take(5)
            .collect()
            .run()
            .map_err(|e| format!("{e}"))?;
        let indices: Vec<usize> = frames.iter().map(|(i, _)| *i).collect();
        assert_eq!(indices, vec![0, 1, 2, 3, 4]);
        Ok(())
    }

    #[test]
    fn drift_causes_frames_to_diverge_after_tick_zero() -> Result<(), String> {
        let pools = leaked_pools();
        let frames = quote_stream(pools, &sample_request())
            .take(6)
            .collect()
            .run()
            .map_err(|e| format!("{e}"))?;
        let first = frames.first().ok_or("no frames")?.1.swap.amount_out.clone();
        let diverged = frames.iter()
            .skip(1)
            .any(|(_, q)| q.swap.amount_out != first);
        diverged
            .then_some(())
            .ok_or_else(|| "expected drift but all frames matched".to_owned())
    }

    #[test]
    fn drift_factor_is_identity_at_tick_zero() {
        assert_eq!(drift_factor(1, 0, 0), 10_000);
        assert_eq!(drift_factor(42, 0, 1), 10_000);
    }

    #[test]
    fn drift_factor_is_bounded() {
        let in_range = (1usize..=32).all(|tick| {
            (0u64..8).all(|pool_id| {
                (0u64..2).all(|axis| {
                    let f = drift_factor(pool_id, tick, axis);
                    (10_000 - MAX_DRIFT_BPS..=10_000 + MAX_DRIFT_BPS).contains(&f)
                })
            })
        });
        assert!(in_range);
    }

    #[test]
    fn empty_stream_on_zero_take() -> Result<(), String> {
        let pools = leaked_pools();
        let frames = quote_stream(pools, &sample_request())
            .take(0)
            .collect()
            .run()
            .map_err(|e| format!("{e}"))?;
        assert!(frames.is_empty());
        Ok(())
    }
}
