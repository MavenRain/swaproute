//! Mock pool factory and seed data for swaproute demos and tests.
//!
//! Provides a fixed set of five tokens and seven liquidity pools
//! with realistic price ratios for demonstrating the routing engine
//! without on-chain RPC.
//!
//! All mock tokens use 6 decimal places (1 token = 1,000,000 raw units).
//!
//! Price assumptions (in USDC terms):
//! - WETH  = 2,000
//! - USDC  = 1
//! - DAI   = 1
//! - WBTC  = 60,000
//! - LINK  = 15

use swaproute_domain::{Amount, Bps, CurveKind, Pool, PoolId, TokenId};

// ---------------------------------------------------------------------------
// Token identifiers
// ---------------------------------------------------------------------------

fn token(tag: u8) -> TokenId {
    TokenId::new([tag, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
}

/// Wrapped Ether token identifier.
#[must_use]
pub fn weth() -> TokenId { token(0x01) }

/// USD Coin token identifier.
#[must_use]
pub fn usdc() -> TokenId { token(0x02) }

/// Dai stablecoin token identifier.
#[must_use]
pub fn dai() -> TokenId { token(0x03) }

/// Wrapped Bitcoin token identifier.
#[must_use]
pub fn wbtc() -> TokenId { token(0x04) }

/// Chainlink token identifier.
#[must_use]
pub fn link() -> TokenId { token(0x05) }

/// All five mock tokens.
#[must_use]
pub fn tokens() -> [TokenId; 5] {
    [weth(), usdc(), dai(), wbtc(), link()]
}

/// Human-readable label for a mock token.
///
/// Returns `"???"` for tokens not in the mock set.
#[must_use]
pub fn token_label(id: TokenId) -> &'static str {
    [
        (weth(), "WETH"),
        (usdc(), "USDC"),
        (dai(), "DAI"),
        (wbtc(), "WBTC"),
        (link(), "LINK"),
    ]
    .into_iter()
    .find(|(t, _)| *t == id)
    .map_or("???", |(_, label)| label)
}

// ---------------------------------------------------------------------------
// Pool factory
// ---------------------------------------------------------------------------

/// The seven mock liquidity pools.
///
/// Returns an empty `Vec` if fee construction fails (cannot happen
/// with the hardcoded values, but avoids `unwrap`).
///
/// # Pools
///
/// | ID | Pair       | Curve            | Reserves                          |
/// |----|------------|------------------|-----------------------------------|
/// | 1  | WETH/USDC  | Constant-product | 500 WETH / 1,000,000 USDC        |
/// | 2  | WETH/DAI   | Constant-product | 500 WETH / 1,000,000 DAI         |
/// | 3  | USDC/DAI   | `StableSwap`     | 5,000,000 USDC / 5,000,000 DAI   |
/// | 4  | WBTC/WETH  | Constant-product | 50 WBTC / 1,500 WETH             |
/// | 5  | WBTC/USDC  | Constant-product | 50 WBTC / 3,000,000 USDC         |
/// | 6  | LINK/WETH  | Constant-product | 20,000 LINK / 150 WETH           |
/// | 7  | LINK/USDC  | Constant-product | 20,000 LINK / 300,000 USDC       |
#[must_use]
pub fn pools() -> Vec<Pool> {
    Bps::new(30).zip(Bps::new(4)).map_or(Vec::new(), |(cp_fee, ss_fee)| {
        let cp = |fee| CurveKind::ConstantProduct { fee };
        let units = |whole: u64| Amount::new(u128::from(whole) * 1_000_000);

        vec![
            // Pool 1: WETH/USDC -- 500 WETH vs 1,000,000 USDC
            Pool::new(
                PoolId::new(1), weth(), usdc(),
                units(500), units(1_000_000),
                cp(cp_fee),
            ),
            // Pool 2: WETH/DAI -- 500 WETH vs 1,000,000 DAI
            Pool::new(
                PoolId::new(2), weth(), dai(),
                units(500), units(1_000_000),
                cp(cp_fee),
            ),
            // Pool 3: USDC/DAI -- stableswap, amplification 200
            Pool::new(
                PoolId::new(3), usdc(), dai(),
                units(5_000_000), units(5_000_000),
                CurveKind::StableSwap { amplification: 200, fee: ss_fee },
            ),
            // Pool 4: WBTC/WETH -- 50 WBTC vs 1,500 WETH (30 WETH per WBTC)
            Pool::new(
                PoolId::new(4), wbtc(), weth(),
                units(50), units(1_500),
                cp(cp_fee),
            ),
            // Pool 5: WBTC/USDC -- 50 WBTC vs 3,000,000 USDC
            Pool::new(
                PoolId::new(5), wbtc(), usdc(),
                units(50), units(3_000_000),
                cp(cp_fee),
            ),
            // Pool 6: LINK/WETH -- 20,000 LINK vs 150 WETH
            Pool::new(
                PoolId::new(6), link(), weth(),
                units(20_000), units(150),
                cp(cp_fee),
            ),
            // Pool 7: LINK/USDC -- 20,000 LINK vs 300,000 USDC
            Pool::new(
                PoolId::new(7), link(), usdc(),
                units(20_000), units(300_000),
                cp(cp_fee),
            ),
        ]
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tokens_are_distinct() {
        let ts = tokens();
        let distinct = ts.iter()
            .enumerate()
            .all(|(i, a)| {
                ts.iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .all(|(_, b)| a != b)
            });
        assert!(distinct);
    }

    #[test]
    fn token_labels_round_trip() {
        let expected = [
            (weth(), "WETH"),
            (usdc(), "USDC"),
            (dai(), "DAI"),
            (wbtc(), "WBTC"),
            (link(), "LINK"),
        ];
        assert!(expected.iter().all(|(id, label)| token_label(*id) == *label));
    }

    #[test]
    fn unknown_token_label_is_placeholder() {
        let unknown = TokenId::new([0xff; 20]);
        assert_eq!(token_label(unknown), "???");
    }

    #[test]
    fn pools_returns_seven_entries() {
        assert_eq!(pools().len(), 7);
    }

    #[test]
    fn pool_ids_are_sequential() {
        assert!(
            pools().iter()
                .zip(1u64..)
                .all(|(p, expected)| p.id().raw() == expected)
        );
    }

    #[test]
    fn every_pool_has_nonzero_reserves() {
        assert!(
            pools().iter().all(|p| {
                p.reserve_a().raw() > 0 && p.reserve_b().raw() > 0
            })
        );
    }
}
