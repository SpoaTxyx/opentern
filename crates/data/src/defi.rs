//! DeFi aggregates and live DEX pairs, from two free sources
//! (terms checked 2026-12-22):
//!
//! - DeFiLlama (`api.llama.fi`, `stablecoins.llama.fi`): the
//!   official public API is free with no key and citing
//!   DeFiLlama as the source is asked for; its Terms of Use
//!   (effective 2025-06-24) licence the site and data for
//!   personal, non-commercial use and forbid reselling,
//!   republishing, competitive or commercial exploitation.
//!   So the daily TVL and stablecoin series below are stored
//!   only in the owner's local `history.db`, personal only,
//!   with attribution, and never exported or redistributed.
//!   The free API publishes no numeric rate limit in its
//!   reference; the sync asks four spaced requests at most
//!   twice a day, well inside any fair-use reading.
//! - DexScreener (`api.dexscreener.com`): no key, pair search
//!   at 300 requests/minute. Its API Terms (2023-08-18) allow
//!   commercial and non-commercial use but forbid reselling or
//!   making the API available to third parties and building a
//!   product whose primary purpose competes directly with
//!   DexScreener, and grant no ownership of the data. Storage
//!   is not expressly granted, so pairs are shown live only
//!   and nothing is stored: no candles, no history, no chart.
//!
//! Privacy: DeFiLlama receives the user's IP and the series
//! asked for; DexScreener receives the user's IP and the
//! search text. Nothing else leaves the computer.

use crate::fred::Observation;
use crate::onchain::Series;
use crate::provider::{self, Result, Shared};

const LLAMA_LICENCE: &str =
    "DeFiLlama public API, personal non-commercial use with attribution; local personal storage only, no export or redistribution.";
const LLAMA_SOURCE: &str = "DeFiLlama";

const fn llama(id: &'static str, name: &'static str, note: &'static str, metric: &'static str) -> Series {
    Series {
        id,
        name,
        category: "Crypto DeFi",
        source: LLAMA_SOURCE,
        units: "US dollars",
        frequency: "daily",
        adjusted: false,
        licence: LLAMA_LICENCE,
        note,
        metric,
    }
}

/// DeFiLlama daily series. `metric` is the free endpoint path,
/// copied from the official API reference; the chain name in
/// the two Ethereum paths is the reference's own example.
/// TVL excludes liquid staking and double-counted TVL, as the
/// endpoint documents. Stablecoin market cap is the
/// USD-pegged circulating total (`peggedUSD`).
pub const LLAMA_CATALOG: &[Series] = &[
    llama(
        "LLAMA:TVL",
        "DeFi total value locked, all chains (DeFiLlama)",
        "Historical TVL of DeFi on all chains, excluding liquid staking and double-counted TVL (api.llama.fi/v2/historicalChainTvl). Updated hourly at the source; stored daily.",
        "https://api.llama.fi/v2/historicalChainTvl",
    ),
    llama(
        "LLAMA:TVL_ETH",
        "Ethereum DeFi total value locked (DeFiLlama)",
        "Historical TVL of DeFi on Ethereum, excluding liquid staking and double-counted TVL (api.llama.fi/v2/historicalChainTvl/Ethereum). Updated hourly at the source; stored daily.",
        "https://api.llama.fi/v2/historicalChainTvl/Ethereum",
    ),
    llama(
        "LLAMA:STABLE_MCAP",
        "Stablecoin market cap, USD-pegged, all chains (DeFiLlama)",
        "Historical market-cap sum of USD-pegged stablecoins on all chains (stablecoins.llama.fi/stablecoincharts/all, peggedUSD). Updated hourly at the source; stored daily.",
        "https://stablecoins.llama.fi/stablecoincharts/all",
    ),
    llama(
        "LLAMA:STABLE_ETH",
        "Stablecoin market cap on Ethereum, USD-pegged (DeFiLlama)",
        "Historical market-cap sum of USD-pegged stablecoins on Ethereum (stablecoins.llama.fi/stablecoincharts/Ethereum, peggedUSD). Updated hourly at the source; stored daily.",
        "https://stablecoins.llama.fi/stablecoincharts/Ethereum",
    ),
];

pub fn llama_series(id: &str) -> Option<&'static Series> {
    LLAMA_CATALOG.iter().find(|s| s.id == id)
}

/// A DeFiLlama `date` field (unix seconds, number or numeric
/// string) as a UTC `YYYY-MM-DD` period.
fn period_date(v: &serde_json::Value) -> Option<String> {
    let secs = provider::num(v)?;
    if !secs.is_finite() || secs <= 0.0 {
        return None;
    }
    Some(crate::history::today_utc((secs as i64).saturating_mul(1_000)))
}

/// One observation per day, oldest first: the source updates
/// hourly, so when a reply carries several points for one day
/// the last one wins and nothing is averaged or invented.
fn daily(mut rows: Vec<Observation>) -> Vec<Observation> {
    rows.sort_by(|a, b| a.date.cmp(&b.date));
    let mut out: Vec<Observation> = Vec::with_capacity(rows.len());
    for row in rows {
        match out.last_mut() {
            Some(last) if last.date == row.date => last.value = row.value,
            _ => out.push(row),
        }
    }
    out
}

/// Parses a `historicalChainTvl` reply: an array of
/// `{date, tvl}`. Nulls and non-positive values are skipped,
/// never stored as zero.
pub fn parse_tvl(v: &serde_json::Value) -> Vec<Observation> {
    let Some(rows) = v.as_array() else {
        return Vec::new();
    };
    daily(
        rows.iter()
            .filter_map(|row| {
                let date = period_date(&row["date"])?;
                let value = provider::num(&row["tvl"]).filter(|n| n.is_finite() && *n > 0.0)?;
                Some(Observation {
                    date,
                    value,
                    published: None,
                })
            })
            .collect(),
    )
}

/// Parses a `stablecoincharts` reply: an array of
/// `{date, totalCirculating: {peggedUSD}}` (some replies also
/// carry the USD-valued twin `totalCirculatingUSD`, preferred
/// when present). Only the USD-pegged total is stored, in US
/// dollars; other pegs are never mixed in.
pub fn parse_stablecoins(v: &serde_json::Value) -> Vec<Observation> {
    let Some(rows) = v.as_array() else {
        return Vec::new();
    };
    daily(
        rows.iter()
            .filter_map(|row| {
                let date = period_date(&row["date"])?;
                let value = provider::num(&row["totalCirculatingUSD"]["peggedUSD"])
                    .or_else(|| provider::num(&row["totalCirculating"]["peggedUSD"]))
                    .or_else(|| provider::num(&row["totalCirculating"]))
                    .filter(|n| n.is_finite() && *n > 0.0)?;
                Some(Observation {
                    date,
                    value,
                    published: None,
                })
            })
            .collect(),
    )
}

/// Fetches one DeFiLlama series' whole daily history (a few
/// thousand points; the upsert deduplicates by period, so
/// re-downloading is also how revisions land).
pub fn fetch_defillama(s: &Series) -> Result<Vec<Observation>> {
    let v = provider::get_json(&Shared, s.metric)?;
    Ok(if s.id.starts_with("LLAMA:STABLE") {
        parse_stablecoins(&v)
    } else {
        parse_tvl(&v)
    })
}

/// One live DEX pair as DexScreener reports it right now.
/// Shown, never stored.
#[derive(Clone, Debug, PartialEq)]
pub struct DexPair {
    pub chain_id: String,
    pub dex_id: String,
    pub pair_address: String,
    pub base_symbol: String,
    pub quote_symbol: String,
    /// Price of the base token in US dollars, when quoted.
    pub price_usd: Option<f64>,
    pub liquidity_usd: Option<f64>,
    pub volume_h24_usd: Option<f64>,
    pub price_change_h24_pct: Option<f64>,
    pub market_cap_usd: Option<f64>,
    /// The pair's page on dexscreener.com (attribution link);
    /// empty when the reply's URL is not on that host.
    pub url: String,
}

/// Percent-encodes a search query for the URL (unreserved
/// characters pass through, everything else is `%XX`).
fn encode_query(q: &str) -> String {
    let mut out = String::with_capacity(q.len());
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The DexScreener pair-search URL for a token, pair or
/// address query (300 requests/minute, no key).
pub fn dex_search_url(query: &str) -> String {
    format!(
        "https://api.dexscreener.com/latest/dex/search?q={}",
        encode_query(query.trim())
    )
}

/// Parses a pair-search reply (`{schemaVersion, pairs: […]}`),
/// most liquid first. Rows without both token symbols are
/// skipped rather than guessed; missing numbers stay missing.
pub fn parse_dex_pairs(v: &serde_json::Value) -> Vec<DexPair> {
    let rows = v["pairs"].as_array().cloned().unwrap_or_default();
    let text = |row: &serde_json::Value, key: &str| row[key].as_str().unwrap_or_default().to_string();
    let num = |v: &serde_json::Value| provider::num(v).filter(|n| n.is_finite());
    let mut out: Vec<DexPair> = rows
        .iter()
        .filter_map(|row| {
            let base_symbol = text(&row["baseToken"], "symbol");
            let quote_symbol = text(&row["quoteToken"], "symbol");
            if base_symbol.is_empty() || quote_symbol.is_empty() {
                return None;
            }
            let url = text(row, "url");
            Some(DexPair {
                chain_id: text(row, "chainId"),
                dex_id: text(row, "dexId"),
                pair_address: text(row, "pairAddress"),
                base_symbol,
                quote_symbol,
                price_usd: num(&row["priceUsd"]),
                liquidity_usd: num(&row["liquidity"]["usd"]),
                volume_h24_usd: num(&row["volume"]["h24"]),
                price_change_h24_pct: num(&row["priceChange"]["h24"]),
                market_cap_usd: num(&row["marketCap"]).or_else(|| num(&row["fdv"])),
                url: if url.starts_with("https://dexscreener.com/") {
                    url
                } else {
                    String::new()
                },
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.liquidity_usd
            .unwrap_or(0.0)
            .partial_cmp(&a.liquidity_usd.unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out.truncate(20);
    out
}

/// Searches DexScreener pairs live. Returns the pairs and
/// when they were fetched (ms), for the provenance line; the
/// result is for display only and is never stored.
pub fn search_dex_pairs(query: &str) -> Result<(Vec<DexPair>, i64)> {
    if query.trim().is_empty() {
        return Ok((Vec::new(), provider::now_ms()));
    }
    let v = provider::get_json(&Shared, &dex_search_url(query))?;
    Ok((parse_dex_pairs(&v), provider::now_ms()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_small_honest_and_keyless() {
        assert_eq!(LLAMA_CATALOG.len(), 4);
        for s in LLAMA_CATALOG {
            assert!(s.id.starts_with("LLAMA:"), "{}", s.id);
            assert_eq!(s.units, "US dollars");
            assert_eq!(s.frequency, "daily");
            assert!(s.licence.contains("personal non-commercial"), "{}", s.id);
            assert!(s.licence.contains("no export"), "{}", s.id);
            // Only the official free hosts, no key in any URL.
            assert!(
                s.metric.starts_with("https://api.llama.fi/")
                    || s.metric.starts_with("https://stablecoins.llama.fi/"),
                "{}",
                s.metric
            );
            assert!(!s.metric.contains("pro-api"), "{}", s.metric);
        }
        assert!(llama_series("LLAMA:TVL").is_some());
        assert!(llama_series("LLAMA:NOPE").is_none());
    }

    #[test]
    fn parses_tvl_days_last_point_wins() {
        // 2026-12-20 and 2026-12-21 UTC, the second day twice
        // (hourly updates): the last point of the day is kept.
        let v: serde_json::Value = serde_json::from_str(
            r#"[
              {"date": 1797724800, "tvl": 100.0},
              {"date": "1797811200", "tvl": 110.0},
              {"date": 1797822000, "tvl": 120.0},
              {"date": 1797897600, "tvl": null},
              {"date": 1797897600, "tvl": 0},
              {"tvl": 5}
            ]"#,
        )
        .unwrap();
        let obs = parse_tvl(&v);
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].date, "2026-12-20");
        assert_eq!(obs[0].value, 100.0);
        assert_eq!(obs[1].date, "2026-12-21");
        assert_eq!(obs[1].value, 120.0);
        assert_eq!(obs[1].published, None);
        assert!(parse_tvl(&serde_json::json!({"error": "x"})).is_empty());
    }

    #[test]
    fn parses_stablecoin_usd_pegged_total_only() {
        let v: serde_json::Value = serde_json::from_str(
            r#"[
              {"date": 1797724800,
               "totalCirculating": {"peggedUSD": 1000, "peggedEUR": 50}},
              {"date": 1797811200,
               "totalCirculating": {"peggedUSD": 1100},
               "totalCirculatingUSD": {"peggedUSD": 1095}},
              {"date": 1797897600, "totalCirculating": {"peggedEUR": 60}}
            ]"#,
        )
        .unwrap();
        let obs = parse_stablecoins(&v);
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].value, 1000.0);
        // The USD-valued twin wins when both arrive; the euro
        // peg is never mixed into a dollar series.
        assert_eq!(obs[1].value, 1095.0);
        assert!(parse_stablecoins(&serde_json::json!([])).is_empty());
    }

    #[test]
    fn parses_dex_pairs_most_liquid_first() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"schemaVersion": "1.0.0", "pairs": [
              {"chainId": "solana", "dexId": "raydium",
               "url": "https://dexscreener.com/solana/abc",
               "pairAddress": "abc",
               "baseToken": {"symbol": "SOL"}, "quoteToken": {"symbol": "USDC"},
               "priceUsd": "123.45", "volume": {"h24": 1000},
               "priceChange": {"h24": -2.5},
               "liquidity": {"usd": 5000}, "fdv": 999},
              {"chainId": "ethereum", "dexId": "uniswap",
               "url": "https://example.com/not-dexscreener",
               "pairAddress": "0x1",
               "baseToken": {"symbol": "WETH"}, "quoteToken": {"symbol": "USDC"},
               "priceUsd": "3000", "liquidity": {"usd": 9000},
               "marketCap": 123456},
              {"chainId": "base", "dexId": "aerodrome",
               "baseToken": {"symbol": ""}, "quoteToken": {"symbol": "USDC"}}
            ]}"#,
        )
        .unwrap();
        let pairs = parse_dex_pairs(&v);
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0].base_symbol, "WETH");
        assert_eq!(pairs[0].liquidity_usd, Some(9000.0));
        // A foreign URL is dropped, never linked.
        assert_eq!(pairs[0].url, "");
        assert_eq!(pairs[1].price_usd, Some(123.45));
        assert_eq!(pairs[1].price_change_h24_pct, Some(-2.5));
        assert_eq!(pairs[1].market_cap_usd, Some(999.0));
        assert!(parse_dex_pairs(&serde_json::json!({"pairs": null})).is_empty());
        // The query is encoded, the host is the official one.
        assert_eq!(
            dex_search_url("SOL / USDC"),
            "https://api.dexscreener.com/latest/dex/search?q=SOL%20%2F%20USDC"
        );
    }
}
