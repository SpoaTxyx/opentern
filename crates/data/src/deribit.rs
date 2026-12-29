//! Deribit DVOL implied-volatility indices (BTC/ETH),
//! from Deribit's public API (terms and endpoint checked
//! 2026-12-28 against docs.deribit.com and the live
//! endpoint that day, which answered daily closes in
//! percent — 45.69, not 0.4569):
//!
//! - `public/get_volatility_index_data`, no key and no
//!   account, daily resolution, history from March 2021
//!   (the DVOL launch). Two calls at most twice a day,
//!   paged by the reply's `continuation`.
//! - DVOL is Deribit's 30-day implied volatility from
//!   its BTC/ETH options, a VIX-like gauge for crypto;
//!   the daily close is stored, in percent.
//!
//! Licence: Deribit market data is for personal use
//! only; aggregating, reselling, publishing or
//! forwarding it needs written approval. So the series
//! live only in the local database (`personal_only`),
//! are never exported or redistributed, and carry
//! Deribit's attribution in their provenance.
//!
//! Privacy: Deribit receives the user's IP and the
//! currency asked for. Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Result, Shared};

/// One Deribit catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`DERIBIT:BTC_DVOL`).
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    pub adjusted: bool,
    pub licence: &'static str,
    pub note: &'static str,
    /// Deribit currency (`BTC`).
    pub currency: &'static str,
}

const LICENCE: &str =
    "Deribit market data, personal use only: stored locally, no export or redistribution. Source: Deribit DVOL index.";
const SOURCE: &str = "Deribit DVOL";
const CAT: &str = "Crypto · Options implied volatility (Deribit)";
const NOTE: &str = "Deribit DVOL 30-day implied volatility index from BTC/ETH options, daily close in percent, from March 2021. Personal use only: local database, no export.";

const fn make(id: &'static str, name: &'static str, currency: &'static str) -> Series {
    Series {
        id,
        name,
        category: CAT,
        source: SOURCE,
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: LICENCE,
        note: NOTE,
        currency,
    }
}

/// The Deribit cut: BTC and ETH DVOL daily closes.
pub const CATALOG: &[Series] = &[
    make(
        "DERIBIT:BTC_DVOL",
        "Bitcoin DVOL implied volatility 30d, % (Deribit)",
        "BTC",
    ),
    make(
        "DERIBIT:ETH_DVOL",
        "Ethereum DVOL implied volatility 30d, % (Deribit)",
        "ETH",
    ),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

const URL: &str = "https://www.deribit.com/api/v2/public/get_volatility_index_data";
/// 2021-03-01 UTC in ms: before the DVOL launch, so the
/// first sync asks the whole published history.
const START_MS: i64 = 1_614_556_800_000;

/// Days from civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Civil date from days since the epoch (inverse of
/// `days_from_civil`).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `YYYY-MM-DD` at UTC midnight in ms, if well-formed.
pub fn date_ms(date: &str) -> Option<i64> {
    let mut it = date.split('-');
    let (y, m, d): (i64, i64, i64) = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    if it.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400_000)
}

/// UTC date of a millisecond timestamp.
pub fn ms_date(ms: i64) -> String {
    let (y, m, d) = civil_from_days(ms.div_euclid(86_400_000));
    format!("{y:04}-{m:02}-{d:02}")
}

/// One reply's rows (`[ts, open, high, low, close]`) as
/// daily closes in percent, plus the `continuation`
/// timestamp to page with, when Deribit sends one.
pub fn parse(v: &serde_json::Value) -> (Vec<Observation>, Option<i64>) {
    let result = &v["result"];
    let continuation = result["continuation"].as_i64();
    let mut out: Vec<Observation> = result["data"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let ts = row.get(0)?.as_i64()?;
                    let close = provider::num(row.get(4)?).filter(|n| n.is_finite() && *n > 0.0)?;
                    Some(Observation {
                        date: ms_date(ts),
                        value: close,
                        published: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| a.date.cmp(&b.date));
    out.dedup_by(|a, b| a.date == b.date);
    (out, continuation)
}

/// Fetches one currency's daily DVOL from `from`
/// (`YYYY-MM-DD`; empty asks from the 2021 launch),
/// paging by continuation (capped) and spaced.
pub fn fetch(s: &Series, from: &str) -> Result<Vec<Observation>> {
    let start = date_ms(from).unwrap_or(START_MS);
    let mut end = provider::now_ms();
    let mut all: Vec<Observation> = Vec::new();
    for _ in 0..20 {
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "public/get_volatility_index_data",
            "params": {
                "currency": s.currency,
                "start_timestamp": start,
                "end_timestamp": end,
                "resolution": "1D",
            },
        });
        let v = provider::post_json(&Shared, URL, &body)?;
        if let Some(err) = v.get("error") {
            return Err(provider::Error::Bad(format!(
                "Deribit refused the DVOL request: {}",
                err["message"].as_str().unwrap_or("unknown error")
            )));
        }
        let (obs, continuation) = parse(&v);
        all.extend(obs);
        // Deribit pages backwards: the continuation is the
        // next window's end, the start stays put.
        match continuation {
            Some(next_end) if next_end > start && next_end < end => {
                end = next_end;
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            _ => break,
        }
    }
    all.sort_by(|a, b| a.date.cmp(&b.date));
    all.dedup_by(|a, b| a.date == b.date);
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_complete_and_honest() {
        assert_eq!(CATALOG.len(), 2);
        for s in CATALOG {
            assert!(s.id.starts_with("DERIBIT:") && s.id.ends_with("_DVOL"), "{}", s.id);
            assert_eq!(s.units, "percent");
            assert!(s.licence.contains("personal use only"), "{}", s.id);
            assert!(s.licence.contains("no export"), "{}", s.id);
        }
        assert_eq!(ms_date(START_MS), "2021-03-01");
        assert_eq!(date_ms("2021-03-01"), Some(START_MS));
        assert_eq!(date_ms("2026-13-01"), None);
    }

    #[test]
    fn parses_daily_closes_in_percent() {
        // Shape and scale as the live endpoint answered on
        // 2026-12-28: closes like 47.0, already percent.
        let v: serde_json::Value = serde_json::from_str(
            r#"{"jsonrpc":"2.0","result":{"data":[
                [1765929600000,45.69,47.99,44.86,47.0],
                [1766016000000,47.0,47.55,44.77,47.48]
            ],"continuation":null}}"#,
        )
        .unwrap();
        let (got, cont) = parse(&v);
        assert_eq!(cont, None);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].date, "2025-12-17");
        assert_eq!(got[0].value, 47.0);
        assert_eq!(got[1].value, 47.48);
        assert!(parse(&serde_json::json!({})).0.is_empty());
    }
}
