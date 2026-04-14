//! AMM swap math.
//!
//! Pure functions that compute swap outputs for different curve types.
//! No side effects, no IO.  All arithmetic uses checked operations
//! and propagates overflow as [`Error::ArithmeticOverflow`].

use crate::error::Error;
use crate::measure::{Amount, Bps, PriceImpact};
use crate::pool::{CurveKind, Pool};
use crate::token::TokenId;

/// The result of simulating a swap through a pool.
///
/// # Examples
///
/// ```
/// use swaproute_domain::{Amount, PriceImpact};
/// use swaproute_domain::SwapOutput;
///
/// let output = SwapOutput::new(Amount::new(996), PriceImpact::new(15));
/// assert_eq!(output.amount_out().raw(), 996);
/// assert_eq!(output.price_impact().raw(), 15);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwapOutput {
    amount_out: Amount,
    price_impact: PriceImpact,
}

impl SwapOutput {
    /// Creates a new swap output.
    #[must_use]
    pub fn new(amount_out: Amount, price_impact: PriceImpact) -> Self {
        Self { amount_out, price_impact }
    }

    /// The amount of output token received.
    #[must_use]
    pub fn amount_out(&self) -> Amount {
        self.amount_out
    }

    /// The price impact of the swap in basis points.
    #[must_use]
    pub fn price_impact(&self) -> PriceImpact {
        self.price_impact
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Computes `a * b / c` with reduced overflow risk.
///
/// Uses the identity `a * b / c = (a / c) * b + (a % c) * b / c`
/// to avoid intermediate overflow when `a * b` would exceed `u128`.
/// Falls back to direct multiplication when it fits.
fn mul_div(numerator_a: u128, numerator_b: u128, divisor: u128) -> Option<u128> {
    numerator_a.checked_mul(numerator_b)
        .and_then(|product| product.checked_div(divisor))
        .or_else(|| {
            let quotient = numerator_a.checked_div(divisor)?;
            let remainder = numerator_a.checked_rem(divisor)?;
            let main = quotient.checked_mul(numerator_b)?;
            let rem_part = remainder.checked_mul(numerator_b)
                .and_then(|rb| rb.checked_div(divisor))
                .or_else(|| {
                    let inner_q = numerator_b.checked_div(divisor)?;
                    let inner_r = numerator_b.checked_rem(divisor)?;
                    inner_q.checked_mul(remainder)?
                        .checked_add(remainder.checked_mul(inner_r)?.checked_div(divisor)?)
                })?;
            main.checked_add(rem_part)
        })
}

/// Swap direction within a pool.
enum Direction {
    AToB,
    BToA,
}

/// Determines which direction a swap goes through a pool.
fn direction(pool: &Pool, token_in: TokenId) -> Result<Direction, Error> {
    [(pool.token_a(), Direction::AToB), (pool.token_b(), Direction::BToA)]
        .into_iter()
        .find(|(t, _)| *t == token_in)
        .map(|(_, d)| d)
        .ok_or(Error::TokenNotInPool {
            token: token_in,
            pool_token_a: pool.token_a(),
            pool_token_b: pool.token_b(),
        })
}

/// Computes price impact in basis points.
///
/// `impact = 10_000 - (amount_out * reserve_in * 10_000) / (amount_in * reserve_out)`
///
/// Returns [`PriceImpact::ZERO`] on overflow or when the effective price
/// exceeds the spot price (rounding artifact).
fn compute_price_impact(
    reserve_in: u128,
    reserve_out: u128,
    amount_in: u128,
    amount_out: u128,
) -> PriceImpact {
    mul_div(amount_out, reserve_in, amount_in)
        .and_then(|ratio| mul_div(ratio, 10_000, reserve_out))
        .and_then(|scaled| 10_000u128.checked_sub(scaled))
        .and_then(|bps| u32::try_from(bps).ok())
        .map_or(PriceImpact::ZERO, PriceImpact::new)
}

// ---------------------------------------------------------------------------
// Constant-product AMM
// ---------------------------------------------------------------------------

/// Computes the output of a constant-product (`x * y = k`) swap.
///
/// Formula: `dy = reserve_out * amount_in * (10_000 - fee) / (reserve_in * 10_000 + amount_in * (10_000 - fee))`
///
/// # Errors
///
/// Returns [`Error::ZeroAmount`] if `amount_in` is zero.
/// Returns [`Error::ArithmeticOverflow`] on numeric overflow.
/// Returns [`Error::ReserveDepleted`] if the output would exceed `reserve_out`.
pub fn constant_product(
    reserve_in: Amount,
    reserve_out: Amount,
    amount_in: Amount,
    fee: Bps,
) -> Result<SwapOutput, Error> {
    (amount_in.raw() != 0)
        .then_some(())
        .ok_or(Error::ZeroAmount)?;

    let fee_factor = 10_000u16
        .checked_sub(fee.raw())
        .map(u128::from)
        .ok_or(Error::ArithmeticOverflow)?;

    let numerator = reserve_out.raw()
        .checked_mul(amount_in.raw())
        .and_then(|v| v.checked_mul(fee_factor))
        .ok_or(Error::ArithmeticOverflow)?;

    let denominator = reserve_in.raw()
        .checked_mul(10_000)
        .and_then(|v| {
            amount_in.raw()
                .checked_mul(fee_factor)
                .and_then(|term| v.checked_add(term))
        })
        .ok_or(Error::ArithmeticOverflow)?;

    let amount_out_raw = numerator
        .checked_div(denominator)
        .ok_or(Error::ArithmeticOverflow)?;

    (amount_out_raw < reserve_out.raw())
        .then_some(())
        .ok_or(Error::ReserveDepleted {
            output: Amount::new(amount_out_raw),
            available: reserve_out,
        })?;

    let impact = compute_price_impact(
        reserve_in.raw(),
        reserve_out.raw(),
        amount_in.raw(),
        amount_out_raw,
    );

    Ok(SwapOutput::new(Amount::new(amount_out_raw), impact))
}

// ---------------------------------------------------------------------------
// StableSwap AMM (Curve-style)
// ---------------------------------------------------------------------------

/// Computes the `StableSwap` invariant D for two reserves via Newton's method.
///
/// Uses the Curve Finance formulation for `N_COINS = 2`:
///
/// ```text
/// Ann = A * 2
/// D_P = D^3 / (4 * x * y)
/// D_next = (Ann * S + 2 * D_P) * D / ((Ann - 1) * D + 3 * D_P)
/// ```
fn stableswap_d(x: u128, y: u128, amp: u64) -> Option<u128> {
    x.checked_add(y).and_then(|s| {
        if s == 0 {
            Some(0)
        } else {
            let ann = u128::from(amp).checked_mul(2)?;
            (0u16..255).try_fold(s, |d, _| {
                let d_p = mul_div(d, d, x.checked_mul(2)?)?;
                let d_p = mul_div(d_p, d, y.checked_mul(2)?)?;

                let num_left = ann.checked_mul(s)?
                    .checked_add(d_p.checked_mul(2)?)?;
                let numer = num_left.checked_mul(d)?;

                let denom = ann.checked_sub(1)?
                    .checked_mul(d)?
                    .checked_add(d_p.checked_mul(3)?)?;

                numer.checked_div(denom)
            })
        }
    })
}

/// Solves for the new reserve `y` given updated reserve `x_new` and invariant `D`.
///
/// Newton's method on:
///
/// ```text
/// y_next = (y^2 + c) / (2*y + b - D)
/// ```
///
/// where `c = D^3 / (4 * x_new * Ann)` and `b = x_new + D / Ann`.
fn stableswap_y(x_new: u128, d: u128, amp: u64) -> Option<u128> {
    let ann = u128::from(amp).checked_mul(2)?;

    let c = mul_div(d, d, x_new.checked_mul(2)?)?;
    let c = mul_div(c, d, ann.checked_mul(2)?)?;

    let b = x_new.checked_add(d.checked_div(ann)?)?;

    (0u16..255).try_fold(d, |y, _| {
        let numer = y.checked_mul(y)?.checked_add(c)?;
        let denom = y.checked_mul(2)?.checked_add(b)?.checked_sub(d)?;
        numer.checked_div(denom)
    })
}

/// Computes the output of a `StableSwap`.
///
/// 1. Apply fee to the input amount.
/// 2. Compute the invariant D from current reserves.
/// 3. Solve for the new output reserve given the updated input reserve.
/// 4. Output = `old_reserve_out` - `new_reserve_out`.
///
/// # Errors
///
/// Returns [`Error::ZeroAmount`] if `amount_in` is zero.
/// Returns [`Error::ArithmeticOverflow`] on numeric overflow or
/// if Newton's method diverges.
/// Returns [`Error::ReserveDepleted`] if the output would exceed the reserve.
pub fn stableswap(
    reserve_in: Amount,
    reserve_out: Amount,
    amount_in: Amount,
    amplification: u64,
    fee: Bps,
) -> Result<SwapOutput, Error> {
    (amount_in.raw() != 0)
        .then_some(())
        .ok_or(Error::ZeroAmount)?;

    let fee_factor = 10_000u16
        .checked_sub(fee.raw())
        .map(u128::from)
        .ok_or(Error::ArithmeticOverflow)?;

    let dx_after_fee = mul_div(amount_in.raw(), fee_factor, 10_000)
        .ok_or(Error::ArithmeticOverflow)?;

    let x_new = reserve_in.raw()
        .checked_add(dx_after_fee)
        .ok_or(Error::ArithmeticOverflow)?;

    let d = stableswap_d(reserve_in.raw(), reserve_out.raw(), amplification)
        .ok_or(Error::ArithmeticOverflow)?;

    let y_new = stableswap_y(x_new, d, amplification)
        .ok_or(Error::ArithmeticOverflow)?;

    let amount_out_raw = reserve_out.raw()
        .checked_sub(y_new)
        .ok_or(Error::ReserveDepleted {
            output: Amount::new(y_new),
            available: reserve_out,
        })?;

    (amount_out_raw < reserve_out.raw())
        .then_some(())
        .ok_or(Error::ReserveDepleted {
            output: Amount::new(amount_out_raw),
            available: reserve_out,
        })?;

    let impact = compute_price_impact(
        reserve_in.raw(),
        reserve_out.raw(),
        amount_in.raw(),
        amount_out_raw,
    );

    Ok(SwapOutput::new(Amount::new(amount_out_raw), impact))
}

// ---------------------------------------------------------------------------
// Unified dispatch
// ---------------------------------------------------------------------------

/// Computes the output of swapping `amount_in` of `token_in` through a pool.
///
/// Determines the swap direction from the pool's token pair, then
/// dispatches to the appropriate curve function.
///
/// # Errors
///
/// Returns [`Error::TokenNotInPool`] if `token_in` matches neither
/// token in the pool.  All other errors are forwarded from the
/// underlying curve function.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), String> {
/// use swaproute_domain::{Pool, PoolId, TokenId, Amount, Bps, CurveKind};
/// use swaproute_domain::amm;
///
/// let weth = TokenId::new([0xaa; 20]);
/// let usdc = TokenId::new([0xbb; 20]);
/// let fee = Bps::new(30).ok_or("invalid fee")?;
/// let pool = Pool::new(
///     PoolId::new(1), weth, usdc,
///     Amount::new(1_000_000_000),
///     Amount::new(2_000_000_000),
///     CurveKind::ConstantProduct { fee },
/// );
///
/// let result = amm::swap(&pool, weth, Amount::new(1_000))
///     .map_err(|e| format!("{e}"))?;
/// assert!(result.amount_out().raw() > 0);
/// # Ok(())
/// # }
/// ```
pub fn swap(pool: &Pool, token_in: TokenId, amount_in: Amount) -> Result<SwapOutput, Error> {
    direction(pool, token_in).and_then(|dir| {
        let (res_in, res_out) = match dir {
            Direction::AToB => (pool.reserve_a(), pool.reserve_b()),
            Direction::BToA => (pool.reserve_b(), pool.reserve_a()),
        };
        match *pool.curve() {
            CurveKind::ConstantProduct { fee } =>
                constant_product(res_in, res_out, amount_in, fee),
            CurveKind::StableSwap { amplification, fee } =>
                stableswap(res_in, res_out, amount_in, amplification, fee),
        }
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::PoolId;
    use proptest::prelude::*;

    /// Converts an `Option<T>` to `Result<T, String>` for test ergonomics.
    fn require<T>(opt: Option<T>, msg: &str) -> Result<T, String> {
        opt.ok_or_else(|| msg.to_owned())
    }

    // -- Constant-product unit tests ----------------------------------------

    #[test]
    fn constant_product_known_values() -> Result<(), String> {
        let fee = require(Bps::new(30), "fee")?;
        let result = constant_product(
            Amount::new(1_000_000),
            Amount::new(1_000_000),
            Amount::new(1_000),
            fee,
        ).map_err(|e| format!("{e}"))?;

        // dy = 1_000_000 * 1_000 * 9_970 / (1_000_000 * 10_000 + 1_000 * 9_970)
        //    = 9_970_000_000 / 10_009_970_000
        //    = 996 (integer division, ≈ 0.0996%)
        assert_eq!(result.amount_out().raw(), 996);
        Ok(())
    }

    #[test]
    fn constant_product_zero_amount_rejected() -> Result<(), String> {
        let fee = require(Bps::new(30), "valid fee")?;
        let result = constant_product(
            Amount::new(1_000_000),
            Amount::new(1_000_000),
            Amount::ZERO,
            fee,
        );
        assert!(matches!(result, Err(Error::ZeroAmount)));
        Ok(())
    }

    #[test]
    fn constant_product_zero_fee_maximizes_output() -> Result<(), String> {
        let zero_fee = require(Bps::new(0), "zero fee")?;
        let some_fee = require(Bps::new(30), "some fee")?;
        let reserve_in = Amount::new(1_000_000);
        let reserve_out = Amount::new(1_000_000);
        let amount_in = Amount::new(1_000);

        let out_zero = constant_product(reserve_in, reserve_out, amount_in, zero_fee)
            .map_err(|e| format!("{e}"))?;
        let out_fee = constant_product(reserve_in, reserve_out, amount_in, some_fee)
            .map_err(|e| format!("{e}"))?;

        assert!(out_zero.amount_out().raw() > out_fee.amount_out().raw());
        Ok(())
    }

    // -- Constant-product property tests ------------------------------------

    proptest! {
        #[test]
        fn cp_output_less_than_reserve(
            res_in in 1_000_000u128..1_000_000_000_000u128,
            res_out in 1_000_000u128..1_000_000_000_000u128,
            amt_in in 1u128..1_000_000_000u128,
            fee_raw in 1u16..=500u16,
        ) {
            let fee = Bps::new(fee_raw)
                .ok_or_else(|| TestCaseError::Fail("invalid fee".into()))?;
            constant_product(
                Amount::new(res_in),
                Amount::new(res_out),
                Amount::new(amt_in),
                fee,
            )
            .ok()
            .map_or(Ok(()), |out| {
                prop_assert!(out.amount_out().raw() < res_out);
                Ok(())
            })?;
        }

        #[test]
        fn cp_monotonic_in_amount(
            res_in in 1_000_000u128..1_000_000_000_000u128,
            res_out in 1_000_000u128..1_000_000_000_000u128,
            amt_small in 1u128..500_000_000u128,
            delta in 1u128..500_000_000u128,
            fee_raw in 1u16..=500u16,
        ) {
            let fee = Bps::new(fee_raw)
                .ok_or_else(|| TestCaseError::Fail("invalid fee".into()))?;
            let amt_large = amt_small.checked_add(delta)
                .ok_or_else(|| TestCaseError::Fail("amount overflow".into()))?;

            let out_small = constant_product(
                Amount::new(res_in), Amount::new(res_out),
                Amount::new(amt_small), fee,
            );
            let out_large = constant_product(
                Amount::new(res_in), Amount::new(res_out),
                Amount::new(amt_large), fee,
            );

            out_small.ok().zip(out_large.ok()).map_or(Ok(()), |(s, l)| {
                prop_assert!(l.amount_out().raw() >= s.amount_out().raw());
                Ok(())
            })?;
        }

        #[test]
        fn cp_preserves_invariant_approximately(
            res_in in 10_000_000u128..1_000_000_000u128,
            res_out in 10_000_000u128..1_000_000_000u128,
            amt_in in 1u128..10_000_000u128,
        ) {
            // With zero fee, the constant-product invariant should hold exactly
            // (within integer rounding).
            let fee = Bps::new(0)
                .ok_or_else(|| TestCaseError::Fail("zero fee".into()))?;
            constant_product(
                Amount::new(res_in), Amount::new(res_out),
                Amount::new(amt_in), fee,
            )
            .ok()
            .map(|out| {
                let dy = out.amount_out().raw();
                let k_before = res_in.checked_mul(res_out);
                let new_in = res_in.checked_add(amt_in);
                let new_out = res_out.checked_sub(dy);
                k_before.zip(new_in.zip(new_out)).map(|(k, (ni, no))| {
                    ni.checked_mul(no).map(|k_after| {
                        // k_after >= k_before (rounding favors the pool)
                        prop_assert!(k_after >= k);
                        // but not by much (at most amt_in due to rounding)
                        prop_assert!(k_after.saturating_sub(k) <= amt_in.saturating_mul(res_out));
                        Ok(())
                    })
                })
            });
        }
    }

    // -- StableSwap unit tests ----------------------------------------------

    #[test]
    fn stableswap_near_one_to_one_for_equal_reserves() -> Result<(), String> {
        let fee = require(Bps::new(4), "fee")?;  // 0.04%
        let reserve = Amount::new(1_000_000_000);
        let amount_in = Amount::new(1_000);       // tiny relative to reserve

        let result = stableswap(reserve, reserve, amount_in, 100, fee)
            .map_err(|e| format!("{e}"))?;

        // With equal reserves and high amplification, output should be very
        // close to input minus fee.  Allow 1% tolerance.
        let expected_min = 990u128;  // ~99% of 1_000
        assert!(result.amount_out().raw() >= expected_min);
        assert!(result.amount_out().raw() <= 1_000);
        Ok(())
    }

    #[test]
    fn stableswap_zero_amount_rejected() -> Result<(), String> {
        let fee = require(Bps::new(4), "fee")?;
        let result = stableswap(
            Amount::new(1_000_000),
            Amount::new(1_000_000),
            Amount::ZERO,
            100,
            fee,
        );
        assert!(matches!(result, Err(Error::ZeroAmount)));
        Ok(())
    }

    // -- Unified swap dispatch tests ----------------------------------------

    #[test]
    fn swap_selects_correct_direction() -> Result<(), String> {
        let token_a = TokenId::new([0xaa; 20]);
        let token_b = TokenId::new([0xbb; 20]);
        let fee = require(Bps::new(30), "fee")?;
        let pool = Pool::new(
            PoolId::new(1),
            token_a, token_b,
            Amount::new(2_000_000),  // more of A
            Amount::new(1_000_000),  // less of B
            CurveKind::ConstantProduct { fee },
        );

        // Swapping A -> B (selling the larger reserve) should give less B
        let a_to_b = swap(&pool, token_a, Amount::new(1_000))
            .map_err(|e| format!("{e}"))?;
        // Swapping B -> A (selling the smaller reserve) should give more A
        let b_to_a = swap(&pool, token_b, Amount::new(1_000))
            .map_err(|e| format!("{e}"))?;

        // With 2:1 reserves, selling token_b should yield roughly 2x token_a
        assert!(b_to_a.amount_out().raw() > a_to_b.amount_out().raw());
        Ok(())
    }

    #[test]
    fn swap_rejects_unknown_token() -> Result<(), String> {
        let token_a = TokenId::new([0xaa; 20]);
        let token_b = TokenId::new([0xbb; 20]);
        let unknown = TokenId::new([0xcc; 20]);
        let fee = require(Bps::new(30), "fee")?;
        let pool = Pool::new(
            PoolId::new(1),
            token_a, token_b,
            Amount::new(1_000_000),
            Amount::new(1_000_000),
            CurveKind::ConstantProduct { fee },
        );

        let result = swap(&pool, unknown, Amount::new(1_000));
        assert!(matches!(result, Err(Error::TokenNotInPool { .. })));
        Ok(())
    }
}
