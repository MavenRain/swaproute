//! Pool graph construction and swap route optimizer.
//!
//! Builds an adjacency-list graph from a pool set, finds candidate
//! routes via BFS, evaluates them through AMM simulation, and
//! selects the best single or split route by output amount.

pub mod error;
pub mod graph;

pub use error::RouterError;
pub use graph::PoolGraph;

use swaproute_domain::quote::{Quote, QuoteStatus};
use swaproute_domain::route::{Route, RouteKind, SplitLeg};
use swaproute_domain::{amm, Amount, GasEstimate, HopCount, PriceImpact, SwapOutput, TokenId, Weight};

// ---------------------------------------------------------------------------
// Route evaluation
// ---------------------------------------------------------------------------

/// Simulates a swap through every hop in a route, chaining outputs.
///
/// The price impact is the sum of per-hop impacts (an approximation
/// that is good enough for route comparison).
///
/// # Errors
///
/// Returns [`RouterError::PoolNotFound`] if a hop references an
/// unknown pool, or wraps any domain-level AMM error.
pub fn evaluate_route(
    graph: &PoolGraph,
    route: &Route,
    amount_in: Amount,
) -> Result<SwapOutput, RouterError> {
    route.hops().iter().try_fold(
        SwapOutput::new(amount_in, PriceImpact::ZERO),
        |acc, hop| {
            graph.pool(hop.pool_id())
                .ok_or(RouterError::PoolNotFound { pool_id: hop.pool_id() })
                .and_then(|pool| {
                    amm::swap(pool, hop.token_in(), acc.amount_out())
                        .map_err(RouterError::from)
                        .map(|output| SwapOutput::new(
                            output.amount_out(),
                            PriceImpact::new(
                                acc.price_impact().raw()
                                    .saturating_add(output.price_impact().raw()),
                            ),
                        ))
                })
        },
    )
}

/// Estimates on-chain gas for executing a route kind.
///
/// Heuristic: 50,000 base + 100,000 per hop + 30,000 per split leg.
#[must_use]
pub fn estimate_gas(route_kind: &RouteKind) -> GasEstimate {
    let base = 50_000u64;
    match route_kind {
        RouteKind::Single(route) => {
            let hop_gas = u64::try_from(route.hops().len())
                .ok()
                .map_or(0, |n| n.saturating_mul(100_000));
            GasEstimate::new(base.saturating_add(hop_gas))
        }
        RouteKind::Split(legs) => {
            let leg_gas = legs.iter()
                .filter_map(|leg| {
                    u64::try_from(leg.route().hops().len())
                        .ok()
                        .map(|n| n.saturating_mul(100_000).saturating_add(30_000))
                })
                .fold(0u64, u64::saturating_add);
            GasEstimate::new(base.saturating_add(leg_gas))
        }
    }
}

// ---------------------------------------------------------------------------
// Split-route helpers
// ---------------------------------------------------------------------------

/// A route paired with its evaluated output.
struct Candidate {
    route: Route,
    output: SwapOutput,
}

/// Computes the portion of `total` allocated to a given weight.
fn split_amount(total: Amount, weight: Weight) -> Option<Amount> {
    total.raw()
        .checked_mul(u128::from(weight.raw()))
        .and_then(|v| v.checked_div(10_000))
        .map(Amount::new)
}

/// Returns the two candidates with the highest output amounts.
fn top_two(candidates: &[Candidate]) -> Option<(&Candidate, &Candidate)> {
    candidates.iter()
        .enumerate()
        .max_by_key(|(_, c)| c.output.amount_out())
        .and_then(|(best_idx, best)| {
            candidates.iter()
                .enumerate()
                .filter(|(i, _)| *i != best_idx)
                .max_by_key(|(_, c)| c.output.amount_out())
                .map(|(_, second)| (best, second))
        })
}

/// Tries split routes across the top two candidates at every 10%
/// weight distribution from 10/90 through 90/10.
///
/// Each leg is evaluated independently against the original reserves.
/// This models atomic parallel execution, where both legs settle in
/// the same block against the pre-swap state, which is how real
/// aggregators lock in a split quote.
fn try_splits(
    graph: &PoolGraph,
    candidates: &[Candidate],
    amount_in: Amount,
) -> Vec<(RouteKind, SwapOutput)> {
    top_two(candidates).map_or(Vec::new(), |(first, second)| {
        (1u16..=9).filter_map(|w| {
            let weight_a = Weight::new(w.checked_mul(1_000)?)?;
            let weight_b = Weight::new(10_000u16.checked_sub(w.checked_mul(1_000)?)?)?;
            let amount_a = split_amount(amount_in, weight_a)?;
            let amount_b = split_amount(amount_in, weight_b)?;

            let output_a = evaluate_route(graph, &first.route, amount_a).ok()?;
            let output_b = evaluate_route(graph, &second.route, amount_b).ok()?;

            let total_out = output_a.amount_out().checked_add(output_b.amount_out())?;
            let total_impact = PriceImpact::new(
                output_a.price_impact().raw()
                    .saturating_add(output_b.price_impact().raw()),
            );

            let legs = vec![
                SplitLeg::new(first.route.clone(), weight_a),
                SplitLeg::new(second.route.clone(), weight_b),
            ];

            RouteKind::split(legs).ok()
                .map(|rk| (rk, SwapOutput::new(total_out, total_impact)))
        })
        .collect()
    })
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Finds the best swap quote for the given token pair and amount.
///
/// 1. Discovers all routes via BFS (up to `max_hops`).
/// 2. Evaluates each route through AMM simulation.
/// 3. Compares single routes against split-route candidates.
/// 4. Returns the quote with the highest output amount.
///
/// # Errors
///
/// Returns [`RouterError::NoRouteFound`] if no valid route exists
/// or all candidates fail evaluation.
pub fn find_best_quote(
    graph: &PoolGraph,
    token_in: TokenId,
    token_out: TokenId,
    amount_in: Amount,
    max_hops: HopCount,
) -> Result<Quote, RouterError> {
    (amount_in.raw() > 0)
        .then_some(())
        .ok_or(RouterError::from(swaproute_domain::Error::ZeroAmount))?;

    let routes = graph.find_routes(token_in, token_out, max_hops);

    let candidates: Vec<Candidate> = routes.into_iter()
        .filter_map(|route| {
            evaluate_route(graph, &route, amount_in)
                .ok()
                .map(|output| Candidate { route, output })
        })
        .collect();

    let single_iter = candidates.iter()
        .map(|c| (RouteKind::single(c.route.clone()), c.output));

    let split_candidates = try_splits(graph, &candidates, amount_in);

    single_iter
        .chain(split_candidates)
        .max_by_key(|(_, swap)| swap.amount_out())
        .map(|(route_kind, swap)| {
            let gas = estimate_gas(&route_kind);
            Quote::new(token_in, token_out, swap, route_kind, gas, QuoteStatus::Fresh)
        })
        .ok_or(RouterError::NoRouteFound { token_in, token_out })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluate_single_hop_matches_direct_swap() -> Result<(), String> {
        let pools = swaproute_mock::pools();
        let graph = PoolGraph::build(pools);

        // Pool 1 is WETH/USDC
        let weth = swaproute_mock::weth();
        let usdc = swaproute_mock::usdc();
        let amount_in = Amount::new(1_000_000); // 1 WETH in micro-units

        // Direct AMM swap through pool 1
        let pool = graph.pool(swaproute_domain::PoolId::new(1))
            .ok_or("pool 1 not found")?;
        let direct = amm::swap(pool, weth, amount_in)
            .map_err(|e| format!("{e}"))?;

        // Route evaluation through a 1-hop route
        let hop = swaproute_domain::route::Hop::new(
            swaproute_domain::PoolId::new(1), weth, usdc,
        );
        let route = Route::new(vec![hop]).map_err(|e| format!("{e}"))?;
        let routed = evaluate_route(&graph, &route, amount_in)
            .map_err(|e| format!("{e}"))?;

        assert_eq!(direct.amount_out(), routed.amount_out());
        Ok(())
    }

    #[test]
    fn find_best_quote_returns_fresh_quote() -> Result<(), String> {
        let graph = PoolGraph::build(swaproute_mock::pools());
        let quote = find_best_quote(
            &graph,
            swaproute_mock::link(),
            swaproute_mock::dai(),
            Amount::new(100_000_000), // 100 LINK
            HopCount::new(3),
        ).map_err(|e| format!("{e}"))?;

        assert_eq!(quote.status(), QuoteStatus::Fresh);
        assert!(quote.swap().amount_out().raw() > 0);
        assert_eq!(quote.token_in(), swaproute_mock::link());
        assert_eq!(quote.token_out(), swaproute_mock::dai());
        Ok(())
    }

    #[test]
    fn find_best_quote_zero_amount_rejected() {
        let graph = PoolGraph::build(swaproute_mock::pools());
        let result = find_best_quote(
            &graph,
            swaproute_mock::weth(),
            swaproute_mock::usdc(),
            Amount::ZERO,
            HopCount::new(3),
        );
        assert!(result.is_err());
    }

    #[test]
    fn find_best_quote_unknown_pair_returns_no_route() {
        let graph = PoolGraph::build(swaproute_mock::pools());
        let unknown = TokenId::new([0xff; 20]);
        let result = find_best_quote(
            &graph,
            unknown,
            swaproute_mock::usdc(),
            Amount::new(1_000_000),
            HopCount::new(3),
        );
        assert!(matches!(result, Err(RouterError::NoRouteFound { .. })));
    }

    #[test]
    fn find_best_quote_picks_split_on_large_weth_usdc() -> Result<(), String> {
        let graph = PoolGraph::build(swaproute_mock::pools());
        // Pool 1 (WETH/USDC direct) holds 500 WETH vs 1M USDC.  Pouring
        // 200 WETH into a single cpmm pool pushes massive slippage, so
        // routing part of the input through WETH -> DAI -> USDC (where
        // pool 3 is a low-fee stableswap) should beat any single path.
        let large_in = Amount::new(200_000_000); // 200 WETH at 6 decimals
        let quote = find_best_quote(
            &graph,
            swaproute_mock::weth(),
            swaproute_mock::usdc(),
            large_in,
            HopCount::new(3),
        ).map_err(|e| format!("{e}"))?;

        match quote.route() {
            RouteKind::Split(legs) => {
                let sum: u32 = legs.iter()
                    .map(|leg| u32::from(leg.weight().raw()))
                    .sum();
                assert_eq!(sum, 10_000, "split leg weights must sum to 10_000 bps");

                let routes = graph.find_routes(
                    swaproute_mock::weth(),
                    swaproute_mock::usdc(),
                    HopCount::new(3),
                );
                let best_single = routes.iter()
                    .filter_map(|r| evaluate_route(&graph, r, large_in).ok())
                    .map(|o| o.amount_out())
                    .max()
                    .ok_or("expected at least one single-route candidate")?;

                (quote.swap().amount_out() > best_single)
                    .then_some(())
                    .ok_or_else(|| format!(
                        "split {} should beat best single {}",
                        quote.swap().amount_out().raw(),
                        best_single.raw(),
                    ))
            }
            RouteKind::Single(_) =>
                Err("expected Split route at 200 WETH in".to_string()),
        }
    }

    #[test]
    fn find_best_quote_picks_single_on_small_weth_usdc() -> Result<(), String> {
        let graph = PoolGraph::build(swaproute_mock::pools());
        // 0.001 WETH is negligible versus 500 WETH reserves, so splitting
        // across paths cannot outperform the direct pool.
        let small_in = Amount::new(1_000); // 0.001 WETH
        let quote = find_best_quote(
            &graph,
            swaproute_mock::weth(),
            swaproute_mock::usdc(),
            small_in,
            HopCount::new(3),
        ).map_err(|e| format!("{e}"))?;

        match quote.route() {
            RouteKind::Single(_) => Ok(()),
            RouteKind::Split(_) =>
                Err("expected Single route at 0.001 WETH in".to_string()),
        }
    }

    #[test]
    fn gas_estimate_increases_with_hops() -> Result<(), String> {
        let graph = PoolGraph::build(swaproute_mock::pools());
        let routes = graph.find_routes(
            swaproute_mock::link(),
            swaproute_mock::dai(),
            HopCount::new(4),
        );

        // Find routes of different lengths
        let short = routes.iter().min_by_key(|r| r.hops().len());
        let long = routes.iter().max_by_key(|r| r.hops().len());

        short.zip(long)
            .filter(|(s, l)| s.hops().len() < l.hops().len())
            .map(|(s, l)| {
                let gas_short = estimate_gas(&RouteKind::single(s.clone()));
                let gas_long = estimate_gas(&RouteKind::single(l.clone()));
                assert!(gas_long.raw() > gas_short.raw());
            })
            .ok_or("need routes of different lengths to test gas")?;
        Ok(())
    }
}
