//! Pool identification, curve parameterization, and pool state.

use crate::measure::{Amount, Bps};
use crate::token::TokenId;

/// A unique pool identifier.
///
/// # Examples
///
/// ```
/// use swaproute_domain::PoolId;
///
/// let id = PoolId::new(42);
/// assert_eq!(id.raw(), 42);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PoolId(u64);

impl PoolId {
    /// Creates a new pool identifier.
    #[must_use]
    pub fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the raw numeric identifier.
    #[must_use]
    pub fn raw(self) -> u64 {
        self.0
    }
}

impl core::fmt::Display for PoolId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "pool#{}", self.0)
    }
}

/// The pricing curve used by a pool.
///
/// Each variant carries only the curve-specific parameters;
/// reserves live on [`Pool`] since every pool has them regardless
/// of curve type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveKind {
    /// Uniswap V2-style `x * y = k` with a flat fee.
    ConstantProduct {
        /// Fee charged on each swap, in basis points.
        fee: Bps,
    },
    /// Curve-style stableswap with an amplification coefficient.
    StableSwap {
        /// Amplification parameter controlling curvature.
        /// Higher values push the curve toward constant-sum (1:1).
        amplification: u64,
        /// Fee charged on each swap, in basis points.
        fee: Bps,
    },
}

/// A liquidity pool holding two token reserves and a pricing curve.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), String> {
/// use swaproute_domain::{Pool, PoolId, TokenId, Amount, Bps, CurveKind};
///
/// let fee = Bps::new(30).ok_or("invalid fee")?;
/// let pool = Pool::new(
///     PoolId::new(1),
///     TokenId::new([0xaa; 20]),
///     TokenId::new([0xbb; 20]),
///     Amount::new(1_000_000),
///     Amount::new(2_000_000),
///     CurveKind::ConstantProduct { fee },
/// );
/// assert_eq!(pool.token_a(), TokenId::new([0xaa; 20]));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    id: PoolId,
    token_a: TokenId,
    token_b: TokenId,
    reserve_a: Amount,
    reserve_b: Amount,
    curve: CurveKind,
}

impl Pool {
    /// Creates a new pool.
    #[must_use]
    pub fn new(
        id: PoolId,
        token_a: TokenId,
        token_b: TokenId,
        reserve_a: Amount,
        reserve_b: Amount,
        curve: CurveKind,
    ) -> Self {
        Self { id, token_a, token_b, reserve_a, reserve_b, curve }
    }

    /// Returns the pool identifier.
    #[must_use]
    pub fn id(&self) -> PoolId {
        self.id
    }

    /// Returns the first token in the pair.
    #[must_use]
    pub fn token_a(&self) -> TokenId {
        self.token_a
    }

    /// Returns the second token in the pair.
    #[must_use]
    pub fn token_b(&self) -> TokenId {
        self.token_b
    }

    /// Returns the reserve of token A.
    #[must_use]
    pub fn reserve_a(&self) -> Amount {
        self.reserve_a
    }

    /// Returns the reserve of token B.
    #[must_use]
    pub fn reserve_b(&self) -> Amount {
        self.reserve_b
    }

    /// Returns the pricing curve parameters.
    #[must_use]
    pub fn curve(&self) -> &CurveKind {
        &self.curve
    }
}
