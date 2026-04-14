# swaproute

A DEX aggregator routing engine: finds optimal swap paths across multiple
AMM liquidity pools (constant-product, stableswap) and streams live quote
updates to a browser client.  Rust backend, Elm frontend, Postgres log.

This is a portfolio project.  Every piece of it is written to the
functional, type-driven style described in `CLAUDE.md`: newtypes for
every domain primitive, sum types for every state machine, hand-rolled
`Error` enums, no `unwrap`, no `mut`, no `for`/`loop`, no `dyn`, no
public struct fields, and effectful code composed through
[`comp-cat-rs`](https://crates.io/crates/comp-cat-rs) with `run` called
only at the outermost boundary.

## Architecture

```
crates/
  swaproute-domain/    Pure domain types + AMM math (no IO, no comp-cat-rs)
  swaproute-mock/      Seed pools + tokens for the demo
  swaproute-router/    Graph construction + BFS route search + split routing
  swaproute-persist/   sqlx Postgres quote log (QuoteRepo, migrations)
  swaproute-api/       axum REST + WebSocket server (Io-based bootstrap)
  swaproute-cli/       CLI demo that exercises the router directly
ui/                    Elm 0.19 SPA (ports to JS for WebSocket)
```

Dependencies only flow downward: `domain` has no siblings as deps;
`router` depends on `domain`; `persist` depends on `domain`; `api`
depends on `domain`, `mock`, `router`, and `persist`.

### Why this shape

- **Domain crate is pure.**  No serde, no tokio, no sqlx.  That keeps
  AMM invariants unit-testable under proptest without pulling a runtime.
- **Effects live in `Io`/`Stream`.**  The api bootstrap is a single
  `Io` pipeline; the WS handler runs a pure `Stream<QuoteFrame>` and
  only enters async land at the socket send.
- **Persistence is optional.**  The api starts with no database if
  `DATABASE_URL` is unset; `/history` returns 503 and `/quote` skips
  logging.  This keeps the demo runnable on a fresh clone.

## Endpoints

| Method | Path            | Purpose                                                 |
|--------|-----------------|---------------------------------------------------------|
| GET    | `/health`       | Liveness probe (`{"status":"ok"}`)                      |
| GET    | `/metrics`      | Prometheus text exposition of quote + WS counters       |
| GET    | `/tokens`       | Seed token list with labels                             |
| GET    | `/pools`        | Seed pool list with curves and reserves                 |
| POST   | `/quote`        | One-shot best-route quote; logged to `quote_log` if DB  |
| GET    | `/history`      | Recent quotes (requires `DATABASE_URL`)                 |
| GET    | `/ws/quotes`    | WebSocket: streams N paced quote frames, then closes    |

## Quickstart

### Native

```bash
# backend (no DB, persistence endpoints return 503)
cargo run -p swaproute-api

# backend with Postgres
export DATABASE_URL=postgres://swaproute:swaproute@localhost:5432/swaproute
cargo run -p swaproute-api

# frontend
cd ui && elm make src/Main.elm --output=dist/main.js && open index.html
```

The api honours two environment variables:

- `SWAPROUTE_ADDR` (default `0.0.0.0:3000`)
- `DATABASE_URL` (optional; when set, migrations run on startup)

### Docker

```bash
docker compose up --build
```

That brings up `postgres`, `api` (on `localhost:3000`), and `ui` (on
`localhost:8080`).  The browser hits the api directly at `127.0.0.1:3000`,
which is the default baked into `ui/index.html`.

## Testing

```bash
# pure + router + api tests (no DB required)
cargo test --workspace

# persist integration tests (require a running Postgres)
export DATABASE_URL=postgres://swaproute:swaproute@localhost:5432/swaproute
cargo test -p swaproute-persist -- --ignored

# lint
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets

# router benches (criterion)
cargo bench -p swaproute-router
```

Indicative numbers on an M2 MacBook Pro against the mock pool set
(release build, criterion 0.5, medians from 100 samples):

| Bench                                | Median   |
|--------------------------------------|----------|
| `pool_graph_build_mock_pools`        | 1.15 µs  |
| `find_best_quote_weth_to_usdc_2_hops`| 158 µs   |
| `find_best_quote_link_to_dai_4_hops` | 193 µs   |

The `swaproute-persist` tests use `#[sqlx::test]`, which creates a
fresh database per test from `crates/swaproute-persist/migrations/`.
They are `#[ignore]` by default so the main suite stays hermetic.

## Design notes

- **`AppState` is a leaked `&'static AppContext`.**  The context lives
  for the whole process, so `Box::leak` is a cleaner fit than `Arc`
  given the rest of the style.
- **Quote logging is best-effort.**  `log_quote` composes the optional
  repo via `OptionFuture` + `and_then` instead of `if let`/`match` on
  `Option`, so failures never surface to the client.
- **The WS handler is the only place we touch `mut`.**  `axum`'s
  `WebSocket` demands `&mut self` for `send`/`recv`; the mutation is
  confined to small helper scopes and callers re-bind the returned
  socket immutably.  The rationale is documented at the top of
  `crates/swaproute-api/src/ws.rs`.
- **No `query!` macro.**  `swaproute-persist` uses string-form
  `query_as` so `cargo build` doesn't need a live database.  SQL typos
  surface at runtime; in exchange, the crate compiles offline.
- **Split routing is an explicit search, not an afterthought.**
  `find_best_quote` collects every single-path candidate via BFS, then
  asks `try_splits` to enumerate 2-way splits over the top two paths at
  every 10% weight step from 10/90 through 90/10.  The winner is
  whichever candidate (single or split) has the highest `amount_out`.
  Each split leg is evaluated against the original reserves, which is
  correct for atomic parallel execution (both legs settle in the same
  block against the same pre-swap state).  Small inputs always pick
  `Single`; large inputs on pairs with two comparably-priced paths
  (e.g. 200 WETH -> USDC across the direct cpmm pool and the
  WETH -> DAI -> USDC route via the low-fee stableswap) pick `Split`.
- **Live-pool drift is a pure function of tick.**  The WS quote
  stream rebuilds the `PoolGraph` from a drifted copy of the pool set
  at each tick, where drift is a deterministic `fn(pool_id, tick, axis)
  -> bps` in `[-0.5%, +0.5%]`.  Tick 0 is the identity, so the first
  frame matches a one-shot quote.  No shared mutable state, no
  `Arc<Mutex<_>>`, no background task.
- **Observability via `tracing` + `tower-http`.**  `main` installs a
  `tracing_subscriber::fmt` layer (filter defaults to
  `info,tower_http=info,swaproute_api=debug`, override via `RUST_LOG`).
  The axum router wraps every request in `TraceLayer::new_for_http`
  and the `/quote` handler emits a structured `quote resolved` event
  carrying `amount_out` and `price_impact`.
- **In-process Prometheus counters.**  `Metrics` holds `AtomicU64`
  counters on the leaked `AppContext` (no `Arc`, no `Mutex`), and
  `/metrics` renders them in the text exposition format by hand.  The
  `metrics`/`prometheus` crates are intentionally avoided because they
  route through `dyn` global recorders that conflict with the
  workspace's static-dispatch style.

## License

Dual MIT OR Apache-2.0.
