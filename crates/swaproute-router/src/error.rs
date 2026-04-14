//! Router error types.

use swaproute_domain::{Error, PoolId, TokenId};

/// Errors produced by the routing engine.
#[derive(Debug)]
pub enum RouterError {
    /// An error from domain-level AMM math.
    Domain(Error),
    /// A hop references a pool not present in the graph.
    PoolNotFound {
        /// The missing pool identifier.
        pool_id: PoolId,
    },
    /// No valid route exists between the requested tokens.
    NoRouteFound {
        /// The input token.
        token_in: TokenId,
        /// The output token.
        token_out: TokenId,
    },
}

impl From<Error> for RouterError {
    fn from(err: Error) -> Self {
        Self::Domain(err)
    }
}

impl core::fmt::Display for RouterError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Domain(err) => write!(f, "{err}"),
            Self::PoolNotFound { pool_id } =>
                write!(f, "pool {pool_id} not found in graph"),
            Self::NoRouteFound { token_in, token_out } =>
                write!(f, "no route from {token_in} to {token_out}"),
        }
    }
}

impl std::error::Error for RouterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Domain(err) => Some(err),
            Self::PoolNotFound { .. }
            | Self::NoRouteFound { .. } => None,
        }
    }
}
