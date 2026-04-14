//! Criterion benches for the router hot path.
//!
//! Exercises two operations that dominate request latency:
//!
//! * `PoolGraph::build` -- the per-frame cost when the WS stream
//!   drifts pool reserves and rebuilds the graph between ticks.
//! * `find_best_quote` -- the full quote path (BFS + evaluation +
//!   split search) for a multi-hop token pair.
//!
//! Run with `cargo bench -p swaproute-router`.  The harness is
//! disabled on purpose so criterion owns `main`.

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use swaproute_domain::{Amount, HopCount, Pool};
use swaproute_router::{find_best_quote, PoolGraph};

fn bench_pool_graph_build(c: &mut Criterion) {
    let pools: Vec<Pool> = swaproute_mock::pools();
    c.bench_function("pool_graph_build_mock_pools", |b| {
        b.iter(|| {
            let graph = PoolGraph::build(black_box(pools.clone()));
            black_box(graph);
        });
    });
}

fn bench_find_best_quote_multi_hop(c: &mut Criterion) {
    let graph = PoolGraph::build(swaproute_mock::pools());
    let token_in = swaproute_mock::link();
    let token_out = swaproute_mock::dai();
    let amount_in = Amount::new(100_000_000);
    let max_hops = HopCount::new(4);
    c.bench_function("find_best_quote_link_to_dai_4_hops", |b| {
        b.iter(|| {
            let quote = find_best_quote(
                black_box(&graph),
                black_box(token_in),
                black_box(token_out),
                black_box(amount_in),
                black_box(max_hops),
            );
            black_box(quote).ok();
        });
    });
}

fn bench_find_best_quote_direct(c: &mut Criterion) {
    let graph = PoolGraph::build(swaproute_mock::pools());
    let token_in = swaproute_mock::weth();
    let token_out = swaproute_mock::usdc();
    let amount_in = Amount::new(1_000_000);
    let max_hops = HopCount::new(2);
    c.bench_function("find_best_quote_weth_to_usdc_2_hops", |b| {
        b.iter(|| {
            let quote = find_best_quote(
                black_box(&graph),
                black_box(token_in),
                black_box(token_out),
                black_box(amount_in),
                black_box(max_hops),
            );
            black_box(quote).ok();
        });
    });
}

criterion_group!(
    benches,
    bench_pool_graph_build,
    bench_find_best_quote_multi_hop,
    bench_find_best_quote_direct
);
criterion_main!(benches);
