//! Pure domain types and AMM math for the swaproute routing engine.
//!
//! This crate defines the core domain model for a DEX aggregator:
//! tokens, pools, AMM curves, routes, quotes, and the mathematical
//! functions that compute swap outputs.
//!
//! All types are immutable with private fields.  Construction goes
//! through validated associated functions.  No IO or side effects.

pub mod token;
pub mod measure;
pub mod pool;
pub mod error;
pub mod amm;
pub mod route;
pub mod quote;

pub use error::Error;
pub use token::TokenId;
pub use measure::{Amount, Bps, GasEstimate, HopCount, PriceImpact, Timestamp, Weight};
pub use pool::{CurveKind, Pool, PoolId};
pub use route::{Hop, Route, RouteKind, SplitLeg};
pub use quote::{Quote, QuoteStatus};
pub use amm::SwapOutput;
