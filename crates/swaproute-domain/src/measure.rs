//! Quantitative measurement types.
//!
//! Domain-specific newtypes for all numeric quantities:
//! amounts, basis points, gas estimates, hop counts,
//! price impact, split weights, and timestamps.

/// A token amount in the smallest unit (e.g., wei for ETH, micro-units for USDC).
///
/// # Examples
///
/// ```
/// use swaproute_domain::Amount;
///
/// let a = Amount::new(1_000_000);
/// let b = Amount::new(500_000);
/// let sum = a.checked_add(b);
/// assert_eq!(sum.map(|s| s.raw()), Some(1_500_000));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Amount(u128);

impl Amount {
    /// The zero amount.
    pub const ZERO: Self = Self(0);

    /// Creates a new amount from a raw value.
    #[must_use]
    pub fn new(raw: u128) -> Self {
        Self(raw)
    }

    /// Returns the raw numeric value.
    #[must_use]
    pub fn raw(self) -> u128 {
        self.0
    }

    /// Checked addition.
    #[must_use]
    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }

    /// Checked subtraction.
    #[must_use]
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.0.checked_sub(other.0).map(Self)
    }
}

impl core::fmt::Display for Amount {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A value in basis points (hundredths of a percent).
///
/// Valid range: 0..=10,000, where 10,000 represents 100%.
/// Used for pool fees and split weights.
///
/// # Examples
///
/// ```
/// use swaproute_domain::Bps;
///
/// let fee = Bps::new(30);  // 0.30%
/// assert_eq!(fee.map(|f| f.raw()), Some(30));
///
/// let invalid = Bps::new(10_001);
/// assert!(invalid.is_none());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bps(u16);

impl Bps {
    /// Creates a new basis-points value.
    ///
    /// Returns `None` if `raw` exceeds 10,000.
    #[must_use]
    pub fn new(raw: u16) -> Option<Self> {
        if raw <= 10_000 { Some(Self(raw)) } else { None }
    }

    /// Returns the raw basis-points value.
    #[must_use]
    pub fn raw(self) -> u16 {
        self.0
    }
}

impl core::fmt::Display for Bps {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} bps", self.0)
    }
}

/// Estimated gas cost for executing a route on-chain.
///
/// # Examples
///
/// ```
/// use swaproute_domain::GasEstimate;
///
/// let gas = GasEstimate::new(150_000);
/// assert_eq!(gas.raw(), 150_000);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GasEstimate(u64);

impl GasEstimate {
    /// Creates a new gas estimate.
    #[must_use]
    pub fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the raw gas value.
    #[must_use]
    pub fn raw(self) -> u64 {
        self.0
    }
}

impl core::fmt::Display for GasEstimate {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} gas", self.0)
    }
}

/// Maximum number of hops allowed in a route.
///
/// # Examples
///
/// ```
/// use swaproute_domain::HopCount;
///
/// let max = HopCount::new(3);
/// assert_eq!(max.raw(), 3);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HopCount(u8);

impl HopCount {
    /// Creates a new hop count.
    #[must_use]
    pub fn new(raw: u8) -> Self {
        Self(raw)
    }

    /// Returns the raw count.
    #[must_use]
    pub fn raw(self) -> u8 {
        self.0
    }
}

impl core::fmt::Display for HopCount {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} hops", self.0)
    }
}

/// Price impact of a swap, measured in basis points.
///
/// Unlike [`Bps`], values may exceed 10,000 for extreme trades
/// where the effective price deviates more than 100% from spot.
///
/// # Examples
///
/// ```
/// use swaproute_domain::PriceImpact;
///
/// let impact = PriceImpact::new(15);  // 0.15% impact
/// assert_eq!(impact.raw(), 15);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PriceImpact(u32);

impl PriceImpact {
    /// Zero price impact.
    pub const ZERO: Self = Self(0);

    /// Creates a new price impact value.
    #[must_use]
    pub fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Returns the raw basis-points value.
    #[must_use]
    pub fn raw(self) -> u32 {
        self.0
    }
}

impl core::fmt::Display for PriceImpact {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} bps impact", self.0)
    }
}

/// Weight of a leg in a split route, measured in basis points.
///
/// Valid range: 0..=10,000, where 10,000 represents 100% of the input.
/// The weights of all legs in a split route must sum to exactly 10,000.
///
/// # Examples
///
/// ```
/// use swaproute_domain::Weight;
///
/// let w = Weight::new(7_000);  // 70% of input
/// assert_eq!(w.map(|w| w.raw()), Some(7_000));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Weight(u16);

impl Weight {
    /// Creates a new weight value.
    ///
    /// Returns `None` if `raw` exceeds 10,000.
    #[must_use]
    pub fn new(raw: u16) -> Option<Self> {
        if raw <= 10_000 { Some(Self(raw)) } else { None }
    }

    /// Returns the raw basis-points value.
    #[must_use]
    pub fn raw(self) -> u16 {
        self.0
    }
}

impl core::fmt::Display for Weight {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let percent = f64::from(self.0) / 100.0;
        write!(f, "{percent:.1}%")
    }
}

/// A Unix timestamp in seconds.
///
/// # Examples
///
/// ```
/// use swaproute_domain::Timestamp;
///
/// let ts = Timestamp::new(1_700_000_000);
/// assert_eq!(ts.raw(), 1_700_000_000);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(u64);

impl Timestamp {
    /// Creates a new timestamp.
    #[must_use]
    pub fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the raw Unix seconds.
    #[must_use]
    pub fn raw(self) -> u64 {
        self.0
    }
}

impl core::fmt::Display for Timestamp {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}s", self.0)
    }
}
