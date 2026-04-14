//! Pool graph: adjacency-list topology and BFS route finding.

use std::collections::{HashMap, HashSet};
use swaproute_domain::route::{Hop, Route};
use swaproute_domain::{HopCount, Pool, PoolId, TokenId};

// ---------------------------------------------------------------------------
// Internal types
// ---------------------------------------------------------------------------

/// A directed edge in the pool graph: one pool traversal.
struct Edge {
    pool_id: PoolId,
    neighbor: TokenId,
}

/// A partial BFS path being explored.
struct PartialPath {
    hops: Vec<Hop>,
    visited: HashSet<TokenId>,
    current: TokenId,
}

impl PartialPath {
    fn new(start: TokenId) -> Self {
        Self {
            hops: Vec::new(),
            visited: [start].into_iter().collect(),
            current: start,
        }
    }

    /// Extends this path by one hop, producing a new path.
    /// The original path is borrowed, not consumed; the new path
    /// clones the accumulated hops and visited set.
    fn extend(&self, pool_id: PoolId, next_token: TokenId) -> Self {
        Self {
            hops: self.hops.iter().cloned()
                .chain(std::iter::once(Hop::new(pool_id, self.current, next_token)))
                .collect(),
            visited: self.visited.iter().copied()
                .chain(std::iter::once(next_token))
                .collect(),
            current: next_token,
        }
    }
}

// ---------------------------------------------------------------------------
// PoolGraph
// ---------------------------------------------------------------------------

/// An adjacency-list graph built from a set of liquidity pools.
///
/// Supports BFS route discovery and pool lookup by identifier.
pub struct PoolGraph {
    adjacency: HashMap<TokenId, Vec<Edge>>,
    pools: HashMap<PoolId, Pool>,
}

impl PoolGraph {
    /// Builds a pool graph from a list of pools.
    ///
    /// Each pool produces two directed edges (A to B and B to A).
    #[must_use]
    pub fn build(pools: Vec<Pool>) -> Self {
        let unique_tokens: HashSet<TokenId> = pools.iter()
            .flat_map(|p| [p.token_a(), p.token_b()])
            .collect();

        let adjacency: HashMap<TokenId, Vec<Edge>> = unique_tokens.into_iter()
            .map(|token| {
                let edges: Vec<Edge> = pools.iter()
                    .flat_map(|pool| {
                        [
                            (pool.token_a(), pool.token_b()),
                            (pool.token_b(), pool.token_a()),
                        ]
                        .into_iter()
                        .filter(|(from, _)| *from == token)
                        .map(|(_, to)| Edge { pool_id: pool.id(), neighbor: to })
                    })
                    .collect();
                (token, edges)
            })
            .collect();

        let pool_map = pools.into_iter()
            .map(|p| (p.id(), p))
            .collect();

        Self { adjacency, pools: pool_map }
    }

    /// Looks up a pool by its identifier.
    #[must_use]
    pub fn pool(&self, id: PoolId) -> Option<&Pool> {
        self.pools.get(&id)
    }

    /// Finds all simple routes from `token_in` to `token_out`
    /// with at most `max_hops` hops via breadth-first search.
    ///
    /// Routes are returned in BFS order (shorter routes first).
    /// Cycles are prevented by tracking visited tokens per path.
    #[must_use]
    pub fn find_routes(
        &self,
        token_in: TokenId,
        token_out: TokenId,
        max_hops: HopCount,
    ) -> Vec<Route> {
        let start = PartialPath::new(token_in);

        (0..max_hops.raw()).fold(
            (vec![start], Vec::<Route>::new()),
            |(frontier, found), _| {
                let expanded: Vec<PartialPath> = frontier.iter()
                    .flat_map(|path| {
                        self.adjacency.get(&path.current)
                            .map_or(&[][..], |v| v.as_slice())
                            .iter()
                            .filter(|edge| !path.visited.contains(&edge.neighbor))
                            .map(|edge| path.extend(edge.pool_id, edge.neighbor))
                    })
                    .collect();

                let new_found: Vec<Route> = found.into_iter()
                    .chain(
                        expanded.iter()
                            .filter(|path| path.current == token_out)
                            .filter_map(|path| Route::new(path.hops.clone()).ok())
                    )
                    .collect();

                let new_frontier: Vec<PartialPath> = expanded.into_iter()
                    .filter(|path| path.current != token_out)
                    .collect();

                (new_frontier, new_found)
            },
        ).1
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_indexes_all_tokens() {
        let graph = PoolGraph::build(swaproute_mock::pools());
        assert!(
            swaproute_mock::tokens().iter().all(|t| graph.adjacency.contains_key(t))
        );
    }

    #[test]
    fn direct_route_found() {
        let graph = PoolGraph::build(swaproute_mock::pools());
        let routes = graph.find_routes(
            swaproute_mock::weth(),
            swaproute_mock::usdc(),
            HopCount::new(3),
        );
        assert!(!routes.is_empty());
        assert!(routes.iter().any(|r| r.hops().len() == 1));
    }

    #[test]
    fn multi_hop_route_found() {
        let graph = PoolGraph::build(swaproute_mock::pools());
        // LINK -> DAI has no direct pool; must go through USDC or WETH
        let routes = graph.find_routes(
            swaproute_mock::link(),
            swaproute_mock::dai(),
            HopCount::new(3),
        );
        assert!(!routes.is_empty());
        assert!(routes.iter().all(|r| r.hops().len() >= 2));
    }

    #[test]
    fn unknown_token_yields_no_routes() {
        let graph = PoolGraph::build(swaproute_mock::pools());
        let unknown = TokenId::new([0xff; 20]);
        let routes = graph.find_routes(
            unknown,
            swaproute_mock::usdc(),
            HopCount::new(3),
        );
        assert!(routes.is_empty());
    }

    #[test]
    fn cycle_avoidance_prevents_revisiting_tokens() {
        let graph = PoolGraph::build(swaproute_mock::pools());
        let routes = graph.find_routes(
            swaproute_mock::weth(),
            swaproute_mock::usdc(),
            HopCount::new(4),
        );
        // Every route should visit each token at most once
        assert!(routes.iter().all(|route| {
            let tokens: Vec<TokenId> = std::iter::once(route.hops()[0].token_in())
                .chain(route.hops().iter().map(Hop::token_out))
                .collect();
            let unique: HashSet<TokenId> = tokens.iter().copied().collect();
            tokens.len() == unique.len()
        }));
    }
}
