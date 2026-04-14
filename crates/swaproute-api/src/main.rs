//! swaproute-api: REST server entry point.
//!
//! Bootstrap is expressed as a `comp_cat_rs::effect::io::Io` computation
//! so that the pure "build graph, leak to 'static, start server" flow
//! is composed via combinators and `run` is called only at the outer
//! boundary of `main`.

use comp_cat_rs::effect::io::Io;
use futures_util::future::OptionFuture;
use std::net::{AddrParseError, SocketAddr};
use swaproute_api::{router, AppContext, AppState};
use swaproute_persist::{PersistError, PgPool};
use tracing_subscriber::EnvFilter;

/// Bootstrap errors surfaced from the `Io` pipeline.
#[derive(Debug)]
enum BootError {
    BadAddr(AddrParseError),
    Bind(std::io::Error),
    Serve(std::io::Error),
    Runtime(std::io::Error),
    DbConnect(PersistError),
    DbMigrate(PersistError),
}

impl core::fmt::Display for BootError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BadAddr(err) => write!(f, "invalid SWAPROUTE_ADDR: {err}"),
            Self::Bind(err) => write!(f, "failed to bind listener: {err}"),
            Self::Serve(err) => write!(f, "server error: {err}"),
            Self::Runtime(err) => write!(f, "failed to build tokio runtime: {err}"),
            Self::DbConnect(err) => write!(f, "failed to connect to database: {err}"),
            Self::DbMigrate(err) => write!(f, "failed to run migrations: {err}"),
        }
    }
}

impl std::error::Error for BootError {}

const DEFAULT_ADDR: &str = "0.0.0.0:3000";

fn main() {
    init_tracing()
        .flat_map(|()| resolve_addr())
        .flat_map(serve)
        .run()
        .unwrap_or_else(|err| {
            eprintln!("swaproute-api: {err}");
            std::process::exit(1);
        });
}

/// Installs a `tracing_subscriber` fmt layer as the global default.
///
/// The filter defaults to `info` for the workspace and `tower_http`
/// so request-level span events surface without being noisy; the
/// user may override via `RUST_LOG`.  A double-init (for instance
/// when the binary is embedded in an integration test) is treated
/// as success so the bootstrap stays idempotent.
fn init_tracing() -> Io<BootError, ()> {
    Io::suspend(|| {
        let filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,swaproute_api=debug"));
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(true)
            .try_init();
        Ok(())
    })
}

/// Reads `SWAPROUTE_ADDR` from the environment, falling back to
/// `0.0.0.0:3000` so the binary binds correctly inside a container.
fn resolve_addr() -> Io<BootError, SocketAddr> {
    Io::suspend(|| {
        std::env::var("SWAPROUTE_ADDR")
            .unwrap_or_else(|_| DEFAULT_ADDR.to_owned())
            .parse::<SocketAddr>()
            .map_err(BootError::BadAddr)
    })
}

/// Starts the tokio runtime, optionally connects to Postgres
/// (when `DATABASE_URL` is set) and runs migrations, leaks the
/// application context to `'static`, and serves the axum router.
///
/// Leaking the context is intentional: it lives for the entire
/// process lifetime, which avoids `Arc` while still allowing
/// axum handlers to hold a `'static` reference.  Tokio is
/// constructed fresh here rather than via `#[tokio::main]` so
/// that the surrounding bootstrap stays a pure `Io` pipeline
/// with `run` only at the outermost boundary.
fn serve(addr: SocketAddr) -> Io<BootError, ()> {
    Io::suspend(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(BootError::Runtime)?;

        runtime.block_on(async move {
            let maybe_pool = connect_pool().await?;
            let state: AppState = Box::leak(Box::new(
                maybe_pool.map_or_else(AppContext::from_mock, AppContext::from_mock_with_db),
            ));
            let listener = tokio::net::TcpListener::bind(addr).await
                .map_err(BootError::Bind)?;
            tracing::info!(%addr, "swaproute-api listening");
            axum::serve(listener, router(state)).await
                .map_err(BootError::Serve)
        })
    })
}

/// Connects to Postgres and runs migrations iff `DATABASE_URL`
/// is set; otherwise yields `None` so the API starts in its
/// in-memory, persistence-disabled mode.
async fn connect_pool() -> Result<Option<PgPool>, BootError> {
    OptionFuture::from(
        std::env::var("DATABASE_URL")
            .ok()
            .map(|url| async move {
                let pool = PgPool::connect(&url).await
                    .map_err(PersistError::from)
                    .map_err(BootError::DbConnect)?;
                swaproute_persist::migrate(&pool).await
                    .map_err(BootError::DbMigrate)?;
                tracing::info!("database connected, migrations applied");
                Ok::<_, BootError>(pool)
            }),
    )
    .await
    .transpose()
}
