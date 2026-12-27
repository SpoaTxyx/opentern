//! Energy series for the commodities block, from the U.S. Energy
//! Information Administration (terms checked 2026-12-27 against
//! eia.gov/opendata and the EIA copyrights-and-reuse policy):
//!
//! - API v2 (`api.eia.gov/v2`) with the user's own free key
//!   (registration at eia.gov/opendata; the key arrives by
//!   email). The key travels only as the `api_key` parameter to
//!   api.eia.gov, as the API requires; it is never stored in
//!   the database, a URL we keep, a log or an error message,
//!   and it is never validated on its own — the first sync is
//!   the check and its result lands in the sync log.
//! - EIA publications are U.S. government works in the public
//!   domain: the data may be used and distributed with the
//!   acknowledgement "Source: U.S. Energy Information
//!   Administration", so local storage (and personal export)
//!   is allowed with that attribution visible.
//! - At most 5,000 rows per JSON response; the published
//!   throttle guide is roughly 9,000 requests/hour and under
//!   5/second. This cut asks for six series at most twice a
//!   day, spaced out — nowhere near either bound.
//!
//! Coverage is honest about what it is: daily spot prices
//! (WTI, Brent, Henry Hub — not futures, not real time) and
//! weekly petroleum inventories (published Wednesdays 10:30
//! ET). Metals and agriculture have no clean free official
//! daily source in this cut and stay on the labelled Yahoo
//! symbols; CME is never scraped. Series land in the same
//! local `history.db` as FRED and Europe and chart as
//! `EIA:RWTC`, `EIA:WCESTUS1`, …
//!
//! Privacy: EIA receives the user's IP, their own key and the
//! series asked for. Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};

/// One EIA catalogue series and where to fetch it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`EIA:RWTC`).
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    pub adjusted: bool,
    pub licence: &'static str,
    pub note: &'static str,
    /// API v2 route (`petroleum/pri/spt`).
    pub route: &'static str,
    /// EIA's own series id, the `series` facet (`RWTC`).
    pub series_id: &'static str,
}

const LICENCE: &str = "Source: U.S. Energy Information Administration. U.S. government data in the public domain: reuse and local storage allowed with this attribution.";
const SOURCE: &str = "U.S. Energy Information Administration (EIA)";

#[allow(clippy::too_many_arguments)]
const fn make(
    id: &'static str,
    name: &'static str,
    category: &'static str,
    units: &'static str,
    frequency: &'static str,
    note: &'static str,
    route: &'static str,
    series_id: &'static str,
) -> Series {
    Series {
        id,
        name,
        category,
        source: SOURCE,
        units,
        frequency,
        adjusted: false,
        licence: LICENCE,
        note,
        route,
        series_id,
    }
}

/// The first commodities cut: three daily spot prices and
/// three weekly petroleum inventories, all primary EIA
/// series. `FRED:DCOILWTICO` (WTI via FRED) stays as it was;
/// this is the same market from the primary source, not a
/// duplicate row.
pub const CATALOG: &[Series] = &[
    make(
        "EIA:RWTC",
        "Crude oil WTI spot price, daily (EIA)",
        "Commodities · Energy spot",
        "dollars per barrel",
        "daily",
        "Cushing, OK WTI spot price, daily. A spot price, not a futures contract and not real time.",
        "petroleum/pri/spt",
        "RWTC",
    ),
    make(
        "EIA:RBRTE",
        "Crude oil Brent spot price, daily (EIA)",
        "Commodities · Energy spot",
        "dollars per barrel",
        "daily",
        "Europe Brent spot price, daily. A spot price, not a futures contract and not real time.",
        "petroleum/pri/spt",
        "RBRTE",
    ),
    make(
        "EIA:RNGWHHD",
        "Natural gas Henry Hub spot price, daily (EIA)",
        "Commodities · Energy spot",
        "dollars per million Btu",
        "daily",
        "Henry Hub natural gas spot price, daily. A spot price, not a futures contract and not real time.",
        "natural-gas/pri/fut",
        "RNGWHHD",
    ),
    make(
        "EIA:WCESTUS1",
        "US crude oil stocks excluding SPR, weekly (EIA)",
        "Commodities · Energy inventories",
        "thousand barrels",
        "weekly",
        "Commercial crude oil inventories excluding the Strategic Petroleum Reserve, week ending Friday, published Wednesdays 10:30 ET.",
        "petroleum/stoc/wstk",
        "WCESTUS1",
    ),
    make(
        "EIA:WGTSTUS1",
        "US motor gasoline stocks, weekly (EIA)",
        "Commodities · Energy inventories",
        "thousand barrels",
        "weekly",
        "Total motor gasoline inventories, week ending Friday, published Wednesdays 10:30 ET.",
        "petroleum/stoc/wstk",
        "WGTSTUS1",
    ),
    make(
        "EIA:WDISTUS1",
        "US distillate fuel oil stocks, weekly (EIA)",
        "Commodities · Energy inventories",
        "thousand barrels",
        "weekly",
        "Distillate fuel oil inventories, week ending Friday, published Wednesdays 10:30 ET.",
        "petroleum/stoc/wstk",
        "WDISTUS1",
    ),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// Rows per API v2 response: EIA's own JSON cap.
pub const PAGE: usize = 5_000;

/// One API v2 request for a series. The key is in the URL
/// because the API requires it there; this URL is built for
/// the request only and never stored or shown.
pub fn url(key: &str, s: &Series, from: &str, offset: usize) -> String {
    let mut url = format!(
        "https://api.eia.gov/v2/{}/data/?api_key={key}&frequency={}\
         &data[0]=value&facets[series][]={}\
         &sort[0][column]=period&sort[0][direction]=asc\
         &offset={offset}&length={PAGE}",
        s.route, s.frequency, s.series_id
    );
    if !from.is_empty() {
        url.push_str(&format!("&start={from}"));
    }
    url
}

/// Parses one API v2 reply for one series: observations plus
/// (rows in this page, total rows the API reports). Values
/// arrive as numbers or numeric strings; nulls and rows for
/// another series are skipped, never stored as zero.
pub fn parse(v: &serde_json::Value, s: &Series) -> (Vec<Observation>, usize, Option<usize>) {
    let rows = v["response"]["data"].as_array().cloned().unwrap_or_default();
    let total = provider::num(&v["response"]["total"]).map(|n| n as usize);
    let mut out: Vec<Observation> = rows
        .iter()
        .filter(|row| row["series"].as_str().is_none_or(|id| id == s.series_id))
        .filter_map(|row| {
            let date = row["period"].as_str()?.to_string();
            if date.len() != 10 {
                return None;
            }
            let value = provider::num(&row["value"]).filter(|n| n.is_finite())?;
            Some(Observation {
                date,
                value,
                published: None,
            })
        })
        .collect();
    out.sort_by(|a, b| a.date.cmp(&b.date));
    out.dedup_by(|a, b| a.date == b.date);
    (out, rows.len(), total)
}

/// Fetches one series, paging by offset past the 5,000-row
/// cap (a full daily spot history is two pages). `from` is
/// the incremental start (`YYYY-MM-DD`); empty asks
/// everything. A refused key reads as the usual "check it in
/// Settings" error, without the key or the URL in it.
pub fn fetch(key: &str, s: &Series, from: &str) -> Result<Vec<Observation>> {
    let mut all: Vec<Observation> = Vec::new();
    let mut offset = 0;
    for _ in 0..10 {
        let v = provider::get_json(&Shared, &url(key, s, from, offset)).map_err(|e| {
            let message = e.to_string();
            if message.contains("(401)") || message.contains("(403)") {
                Error::Bad(
                    "EIA refused the key. Check it in Settings → Data providers \
                     (free key from eia.gov/opendata, sent by email)."
                        .into(),
                )
            } else {
                e
            }
        })?;
        let (page, rows, total) = parse(&v, s);
        all.extend(page);
        offset += rows;
        if rows < PAGE || total.is_some_and(|t| offset >= t) {
            break;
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
        assert_eq!(CATALOG.len(), 6);
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 6);
        for s in CATALOG {
            assert!(s.id.starts_with("EIA:"), "{}", s.id);
            assert_eq!(s.id, format!("EIA:{}", s.series_id));
            assert!(s.licence.contains("U.S. Energy Information Administration"));
            assert!(matches!(s.frequency, "daily" | "weekly"), "{}", s.id);
            assert!(!s.route.is_empty() && !s.units.is_empty(), "{}", s.id);
        }
        // Spot, said as spot; inventories carry their release.
        assert!(series("EIA:RWTC").unwrap().note.contains("not real time"));
        assert!(series("EIA:WCESTUS1").unwrap().note.contains("10:30 ET"));
        assert!(series("EIA:GC").is_none());
        let u = url("KEY", series("EIA:RWTC").unwrap(), "2026-01-01", 5000);
        assert!(u.starts_with("https://api.eia.gov/v2/petroleum/pri/spt/data/"));
        assert!(u.contains("facets[series][]=RWTC"));
        assert!(u.contains("length=5000") && u.contains("offset=5000"));
        assert!(u.contains("&start=2026-01-01"));
        assert!(!url("KEY", series("EIA:RNGWHHD").unwrap(), "", 0).contains("&start="));
    }

    #[test]
    fn parses_spot_and_weekly_replies_skipping_nulls() {
        let s = series("EIA:RWTC").unwrap();
        let v: serde_json::Value = serde_json::from_str(
            r#"{"response":{"total":"3","data":[
                {"period":"2026-12-23","series":"RWTC","value":58.12},
                {"period":"2026-12-24","series":"RWTC","value":null},
                {"period":"2026-12-22","series":"RWTC","value":"57.90"},
                {"period":"2026-12-23","series":"RBRTE","value":61.0}
            ]}}"#,
        )
        .unwrap();
        let (obs, rows, total) = parse(&v, s);
        assert_eq!((rows, total), (4, Some(3)));
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].date, "2026-12-22");
        assert_eq!(obs[1].value, 58.12);

        let w = series("EIA:WCESTUS1").unwrap();
        let v: serde_json::Value = serde_json::from_str(
            r#"{"response":{"total":1,"data":[
                {"period":"2026-12-18","series":"WCESTUS1","value":424000}
            ]}}"#,
        )
        .unwrap();
        let (obs, _, _) = parse(&v, w);
        assert_eq!(obs.len(), 1);
        assert_eq!(obs[0].value, 424000.0);
        // An empty or malformed reply is no observations, not
        // an invented zero.
        let (obs, rows, _) = parse(&serde_json::json!({}), w);
        assert!(obs.is_empty() && rows == 0);
    }
}
