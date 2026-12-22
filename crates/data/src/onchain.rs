//! Daily on-chain series for the cycle database, from two free
//! sources (terms checked 2026-12-22):
//!
//! - Coin Metrics Community (`community-api.coinmetrics.io/v4`):
//!   no key, daily BTC/ETH metrics under CC BY-NC 4.0 with
//!   attribution, local personal storage allowed, at most
//!   10 requests per 6 seconds per IP. Only metrics the public
//!   catalogue (`/catalog-v2/asset-metrics`) confirms for the
//!   asset are asked for; realized cap and SOPR are not in
//!   Community (403) and are never requested. Realized price and
//!   NUPL are derived here from PriceUSD and CapMVRVCur and say
//!   so in their provenance.
//! - BGeometrics (`api.bgeometrics.com/v1/…`): the user's free
//!   key (registration, no card), 10 requests/hour and 15/day,
//!   last 4 years, most series without the most recent 7 days
//!   on the free plan. Personal use: collecting within the
//!   limits and storing locally without a time limit is
//!   allowed; sharing or selling the data or the key is not.
//!   Slugs are copied from the provider's OpenAPI document
//!   (the one its Scalar page loads), never guessed. The key
//!   travels in the `Authorization: Bearer` header, never in
//!   the URL, and is never validated on its own: validating
//!   would burn the 15/day quota, so the first sync is the
//!   check and its result lands in the sync log.
//!
//! Both land in the same local `history.db` as FRED and Europe,
//! chart as `CM:BTC_MVRV`, `BGEO:BTC_SOPR`, … and stay personal
//! and local: no export, no redistribution (see `history`).
//!
//! Privacy: each provider receives the user's IP and the series
//! asked for; BGeometrics also receives its own key. Nothing
//! else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Result, Shared};
use std::collections::BTreeMap;

/// One on-chain catalogue series and where to fetch it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`CM:BTC_MVRV`).
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    pub adjusted: bool,
    pub licence: &'static str,
    pub note: &'static str,
    /// The provider's own name for it: a Coin Metrics metric
    /// (`CapMVRVCur`) or a BGeometrics slug (`mvrv`). Empty for
    /// a series derived locally from other stored inputs.
    pub metric: &'static str,
}

const CM_LICENCE: &str =
    "CC BY-NC 4.0 (Coin Metrics Community): attribution, non-commercial, local personal storage; no export or redistribution.";
const CM_SOURCE: &str = "Coin Metrics Community";
const BGEO_LICENCE: &str =
    "BGeometrics free plan, personal use: local storage allowed, no sharing, selling or redistribution; no export.";
const BGEO_SOURCE: &str = "BGeometrics";

const fn cm(
    id: &'static str,
    name: &'static str,
    category: &'static str,
    units: &'static str,
    note: &'static str,
    metric: &'static str,
) -> Series {
    Series {
        id,
        name,
        category,
        source: CM_SOURCE,
        units,
        frequency: "daily",
        adjusted: false,
        licence: CM_LICENCE,
        note,
        metric,
    }
}

const fn bgeo(
    id: &'static str,
    name: &'static str,
    units: &'static str,
    note: &'static str,
    metric: &'static str,
) -> Series {
    Series {
        id,
        name,
        category: "Crypto on-chain · Bitcoin",
        source: BGEO_SOURCE,
        units,
        frequency: "daily",
        adjusted: false,
        licence: BGEO_LICENCE,
        note,
        metric,
    }
}

/// Coin Metrics Community, BTC then ETH. Every metric here was
/// confirmed for its asset in `/catalog-v2/asset-metrics` on
/// 2026-12-22 (community, daily). ETH has no hashrate series:
/// its catalogue entry ends 2022-09-14 (the Merge), so it is
/// left out rather than stored frozen. Realized price and NUPL
/// are derived locally (empty `metric`).
pub const CM_CATALOG: &[Series] = &[
    cm(
        "CM:BTC_PRICE",
        "Bitcoin price, daily (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "US dollars",
        "Coin Metrics PriceUSD, daily reference price.",
        "PriceUSD",
    ),
    cm(
        "CM:BTC_MVRV",
        "Bitcoin MVRV ratio (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "ratio",
        "Market cap over realized cap (CapMVRVCur).",
        "CapMVRVCur",
    ),
    cm(
        "CM:BTC_REALIZED_PRICE",
        "Bitcoin realized price, derived (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "US dollars",
        "Derived on this computer: PriceUSD / CapMVRVCur. Not a Coin Metrics series; realized cap is not in Community.",
        "",
    ),
    cm(
        "CM:BTC_NUPL",
        "Bitcoin NUPL, derived (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "ratio",
        "Derived on this computer: 1 - 1/CapMVRVCur (net unrealized profit/loss).",
        "",
    ),
    cm(
        "CM:BTC_ADR_ACT",
        "Bitcoin active addresses (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "addresses",
        "Unique addresses active that day (AdrActCnt).",
        "AdrActCnt",
    ),
    cm(
        "CM:BTC_TX_CNT",
        "Bitcoin transactions (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "transactions",
        "Transactions that day (TxCnt).",
        "TxCnt",
    ),
    cm(
        "CM:BTC_HASHRATE",
        "Bitcoin hash rate (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "terahashes per second",
        "Mean hash rate that day (HashRate).",
        "HashRate",
    ),
    cm(
        "CM:BTC_FLOW_IN_EX",
        "Bitcoin flow into exchanges (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "bitcoin",
        "BTC sent to known exchange addresses that day (FlowInExNtv).",
        "FlowInExNtv",
    ),
    cm(
        "CM:BTC_FLOW_OUT_EX",
        "Bitcoin flow out of exchanges (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "bitcoin",
        "BTC sent from known exchange addresses that day (FlowOutExNtv).",
        "FlowOutExNtv",
    ),
    cm(
        "CM:BTC_SUPPLY_EX",
        "Bitcoin supply on exchanges (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "bitcoin",
        "BTC held at known exchange addresses (SplyExNtv).",
        "SplyExNtv",
    ),
    cm(
        "CM:BTC_MKTCAP",
        "Bitcoin market cap (Coin Metrics)",
        "Crypto on-chain · Bitcoin",
        "US dollars",
        "Current market capitalization (CapMrktCurUSD).",
        "CapMrktCurUSD",
    ),
    cm(
        "CM:ETH_PRICE",
        "Ethereum price, daily (Coin Metrics)",
        "Crypto on-chain · Ethereum",
        "US dollars",
        "Coin Metrics PriceUSD, daily reference price.",
        "PriceUSD",
    ),
    cm(
        "CM:ETH_MVRV",
        "Ethereum MVRV ratio (Coin Metrics)",
        "Crypto on-chain · Ethereum",
        "ratio",
        "Market cap over realized cap (CapMVRVCur).",
        "CapMVRVCur",
    ),
    cm(
        "CM:ETH_REALIZED_PRICE",
        "Ethereum realized price, derived (Coin Metrics)",
        "Crypto on-chain · Ethereum",
        "US dollars",
        "Derived on this computer: PriceUSD / CapMVRVCur. Not a Coin Metrics series; realized cap is not in Community.",
        "",
    ),
    cm(
        "CM:ETH_NUPL",
        "Ethereum NUPL, derived (Coin Metrics)",
        "Crypto on-chain · Ethereum",
        "ratio",
        "Derived on this computer: 1 - 1/CapMVRVCur (net unrealized profit/loss).",
        "",
    ),
    cm(
        "CM:ETH_ADR_ACT",
        "Ethereum active addresses (Coin Metrics)",
        "Crypto on-chain · Ethereum",
        "addresses",
        "Unique addresses active that day (AdrActCnt).",
        "AdrActCnt",
    ),
    cm(
        "CM:ETH_TX_CNT",
        "Ethereum transactions (Coin Metrics)",
        "Crypto on-chain · Ethereum",
        "transactions",
        "Transactions that day (TxCnt).",
        "TxCnt",
    ),
    cm(
        "CM:ETH_FLOW_IN_EX",
        "Ethereum flow into exchanges (Coin Metrics)",
        "Crypto on-chain · Ethereum",
        "ether",
        "ETH sent to known exchange addresses that day (FlowInExNtv).",
        "FlowInExNtv",
    ),
    cm(
        "CM:ETH_FLOW_OUT_EX",
        "Ethereum flow out of exchanges (Coin Metrics)",
        "Crypto on-chain · Ethereum",
        "ether",
        "ETH sent from known exchange addresses that day (FlowOutExNtv).",
        "FlowOutExNtv",
    ),
    cm(
        "CM:ETH_SUPPLY_EX",
        "Ethereum supply on exchanges (Coin Metrics)",
        "Crypto on-chain · Ethereum",
        "ether",
        "ETH held at known exchange addresses (SplyExNtv).",
        "SplyExNtv",
    ),
    cm(
        "CM:ETH_MKTCAP",
        "Ethereum market cap (Coin Metrics)",
        "Crypto on-chain · Ethereum",
        "US dollars",
        "Current market capitalization (CapMrktCurUSD).",
        "CapMrktCurUSD",
    ),
];

/// BGeometrics Bitcoin cycle indicators. Slugs copied from the
/// provider's OpenAPI document on 2026-12-22; twelve series so
/// one full refresh fits the free 15 requests/day with room to
/// spare (the update asks at most 12 per run). On the free
/// plan most series arrive without the most recent 7 days
/// (SOPR/MVRV family and STH/LTH splits currently do not lag);
/// the stored dates say what actually arrived, nothing is
/// backfilled or invented.
pub const BGEO_CATALOG: &[Series] = &[
    bgeo(
        "BGEO:BTC_MVRV",
        "Bitcoin MVRV ratio (BGeometrics)",
        "ratio",
        "Market value over realized value.",
        "mvrv",
    ),
    bgeo(
        "BGEO:BTC_MVRV_ZSCORE",
        "Bitcoin MVRV Z-score (BGeometrics)",
        "standard deviations",
        "MVRV Z-score over the full history BGeometrics uses.",
        "mvrv-zscore",
    ),
    bgeo(
        "BGEO:BTC_NUPL",
        "Bitcoin NUPL (BGeometrics)",
        "ratio",
        "Net unrealized profit/loss.",
        "nupl",
    ),
    bgeo(
        "BGEO:BTC_REALIZED_PRICE",
        "Bitcoin realized price (BGeometrics)",
        "US dollars",
        "Realized cap over supply; on the free plan it may lag 7 days.",
        "realized-price",
    ),
    bgeo(
        "BGEO:BTC_SOPR",
        "Bitcoin SOPR (BGeometrics)",
        "ratio",
        "Spent output profit ratio.",
        "sopr",
    ),
    bgeo(
        "BGEO:BTC_STH_SOPR",
        "Bitcoin short-term holder SOPR (BGeometrics)",
        "ratio",
        "SOPR for coins last moved under 155 days ago.",
        "sth-sopr",
    ),
    bgeo(
        "BGEO:BTC_LTH_SOPR",
        "Bitcoin long-term holder SOPR (BGeometrics)",
        "ratio",
        "SOPR for coins last moved 155+ days ago.",
        "lth-sopr",
    ),
    bgeo(
        "BGEO:BTC_STH_MVRV",
        "Bitcoin short-term holder MVRV (BGeometrics)",
        "ratio",
        "MVRV for coins last moved under 155 days ago.",
        "sth-mvrv",
    ),
    bgeo(
        "BGEO:BTC_LTH_MVRV",
        "Bitcoin long-term holder MVRV (BGeometrics)",
        "ratio",
        "MVRV for coins last moved 155+ days ago.",
        "lth-mvrv",
    ),
    bgeo(
        "BGEO:BTC_SUPPLY_IN_PROFIT_PCT",
        "Bitcoin supply in profit, percent (BGeometrics)",
        "percent of supply",
        "Share of supply whose last move was below the current price.",
        "supply-in-profit-pct",
    ),
    bgeo(
        "BGEO:BTC_PUELL",
        "Bitcoin Puell multiple (BGeometrics)",
        "ratio",
        "Daily miner revenue over its 365-day average.",
        "puell-multiple",
    ),
    bgeo(
        "BGEO:BTC_HASHRATE",
        "Bitcoin hash rate (BGeometrics)",
        "hash rate (BGeometrics units)",
        "Network hash rate as BGeometrics publishes it.",
        "hashrate",
    ),
];

pub fn cm_series(id: &str) -> Option<&'static Series> {
    CM_CATALOG.iter().find(|s| s.id == id)
}

pub fn bgeo_series(id: &str) -> Option<&'static Series> {
    BGEO_CATALOG.iter().find(|s| s.id == id)
}

pub fn series(id: &str) -> Option<&'static Series> {
    cm_series(id).or_else(|| bgeo_series(id))
}

/// The Coin Metrics assets we sync, with their catalogue prefix.
pub const CM_ASSETS: [(&str, &str); 2] = [("btc", "CM:BTC_"), ("eth", "CM:ETH_")];

/// The metrics to ask Coin Metrics for one asset: every
/// non-derived catalogue metric of that asset, once each.
pub fn cm_metrics(prefix: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for s in CM_CATALOG.iter().filter(|s| s.id.starts_with(prefix)) {
        if !s.metric.is_empty() && !out.contains(&s.metric) {
            out.push(s.metric);
        }
    }
    out
}

/// One Coin Metrics request for an asset: all its metrics,
/// daily, oldest first, a whole history in one page
/// (`page_size` 10000 covers BTC since 2010). `from` is the
/// incremental start (`YYYY-MM-DD`); empty asks everything.
pub fn cm_url(asset: &str, prefix: &str, from: &str) -> String {
    let mut url = format!(
        "https://community-api.coinmetrics.io/v4/timeseries/asset-metrics\
         ?assets={asset}&metrics={}&frequency=1d&page_size=10000&paging_from=start",
        cm_metrics(prefix).join(",")
    );
    if !from.is_empty() {
        url.push_str(&format!("&start_time={from}"));
    }
    url
}

/// Parses one Coin Metrics reply for one asset into observations
/// per stored series id, deriving realized price and NUPL from
/// PriceUSD and CapMVRVCur of the same day. Numbers arrive as
/// JSON strings; nulls (and the `*-status` side fields) are
/// skipped, never stored as zero. Returns the next page's URL
/// when the reply carries one.
pub fn parse_coinmetrics(
    v: &serde_json::Value,
    prefix: &str,
) -> (BTreeMap<&'static str, Vec<Observation>>, Option<String>) {
    let mut out: BTreeMap<&'static str, Vec<Observation>> = BTreeMap::new();
    let rows = v["data"].as_array().cloned().unwrap_or_default();
    for row in &rows {
        let Some(date) = row["time"].as_str().map(|t| t[..10.min(t.len())].to_string()) else {
            continue;
        };
        if date.len() != 10 {
            continue;
        }
        let get = |metric: &str| provider::num(&row[metric]).filter(|n| n.is_finite());
        for s in CM_CATALOG.iter().filter(|s| s.id.starts_with(prefix)) {
            let value = if !s.metric.is_empty() {
                get(s.metric)
            } else if s.id.ends_with("_REALIZED_PRICE") {
                match (get("PriceUSD"), get("CapMVRVCur")) {
                    (Some(price), Some(mvrv)) if mvrv != 0.0 => Some(price / mvrv),
                    _ => None,
                }
            } else if s.id.ends_with("_NUPL") {
                match get("CapMVRVCur") {
                    Some(mvrv) if mvrv != 0.0 => Some(1.0 - 1.0 / mvrv),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(value) = value.filter(|n| n.is_finite()) {
                out.entry(s.id).or_default().push(Observation {
                    date: date.clone(),
                    value,
                    published: None,
                });
            }
        }
    }
    for obs in out.values_mut() {
        obs.sort_by(|a, b| a.date.cmp(&b.date));
    }
    let next = v["next_page_url"]
        .as_str()
        .filter(|u| u.starts_with("https://community-api.coinmetrics.io/"))
        .map(str::to_string);
    (out, next)
}

/// Fetches one asset's Coin Metrics metrics (following pages,
/// at most a handful: a full daily history is one page).
pub fn fetch_coinmetrics(
    asset: &str,
    prefix: &str,
    from: &str,
) -> Result<BTreeMap<&'static str, Vec<Observation>>> {
    let mut url = cm_url(asset, prefix, from);
    let mut all: BTreeMap<&'static str, Vec<Observation>> = BTreeMap::new();
    for _ in 0..5 {
        let v = provider::get_json(&Shared, &url)?;
        let (page, next) = parse_coinmetrics(&v, prefix);
        for (id, obs) in page {
            all.entry(id).or_default().extend(obs);
        }
        match next {
            Some(n) => url = n,
            None => break,
        }
    }
    Ok(all)
}

/// One BGeometrics request for one metric. `from` is the
/// incremental start (`YYYY-MM-DD`, the OpenAPI `startday`);
/// empty asks the whole range the free plan serves (4 years).
/// The key never goes in this URL.
pub fn bgeo_url(slug: &str, from: &str) -> String {
    let mut url = format!("https://api.bgeometrics.com/v1/{slug}?size=10000");
    if !from.is_empty() {
        url.push_str(&format!("&startday={from}"));
    }
    url
}

/// Parses a BGeometrics reply: an ascending JSON array of
/// `{"d":"2022-07-09","unixTs":…,"mvrv":0.9794}`. The value
/// field is named after the metric, so it is read as the one
/// numeric field that is not `unixTs`; a row with none, or with
/// several, is skipped rather than guessed. Dates come from
/// `d`; nothing is invented for missing days.
pub fn parse_bgeometrics(v: &serde_json::Value) -> Vec<Observation> {
    let Some(rows) = v.as_array() else {
        return Vec::new();
    };
    let mut out: Vec<Observation> = rows
        .iter()
        .filter_map(|row| {
            let date = row["d"].as_str()?.to_string();
            if date.len() != 10 {
                return None;
            }
            let mut values = row
                .as_object()?
                .iter()
                .filter(|(k, _)| k.as_str() != "unixTs" && k.as_str() != "d")
                .filter_map(|(_, val)| provider::num(val))
                .filter(|n| n.is_finite());
            let value = values.next()?;
            if values.next().is_some() {
                return None;
            }
            Some(Observation {
                date,
                value,
                published: None,
            })
        })
        .collect();
    out.sort_by(|a, b| a.date.cmp(&b.date));
    out.dedup_by(|a, b| a.date == b.date);
    out
}

/// Fetches one BGeometrics metric with the user's free key in
/// the Authorization header. A refused key reads as the usual
/// "check it in Settings" error; quota answers pause the
/// service through `limits` like every other provider.
pub fn fetch_bgeometrics(key: &str, s: &Series, from: &str) -> Result<Vec<Observation>> {
    let auth = format!("Bearer {key}");
    let v = provider::get_json_with(&Shared, &bgeo_url(s.metric, from), &[("Authorization", &auth)])?;
    Ok(parse_bgeometrics(&v))
}

/// How long a BGeometrics series may go without an update
/// before it is due again: daily data, a 15/day free quota, so
/// once a day is both enough and all the quota allows.
pub const BGEO_STALE_MS: i64 = 24 * 3_600_000;
/// Requests one BGeometrics run may spend: under the free
/// 15/day (and 10/hour) even if the catalogue grows past it.
pub const BGEO_BUDGET: usize = 12;

/// Which BGeometrics series are due, oldest update first, at
/// most the run's budget: when the catalogue outgrows the
/// quota the stalest rotate in instead of the same head of the
/// list always winning. `updated` is (series id, last update
/// ms, 0 = never).
pub fn bgeo_due(updated: &[(&'static str, i64)], now: i64) -> Vec<&'static str> {
    let mut due: Vec<(&'static str, i64)> = updated
        .iter()
        .copied()
        .filter(|(_, at)| now - at >= BGEO_STALE_MS)
        .collect();
    due.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(b.0)));
    due.into_iter().take(BGEO_BUDGET).map(|(id, _)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogues_are_complete_and_honest() {
        assert_eq!(CM_CATALOG.len(), 21);
        assert_eq!(BGEO_CATALOG.len(), 12);
        let mut ids: Vec<&str> = CM_CATALOG.iter().chain(BGEO_CATALOG).map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 33);
        for s in CM_CATALOG {
            assert!(s.id.starts_with("CM:"), "{}", s.id);
            assert!(s.licence.contains("CC BY-NC 4.0"), "{}", s.id);
            // Community has no realized cap or SOPR: never asked.
            assert!(!matches!(s.metric, "CapRealUSD" | "SOPR"), "{}", s.id);
        }
        // ETH hashrate froze at the Merge: not catalogued.
        assert!(cm_series("CM:ETH_HASHRATE").is_none());
        assert!(cm_series("CM:BTC_HASHRATE").is_some());
        for s in BGEO_CATALOG {
            assert!(s.id.starts_with("BGEO:"), "{}", s.id);
            assert!(!s.metric.is_empty() && !s.metric.contains(' '), "{}", s.id);
            assert!(s.licence.contains("personal"), "{}", s.id);
        }
        // One request per asset carries each metric once.
        let btc = cm_metrics("CM:BTC_");
        assert_eq!(btc.len(), 9);
        assert!(btc.contains(&"CapMVRVCur") && btc.contains(&"HashRate"));
        assert_eq!(cm_metrics("CM:ETH_").len(), 8);
        let url = cm_url("btc", "CM:BTC_", "");
        assert!(url.starts_with("https://community-api.coinmetrics.io/v4/"));
        assert!(url.contains("page_size=10000") && url.contains("paging_from=start"));
        assert!(!url.contains("start_time"));
        assert!(cm_url("eth", "CM:ETH_", "2026-11-01").contains("&start_time=2026-11-01"));
        // The BGeometrics key never travels in a URL.
        assert_eq!(
            bgeo_url("mvrv", ""),
            "https://api.bgeometrics.com/v1/mvrv?size=10000"
        );
        assert!(bgeo_url("sopr", "2026-12-01").contains("&startday=2026-12-01"));
    }

    #[test]
    fn parses_coinmetrics_strings_nulls_and_derives() {
        // Recorded shape, 2026-12-22: numbers as strings, null
        // for a metric the asset lacks that day, *-status side
        // fields beside the values.
        let v: serde_json::Value = serde_json::from_str(
            r#"{"data":[
              {"asset":"btc","time":"2026-12-20T00:00:00.000000000Z",
               "PriceUSD":"100000","CapMVRVCur":"2.0","AdrActCnt":"671557",
               "HashRate":null,"FlowInExNtv":"30309.6",
               "FlowInExNtv-status":"flash"},
              {"asset":"btc","time":"2026-12-21T00:00:00.000000000Z",
               "PriceUSD":"90000","CapMVRVCur":"0.9","AdrActCnt":"603942"}
            ]}"#,
        )
        .unwrap();
        let (out, next) = parse_coinmetrics(&v, "CM:BTC_");
        assert!(next.is_none());
        assert_eq!(out["CM:BTC_PRICE"].len(), 2);
        assert_eq!(out["CM:BTC_PRICE"][0].value, 100_000.0);
        assert_eq!(out["CM:BTC_PRICE"][0].date, "2026-12-20");
        assert_eq!(out["CM:BTC_PRICE"][0].published, None);
        // Nulls are skipped, never zero.
        assert!(!out.contains_key("CM:BTC_HASHRATE"));
        assert_eq!(out["CM:BTC_FLOW_IN_EX"].len(), 1);
        // Derived locally, labelled as such in the catalogue.
        assert_eq!(out["CM:BTC_REALIZED_PRICE"][0].value, 50_000.0);
        assert_eq!(out["CM:BTC_REALIZED_PRICE"][1].value, 100_000.0);
        assert_eq!(out["CM:BTC_NUPL"][0].value, 0.5);
        assert!((out["CM:BTC_NUPL"][1].value - (1.0 - 1.0 / 0.9)).abs() < 1e-12);
        assert!(cm_series("CM:BTC_REALIZED_PRICE").unwrap().note.contains("Derived"));
        // A foreign next-page URL is not followed.
        let v: serde_json::Value =
            serde_json::from_str(r#"{"data":[],"next_page_url":"https://example.com/x"}"#).unwrap();
        assert!(parse_coinmetrics(&v, "CM:BTC_").1.is_none());
    }

    #[test]
    fn parses_bgeometrics_rows_by_their_one_value() {
        let v: serde_json::Value = serde_json::from_str(
            r#"[
              {"d":"2022-07-09","unixTs":1657324800,"mvrv":0.9794},
              {"d":"2022-07-10","unixTs":1657411200,"mvrv":1.01},
              {"d":"2022-07-11","unixTs":1657497600},
              {"d":"2022-07-12","unixTs":1657584000,"a":1,"b":2},
              {"unixTs":1657670400,"mvrv":1.2}
            ]"#,
        )
        .unwrap();
        let obs = parse_bgeometrics(&v);
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].date, "2022-07-09");
        assert_eq!(obs[0].value, 0.9794);
        assert_eq!(obs[1].value, 1.01);
        assert!(parse_bgeometrics(&serde_json::json!({"error": "quota"})).is_empty());
        assert!(parse_bgeometrics(&serde_json::json!([])).is_empty());
    }

    #[test]
    fn bgeometrics_budget_rotates_the_stalest_first() {
        let now = 100 * BGEO_STALE_MS;
        // Fresh series are not due; never-updated ones are.
        let updated: Vec<(&'static str, i64)> = BGEO_CATALOG
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id, if i == 0 { now } else { 0 }))
            .collect();
        let due = bgeo_due(&updated, now);
        assert_eq!(due.len(), 11);
        assert!(!due.contains(&BGEO_CATALOG[0].id));
        // A catalogue bigger than the budget spends the budget
        // on the stalest, in order, and no more.
        let many: Vec<(&'static str, i64)> = (0..20)
            .map(|i| {
                let id: &'static str = Box::leak(format!("BGEO:S{i:02}").into_boxed_str());
                (id, now - (20 - i as i64) * BGEO_STALE_MS)
            })
            .collect();
        let due = bgeo_due(&many, now);
        assert_eq!(due.len(), BGEO_BUDGET);
        assert_eq!(due[0], "BGEO:S00");
        assert_eq!(due[BGEO_BUDGET - 1], "BGEO:S11");
    }
}
