//! Swap routes: hops, split legs, and route kinds.

use crate::error::Error;
use crate::measure::Weight;
use crate::pool::PoolId;
use crate::token::TokenId;

/// A single step in a swap route: one pool traversal.
///
/// # Examples
///
/// ```
/// use swaproute_domain::{TokenId, PoolId};
/// use swaproute_domain::route::Hop;
///
/// let hop = Hop::new(
///     PoolId::new(1),
///     TokenId::new([0xaa; 20]),
///     TokenId::new([0xbb; 20]),
/// );
/// assert_eq!(hop.pool_id(), PoolId::new(1));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hop {
    pool_id: PoolId,
    token_in: TokenId,
    token_out: TokenId,
}

impl Hop {
    /// Creates a new hop.
    #[must_use]
    pub fn new(pool_id: PoolId, token_in: TokenId, token_out: TokenId) -> Self {
        Self { pool_id, token_in, token_out }
    }

    /// The pool traversed by this hop.
    #[must_use]
    pub fn pool_id(&self) -> PoolId {
        self.pool_id
    }

    /// The token sold into the pool.
    #[must_use]
    pub fn token_in(&self) -> TokenId {
        self.token_in
    }

    /// The token received from the pool.
    #[must_use]
    pub fn token_out(&self) -> TokenId {
        self.token_out
    }
}

/// An ordered sequence of hops forming a swap path.
///
/// Guaranteed to contain at least one hop (validated at construction).
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), String> {
/// use swaproute_domain::{TokenId, PoolId};
/// use swaproute_domain::route::{Hop, Route};
///
/// let hop = Hop::new(
///     PoolId::new(1),
///     TokenId::new([0xaa; 20]),
///     TokenId::new([0xbb; 20]),
/// );
/// let route = Route::new(vec![hop]).map_err(|e| format!("{e}"))?;
/// assert_eq!(route.hops().len(), 1);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    hops: Vec<Hop>,
}

impl Route {
    /// Creates a new route from a list of hops.
    ///
    /// # Errors
    ///
    /// Returns [`Error::EmptyRoute`] if `hops` is empty.
    pub fn new(hops: Vec<Hop>) -> Result<Self, Error> {
        if hops.is_empty() {
            Err(Error::EmptyRoute)
        } else {
            Ok(Self { hops })
        }
    }

    /// The hops in this route, in order.
    #[must_use]
    pub fn hops(&self) -> &[Hop] {
        &self.hops
    }
}

/// A single leg of a split route: a route with an associated weight.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), String> {
/// use swaproute_domain::{TokenId, PoolId, Weight};
/// use swaproute_domain::route::{Hop, Route, SplitLeg};
///
/// let hop = Hop::new(PoolId::new(1), TokenId::new([0xaa; 20]), TokenId::new([0xbb; 20]));
/// let route = Route::new(vec![hop]).map_err(|e| format!("{e}"))?;
/// let weight = Weight::new(7_000).ok_or("invalid weight")?;
/// let leg = SplitLeg::new(route, weight);
/// assert_eq!(leg.weight().raw(), 7_000);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitLeg {
    route: Route,
    weight: Weight,
}

impl SplitLeg {
    /// Creates a new split leg.
    #[must_use]
    pub fn new(route: Route, weight: Weight) -> Self {
        Self { route, weight }
    }

    /// The route for this leg.
    #[must_use]
    pub fn route(&self) -> &Route {
        &self.route
    }

    /// The fraction of the total input allocated to this leg.
    #[must_use]
    pub fn weight(&self) -> Weight {
        self.weight
    }
}

/// How a swap is routed: through a single path or split across multiple.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteKind {
    /// All input goes through one route.
    Single(Route),
    /// Input is split across multiple routes by weight.
    /// Weights are guaranteed to sum to exactly 10,000 bps.
    Split(Vec<SplitLeg>),
}

impl RouteKind {
    /// Creates a single-path route kind.
    #[must_use]
    pub fn single(route: Route) -> Self {
        Self::Single(route)
    }

    /// Creates a split-route kind.
    ///
    /// # Errors
    ///
    /// Returns [`Error::WeightsNotNormalized`] if the weights do not
    /// sum to exactly 10,000 basis points.
    pub fn split(legs: Vec<SplitLeg>) -> Result<Self, Error> {
        let sum = legs.iter()
            .map(|leg| leg.weight().raw())
            .try_fold(0u16, u16::checked_add)
            .ok_or(Error::WeightsNotNormalized { sum: u16::MAX })?;

        if sum == 10_000 {
            Ok(Self::Split(legs))
        } else {
            Err(Error::WeightsNotNormalized { sum })
        }
    }
}
