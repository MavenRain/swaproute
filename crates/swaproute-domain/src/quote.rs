//! Swap quotes: the result of route evaluation.

use crate::amm::SwapOutput;
use crate::measure::{GasEstimate, Timestamp};
use crate::route::RouteKind;
use crate::token::TokenId;

/// Whether a quote is still usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteStatus {
    /// The quote was just computed and is current.
    Fresh,
    /// The quote is aging; pool state may have changed since `last_valid`.
    Stale(Timestamp),
    /// The quote is no longer usable.
    Expired,
}

/// A fully evaluated swap quote: route, amounts, impact, and gas estimate.
///
/// Produced by the router (not by domain math directly), but defined
/// here so all domain types live in one crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    token_in: TokenId,
    token_out: TokenId,
    swap: SwapOutput,
    route: RouteKind,
    gas_estimate: GasEstimate,
    status: QuoteStatus,
}

impl Quote {
    /// Creates a new quote.
    #[must_use]
    pub fn new(
        token_in: TokenId,
        token_out: TokenId,
        swap: SwapOutput,
        route: RouteKind,
        gas_estimate: GasEstimate,
        status: QuoteStatus,
    ) -> Self {
        Self { token_in, token_out, swap, route, gas_estimate, status }
    }

    /// The input token.
    #[must_use]
    pub fn token_in(&self) -> TokenId {
        self.token_in
    }

    /// The output token.
    #[must_use]
    pub fn token_out(&self) -> TokenId {
        self.token_out
    }

    /// The swap output (amount and price impact).
    #[must_use]
    pub fn swap(&self) -> &SwapOutput {
        &self.swap
    }

    /// The route used for this quote.
    #[must_use]
    pub fn route(&self) -> &RouteKind {
        &self.route
    }

    /// The estimated gas cost.
    #[must_use]
    pub fn gas_estimate(&self) -> GasEstimate {
        self.gas_estimate
    }

    /// The freshness status of this quote.
    #[must_use]
    pub fn status(&self) -> QuoteStatus {
        self.status
    }
}
