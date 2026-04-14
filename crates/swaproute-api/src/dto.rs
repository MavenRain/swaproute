//! Wire-format data transfer objects.
//!
//! Kept separate from the pure domain types so the domain crate
//! stays free of `serde` and other wire-format dependencies.
//! Conversions go from domain -> DTO via `From` impls and from
//! DTO -> domain via `TryFrom` (since wire input may be invalid).

use serde::{Deserialize, Serialize};
use swaproute_domain::quote::{Quote, QuoteStatus};
use swaproute_domain::route::{Hop, Route, RouteKind, SplitLeg};
use swaproute_domain::{Amount, CurveKind, HopCount, Pool, PoolId, SwapOutput, TokenId};
use swaproute_persist::QuoteRow;

// ---------------------------------------------------------------------------
// Token & hex encoding
// ---------------------------------------------------------------------------

/// A wire-format hex-encoded token identifier (20-byte Ethereum address).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenIdDto(String);

impl From<TokenId> for TokenIdDto {
    fn from(id: TokenId) -> Self {
        Self(format!("{id}"))
    }
}

impl TryFrom<&TokenIdDto> for TokenId {
    type Error = HexDecodeError;

    fn try_from(dto: &TokenIdDto) -> Result<Self, Self::Error> {
        parse_token_hex(&dto.0)
    }
}

/// Error decoding a hex-encoded token identifier.
#[derive(Debug)]
pub enum HexDecodeError {
    /// Missing the `0x` prefix.
    MissingPrefix,
    /// Wrong number of hex digits (must be 40).
    WrongLength { found: usize },
    /// Non-hex character encountered.
    InvalidHex,
}

impl core::fmt::Display for HexDecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingPrefix => write!(f, "hex token id must start with 0x"),
            Self::WrongLength { found } =>
                write!(f, "hex token id must have 40 digits, got {found}"),
            Self::InvalidHex => write!(f, "hex token id contains invalid character"),
        }
    }
}

impl std::error::Error for HexDecodeError {}

fn parse_token_hex(s: &str) -> Result<TokenId, HexDecodeError> {
    s.strip_prefix("0x")
        .ok_or(HexDecodeError::MissingPrefix)
        .and_then(|body| {
            (body.len() == 40)
                .then_some(body)
                .ok_or(HexDecodeError::WrongLength { found: body.len() })
        })
        .and_then(|body| {
            (0..20)
                .map(|i| {
                    let pair = body.get(i * 2..i * 2 + 2)
                        .ok_or(HexDecodeError::InvalidHex)?;
                    u8::from_str_radix(pair, 16)
                        .map_err(|_| HexDecodeError::InvalidHex)
                })
                .collect::<Result<Vec<u8>, _>>()
        })
        .and_then(|bytes| {
            <[u8; 20]>::try_from(bytes.as_slice())
                .map(TokenId::new)
                .map_err(|_| HexDecodeError::InvalidHex)
        })
}

// ---------------------------------------------------------------------------
// Token listing
// ---------------------------------------------------------------------------

/// A token entry in the `/tokens` response.
#[derive(Debug, Serialize)]
pub struct TokenDto {
    pub id: TokenIdDto,
    pub label: String,
}

// ---------------------------------------------------------------------------
// Pool listing
// ---------------------------------------------------------------------------

/// The curve type for a pool, in wire form.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CurveKindDto {
    ConstantProduct { fee_bps: u16 },
    StableSwap { amplification: u64, fee_bps: u16 },
}

impl From<&CurveKind> for CurveKindDto {
    fn from(curve: &CurveKind) -> Self {
        match *curve {
            CurveKind::ConstantProduct { fee } =>
                Self::ConstantProduct { fee_bps: fee.raw() },
            CurveKind::StableSwap { amplification, fee } =>
                Self::StableSwap { amplification, fee_bps: fee.raw() },
        }
    }
}

/// A pool entry in the `/pools` response.
#[derive(Debug, Serialize)]
pub struct PoolDto {
    pub id: u64,
    pub token_a: TokenIdDto,
    pub token_b: TokenIdDto,
    pub reserve_a: String,
    pub reserve_b: String,
    pub curve: CurveKindDto,
}

impl From<&Pool> for PoolDto {
    fn from(pool: &Pool) -> Self {
        Self {
            id: pool.id().raw(),
            token_a: pool.token_a().into(),
            token_b: pool.token_b().into(),
            reserve_a: pool.reserve_a().raw().to_string(),
            reserve_b: pool.reserve_b().raw().to_string(),
            curve: pool.curve().into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Quote request
// ---------------------------------------------------------------------------

/// Request body for `POST /quote`.
#[derive(Debug, Deserialize)]
pub struct QuoteRequest {
    pub token_in: TokenIdDto,
    pub token_out: TokenIdDto,
    /// Raw amount in the input token's smallest unit.
    pub amount_in: String,
    /// Maximum hop depth for BFS route finding.
    pub max_hops: u8,
}

// ---------------------------------------------------------------------------
// Hop / route / quote response
// ---------------------------------------------------------------------------

/// A single hop in a route.
#[derive(Debug, Serialize)]
pub struct HopDto {
    pub pool_id: u64,
    pub token_in: TokenIdDto,
    pub token_out: TokenIdDto,
}

impl From<&Hop> for HopDto {
    fn from(hop: &Hop) -> Self {
        Self {
            pool_id: hop.pool_id().raw(),
            token_in: hop.token_in().into(),
            token_out: hop.token_out().into(),
        }
    }
}

/// A contiguous sequence of hops.
#[derive(Debug, Serialize)]
pub struct RouteDto {
    pub hops: Vec<HopDto>,
}

impl From<&Route> for RouteDto {
    fn from(route: &Route) -> Self {
        Self {
            hops: route.hops().iter().map(Into::into).collect(),
        }
    }
}

/// A leg of a split route.
#[derive(Debug, Serialize)]
pub struct SplitLegDto {
    pub weight_bps: u16,
    pub route: RouteDto,
}

impl From<&SplitLeg> for SplitLegDto {
    fn from(leg: &SplitLeg) -> Self {
        Self {
            weight_bps: leg.weight().raw(),
            route: leg.route().into(),
        }
    }
}

/// Either a single route or a split route.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RouteKindDto {
    Single { route: RouteDto },
    Split { legs: Vec<SplitLegDto> },
}

impl From<&RouteKind> for RouteKindDto {
    fn from(rk: &RouteKind) -> Self {
        match rk {
            RouteKind::Single(route) => Self::Single { route: route.into() },
            RouteKind::Split(legs) => Self::Split {
                legs: legs.iter().map(Into::into).collect(),
            },
        }
    }
}

/// Freshness status of the quote.
#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuoteStatusDto {
    Fresh,
    Stale { last_valid_secs: u64 },
    Expired,
}

impl From<QuoteStatus> for QuoteStatusDto {
    fn from(status: QuoteStatus) -> Self {
        match status {
            QuoteStatus::Fresh => Self::Fresh,
            QuoteStatus::Stale(ts) => Self::Stale { last_valid_secs: ts.raw() },
            QuoteStatus::Expired => Self::Expired,
        }
    }
}

/// A simulated swap output.
#[derive(Debug, Serialize)]
pub struct SwapOutputDto {
    pub amount_out: String,
    pub price_impact_bps: u32,
}

impl From<SwapOutput> for SwapOutputDto {
    fn from(output: SwapOutput) -> Self {
        Self {
            amount_out: output.amount_out().raw().to_string(),
            price_impact_bps: output.price_impact().raw(),
        }
    }
}

/// Response body for `POST /quote`.
#[derive(Debug, Serialize)]
pub struct QuoteResponse {
    pub token_in: TokenIdDto,
    pub token_out: TokenIdDto,
    pub swap: SwapOutputDto,
    pub route: RouteKindDto,
    pub gas_estimate: u64,
    pub status: QuoteStatusDto,
}

impl From<&Quote> for QuoteResponse {
    fn from(quote: &Quote) -> Self {
        Self {
            token_in: quote.token_in().into(),
            token_out: quote.token_out().into(),
            swap: (*quote.swap()).into(),
            route: quote.route().into(),
            gas_estimate: quote.gas_estimate().raw(),
            status: quote.status().into(),
        }
    }
}

// ---------------------------------------------------------------------------
// History response
// ---------------------------------------------------------------------------

/// One entry in the `GET /history` response.
#[derive(Debug, Serialize)]
pub struct HistoryEntryDto {
    id: i64,
    created_at: String,
    token_in: String,
    token_out: String,
    amount_in: String,
    amount_out: String,
    price_impact_bps: i32,
    gas_estimate: i64,
    status: String,
}

impl From<&QuoteRow> for HistoryEntryDto {
    fn from(row: &QuoteRow) -> Self {
        Self {
            id: row.id(),
            created_at: row.created_at().to_rfc3339(),
            token_in: row.token_in().to_owned(),
            token_out: row.token_out().to_owned(),
            amount_in: row.amount_in().to_owned(),
            amount_out: row.amount_out().to_owned(),
            price_impact_bps: row.price_impact_bps(),
            gas_estimate: row.gas_estimate(),
            status: row.status().to_owned(),
        }
    }
}

// ---------------------------------------------------------------------------
// Request parsing helpers
// ---------------------------------------------------------------------------

/// Parsed and validated form of a `QuoteRequest`.
pub struct ParsedQuoteRequest {
    pub token_in: TokenId,
    pub token_out: TokenId,
    pub amount_in: Amount,
    pub max_hops: HopCount,
}

/// Errors from parsing a `QuoteRequest`.
#[derive(Debug)]
pub enum ParseError {
    BadTokenIn(HexDecodeError),
    BadTokenOut(HexDecodeError),
    BadAmount,
}

impl core::fmt::Display for ParseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BadTokenIn(err) => write!(f, "token_in: {err}"),
            Self::BadTokenOut(err) => write!(f, "token_out: {err}"),
            Self::BadAmount => write!(f, "amount_in must be a positive integer"),
        }
    }
}

impl std::error::Error for ParseError {}

impl TryFrom<QuoteRequest> for ParsedQuoteRequest {
    type Error = ParseError;

    fn try_from(req: QuoteRequest) -> Result<Self, Self::Error> {
        let token_in = TokenId::try_from(&req.token_in).map_err(ParseError::BadTokenIn)?;
        let token_out = TokenId::try_from(&req.token_out).map_err(ParseError::BadTokenOut)?;
        let amount_in = req.amount_in.parse::<u128>()
            .ok()
            .map(Amount::new)
            .ok_or(ParseError::BadAmount)?;
        Ok(Self {
            token_in,
            token_out,
            amount_in,
            max_hops: HopCount::new(req.max_hops),
        })
    }
}

// ---------------------------------------------------------------------------
// Helpers for building response lists
// ---------------------------------------------------------------------------

/// Builds a token listing response using a label function.
pub fn tokens_dto<F>(tokens: &[TokenId], label: F) -> Vec<TokenDto>
where
    F: Fn(TokenId) -> &'static str,
{
    tokens.iter()
        .map(|id| TokenDto {
            id: (*id).into(),
            label: label(*id).to_owned(),
        })
        .collect()
}

/// Builds a pool listing response.
#[must_use]
pub fn pools_dto(pools: &[Pool]) -> Vec<PoolDto> {
    pools.iter().map(Into::into).collect()
}

/// Wraps a `PoolId` for consistent serialization.
#[must_use]
pub fn pool_id_to_raw(id: PoolId) -> u64 {
    id.raw()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_token_id() -> Result<(), String> {
        let original = TokenId::new([0xab; 20]);
        let dto: TokenIdDto = original.into();
        let parsed = TokenId::try_from(&dto).map_err(|e| format!("{e}"))?;
        assert_eq!(original, parsed);
        Ok(())
    }

    #[test]
    fn rejects_missing_prefix() {
        let bad = TokenIdDto("ab".repeat(20));
        assert!(matches!(
            TokenId::try_from(&bad),
            Err(HexDecodeError::MissingPrefix),
        ));
    }

    #[test]
    fn rejects_wrong_length() {
        let bad = TokenIdDto("0xab".to_string());
        assert!(matches!(
            TokenId::try_from(&bad),
            Err(HexDecodeError::WrongLength { .. }),
        ));
    }

    #[test]
    fn rejects_invalid_hex() {
        let bad = TokenIdDto(format!("0x{}", "zz".repeat(20)));
        assert!(matches!(
            TokenId::try_from(&bad),
            Err(HexDecodeError::InvalidHex),
        ));
    }

    #[test]
    fn parse_quote_request_happy_path() -> Result<(), String> {
        let req = QuoteRequest {
            token_in: TokenId::new([0x01; 20]).into(),
            token_out: TokenId::new([0x02; 20]).into(),
            amount_in: "1000000".to_string(),
            max_hops: 3,
        };
        let parsed = ParsedQuoteRequest::try_from(req).map_err(|e| format!("{e}"))?;
        assert_eq!(parsed.amount_in.raw(), 1_000_000);
        assert_eq!(parsed.max_hops.raw(), 3);
        Ok(())
    }

    #[test]
    fn split_route_serializes_with_kind_split() -> Result<(), String> {
        use swaproute_domain::HopCount;
        use swaproute_router::{find_best_quote, PoolGraph};

        let graph = PoolGraph::build(swaproute_mock::pools());
        let quote = find_best_quote(
            &graph,
            swaproute_mock::weth(),
            swaproute_mock::usdc(),
            Amount::new(200_000_000), // 200 WETH triggers split
            HopCount::new(3),
        ).map_err(|e| format!("{e}"))?;

        let response = QuoteResponse::from(&quote);
        let json = serde_json::to_value(&response).map_err(|e| format!("{e}"))?;
        let route = json.get("route").ok_or("missing route field")?;
        let kind = route.get("kind").and_then(serde_json::Value::as_str)
            .ok_or("missing route.kind")?;
        assert_eq!(kind, "split");
        let legs = route.get("legs").and_then(serde_json::Value::as_array)
            .ok_or("missing route.legs array")?;
        assert!(legs.len() >= 2, "split response must have at least two legs");
        let weight_sum: u64 = legs.iter()
            .filter_map(|leg| leg.get("weight_bps").and_then(serde_json::Value::as_u64))
            .sum();
        assert_eq!(weight_sum, 10_000, "leg weights must sum to 10_000 bps");
        Ok(())
    }

    #[test]
    fn single_route_serializes_with_kind_single() -> Result<(), String> {
        use swaproute_domain::HopCount;
        use swaproute_router::{find_best_quote, PoolGraph};

        let graph = PoolGraph::build(swaproute_mock::pools());
        let quote = find_best_quote(
            &graph,
            swaproute_mock::weth(),
            swaproute_mock::usdc(),
            Amount::new(1_000), // 0.001 WETH; direct pool wins
            HopCount::new(3),
        ).map_err(|e| format!("{e}"))?;

        let response = QuoteResponse::from(&quote);
        let json = serde_json::to_value(&response).map_err(|e| format!("{e}"))?;
        let kind = json.get("route")
            .and_then(|r| r.get("kind"))
            .and_then(serde_json::Value::as_str)
            .ok_or("missing route.kind")?;
        assert_eq!(kind, "single");
        Ok(())
    }

    #[test]
    fn parse_quote_request_rejects_bad_amount() {
        let req = QuoteRequest {
            token_in: TokenId::new([0x01; 20]).into(),
            token_out: TokenId::new([0x02; 20]).into(),
            amount_in: "not-a-number".to_string(),
            max_hops: 3,
        };
        assert!(matches!(
            ParsedQuoteRequest::try_from(req),
            Err(ParseError::BadAmount),
        ));
    }
}
