//! Domain error types.

use crate::measure::{Amount, HopCount};
use crate::token::TokenId;

/// Errors produced by domain operations.
#[derive(Debug)]
pub enum Error {
    /// The computed swap output would exceed the pool's available reserves.
    ReserveDepleted {
        /// The amount that would have been output.
        output: Amount,
        /// The reserve actually available.
        available: Amount,
    },
    /// The input token does not match either token in the pool.
    TokenNotInPool {
        /// The token that was requested.
        token: TokenId,
        /// The pool's first token.
        pool_token_a: TokenId,
        /// The pool's second token.
        pool_token_b: TokenId,
    },
    /// A route must contain at least one hop.
    EmptyRoute,
    /// The route exceeds the allowed hop limit.
    HopLimitExceeded {
        /// The maximum allowed.
        max: HopCount,
        /// The actual number of hops.
        found: HopCount,
    },
    /// Split-route weights do not sum to exactly 10,000 basis points.
    WeightsNotNormalized {
        /// The actual sum of all weights.
        sum: u16,
    },
    /// An arithmetic operation overflowed during an AMM calculation.
    ArithmeticOverflow,
    /// A swap amount must be greater than zero.
    ZeroAmount,
    /// A fee value exceeds the maximum of 10,000 basis points.
    InvalidFee {
        /// The invalid fee value.
        bps: u16,
    },
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ReserveDepleted { output, available } =>
                write!(f, "swap output {output} exceeds available reserve {available}"),
            Self::TokenNotInPool { token, pool_token_a, pool_token_b } =>
                write!(f, "token {token} not in pool (has {pool_token_a}, {pool_token_b})"),
            Self::EmptyRoute =>
                write!(f, "route must contain at least one hop"),
            Self::HopLimitExceeded { max, found } =>
                write!(f, "route has {found}, max allowed is {max}"),
            Self::WeightsNotNormalized { sum } =>
                write!(f, "split weights must sum to 10000, got {sum}"),
            Self::ArithmeticOverflow =>
                write!(f, "arithmetic overflow in AMM calculation"),
            Self::ZeroAmount =>
                write!(f, "swap amount must be greater than zero"),
            Self::InvalidFee { bps } =>
                write!(f, "fee {bps} bps exceeds maximum of 10000"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ReserveDepleted { .. }
            | Self::TokenNotInPool { .. }
            | Self::EmptyRoute
            | Self::HopLimitExceeded { .. }
            | Self::WeightsNotNormalized { .. }
            | Self::ArithmeticOverflow
            | Self::ZeroAmount
            | Self::InvalidFee { .. } => None,
        }
    }
}
