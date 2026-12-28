//! CFTC Commitments of Traders positioning, from the
//! Commission's Public Reporting Environment (Socrata;
//! terms and datasets checked 2026-12-28 against
//! cftc.gov/MarketReports/CommitmentsofTraders and
//! publicreporting.cftc.gov, dataset ids and contract
//! codes confirmed live that day):
//!
//! - No key and no token: the CFTC issues none and asks
//!   only that the API not be abused. This cut asks two
//!   datasets, paged and spaced, at most once a day.
//! - Traders in Financial Futures (`gpe5-46if`, weekly
//!   from 2006-06-13) for equity indices, the 10-year
//!   note, FX, bitcoin and VIX futures; Disaggregated
//!   (`72hh-3qpy`, same start) for gold, silver, WTI and
//!   natural gas. Index codes are the consolidated
//!   mini+micro contracts (`13874+`, `20974+`), whose
//!   history the CFTC backfilled to 2010-06-15.
//! - One series per market: the speculative class's net
//!   position (long minus short) as a percentage of open
//!   interest, derived here from the published counts —
//!   leveraged funds in TFF, managed money in
//!   Disaggregated. Futures only (`FutOnly`), never the
//!   combined futures-and-options rows.
//! - Positions are Tuesday's, published Friday 15:30 ET
//!   (holidays shift it); the stored date is the Tuesday
//!   of the positions, and the note says so.
//!
//! Licence: U.S. government information in the public
//! domain; it may be copied and distributed freely with
//! recognition of the CFTC, so local storage and personal
//! export are allowed with attribution.
//!
//! Privacy: the CFTC receives the user's IP and the
//! contract codes asked for. Nothing else leaves the
//! computer.

use crate::fred::Observation;
use crate::provider::{self, Result, Shared};

/// One COT catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`COT:ES_NETPCT`).
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    pub adjusted: bool,
    pub licence: &'static str,
    pub note: &'static str,
    /// CFTC contract market code (`13874+`).
    pub code: &'static str,
    /// Socrata dataset id.
    pub dataset: &'static str,
}

const LICENCE: &str = "Source: U.S. Commodity Futures Trading Commission (CFTC), Commitments of Traders. Public domain: copy and distribute freely with this attribution.";
const SOURCE: &str = "CFTC Commitments of Traders";
const TFF: &str = "gpe5-46if";
const DISAGG: &str = "72hh-3qpy";
const CAT_FIN: &str = "Positioning · COT financial futures (CFTC)";
const CAT_COM: &str = "Positioning · COT commodities (CFTC)";
const NOTE_TFF: &str = "Leveraged funds net position (long minus short) as % of open interest, derived on this computer from the CFTC Traders in Financial Futures report. Weekly: Tuesday positions, published Friday 15:30 ET (holidays shift it); the date shown is the Tuesday. Futures only.";
const NOTE_DISAGG: &str = "Managed money net position (long minus short) as % of open interest, derived on this computer from the CFTC Disaggregated report. Weekly: Tuesday positions, published Friday 15:30 ET (holidays shift it); the date shown is the Tuesday. Futures only.";

const fn make(
    id: &'static str,
    name: &'static str,
    category: &'static str,
    note: &'static str,
    code: &'static str,
    dataset: &'static str,
) -> Series {
    Series {
        id,
        name,
        category,
        source: SOURCE,
        units: "percent of open interest",
        frequency: "weekly",
        adjusted: false,
        licence: LICENCE,
        note,
        code,
        dataset,
    }
}

/// The COT cut: twelve markets' speculative net position
/// as a percentage of open interest.
pub const CATALOG: &[Series] = &[
    make(
        "COT:ES_NETPCT",
        "S&P 500 futures, leveraged funds net % of open interest (CFTC COT)",
        CAT_FIN,
        NOTE_TFF,
        "13874+",
        TFF,
    ),
    make(
        "COT:NQ_NETPCT",
        "Nasdaq-100 futures, leveraged funds net % of open interest (CFTC COT)",
        CAT_FIN,
        NOTE_TFF,
        "20974+",
        TFF,
    ),
    make(
        "COT:UST10_NETPCT",
        "US 10Y note futures, leveraged funds net % of open interest (CFTC COT)",
        CAT_FIN,
        NOTE_TFF,
        "043602",
        TFF,
    ),
    make(
        "COT:EUR_NETPCT",
        "Euro FX futures, leveraged funds net % of open interest (CFTC COT)",
        CAT_FIN,
        NOTE_TFF,
        "099741",
        TFF,
    ),
    make(
        "COT:JPY_NETPCT",
        "Japanese yen futures, leveraged funds net % of open interest (CFTC COT)",
        CAT_FIN,
        NOTE_TFF,
        "097741",
        TFF,
    ),
    make(
        "COT:DXY_NETPCT",
        "US dollar index futures, leveraged funds net % of open interest (CFTC COT)",
        CAT_FIN,
        NOTE_TFF,
        "098662",
        TFF,
    ),
    make(
        "COT:BTC_NETPCT",
        "Bitcoin futures, leveraged funds net % of open interest (CFTC COT)",
        CAT_FIN,
        NOTE_TFF,
        "133741",
        TFF,
    ),
    make(
        "COT:VIX_NETPCT",
        "VIX futures, leveraged funds net % of open interest (CFTC COT)",
        CAT_FIN,
        NOTE_TFF,
        "1170E1",
        TFF,
    ),
    make(
        "COT:GOLD_NETPCT",
        "Gold futures, managed money net % of open interest (CFTC COT)",
        CAT_COM,
        NOTE_DISAGG,
        "088691",
        DISAGG,
    ),
    make(
        "COT:SILVER_NETPCT",
        "Silver futures, managed money net % of open interest (CFTC COT)",
        CAT_COM,
        NOTE_DISAGG,
        "084691",
        DISAGG,
    ),
    make(
        "COT:WTI_NETPCT",
        "WTI crude futures, managed money net % of open interest (CFTC COT)",
        CAT_COM,
        NOTE_DISAGG,
        "067651",
        DISAGG,
    ),
    make(
        "COT:NATGAS_NETPCT",
        "Natural gas futures, managed money net % of open interest (CFTC COT)",
        CAT_COM,
        NOTE_DISAGG,
        "023651",
        DISAGG,
    ),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// Rows per request; the whole history of one dataset's
/// markets is a few thousand rows, so two spaced pages.
pub const PAGE: usize = 5_000;

const BASE: &str = "https://publicreporting.cftc.gov/resource";

/// Percent-encodes a SoQL fragment for the query string
/// (contract codes carry a literal `+` that must not read
/// as a space).
fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b',' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// One dataset's request: only the fields the net
/// percentage needs, the catalogue's contract codes,
/// futures only, from `from` (`YYYY-MM-DD`; empty asks
/// the whole history), oldest first, paged.
pub fn url(dataset: &str, from: &str, offset: usize) -> String {
    let (codes, fields) = if dataset == TFF {
        (
            CATALOG
                .iter()
                .filter(|s| s.dataset == TFF)
                .map(|s| s.code)
                .collect::<Vec<_>>(),
            "report_date_as_yyyy_mm_dd,cftc_contract_market_code,open_interest_all,lev_money_positions_long,lev_money_positions_short",
        )
    } else {
        (
            CATALOG
                .iter()
                .filter(|s| s.dataset == DISAGG)
                .map(|s| s.code)
                .collect::<Vec<_>>(),
            "report_date_as_yyyy_mm_dd,cftc_contract_market_code,open_interest_all,m_money_positions_long_all,m_money_positions_short_all",
        )
    };
    let in_list = codes.iter().map(|c| format!("'{c}'")).collect::<Vec<_>>().join(",");
    let mut where_ = format!("cftc_contract_market_code in({in_list}) AND futonly_or_combined='FutOnly'");
    if !from.is_empty() {
        where_.push_str(&format!(" AND report_date_as_yyyy_mm_dd>='{from}T00:00:00'"));
    }
    format!(
        "{BASE}/{dataset}.json?$select={}&$where={}&$order={}&$limit={PAGE}&$offset={offset}",
        enc(fields),
        enc(&where_),
        enc("report_date_as_yyyy_mm_dd"),
    )
}

/// Rows of one dataset reply as net-% observations. A row
/// with no open interest or missing counts is skipped,
/// never stored as zero.
pub fn parse(dataset: &str, v: &serde_json::Value) -> Vec<(&'static str, Observation)> {
    let (long_f, short_f) = if dataset == TFF {
        ("lev_money_positions_long", "lev_money_positions_short")
    } else {
        ("m_money_positions_long_all", "m_money_positions_short_all")
    };
    let mut out = Vec::new();
    let Some(rows) = v.as_array() else { return out };
    for row in rows {
        let Some(code) = row["cftc_contract_market_code"].as_str() else {
            continue;
        };
        let Some(s) = CATALOG.iter().find(|s| s.dataset == dataset && s.code == code) else {
            continue;
        };
        let Some(date) = row["report_date_as_yyyy_mm_dd"].as_str().filter(|d| d.len() >= 10) else {
            continue;
        };
        let (Some(oi), Some(long), Some(short)) = (
            provider::num(&row["open_interest_all"]),
            provider::num(&row[long_f]),
            provider::num(&row[short_f]),
        ) else {
            continue;
        };
        if oi <= 0.0 || !oi.is_finite() || !long.is_finite() || !short.is_finite() {
            continue;
        }
        out.push((
            s.id,
            Observation {
                date: date[..10].to_string(),
                value: 100.0 * (long - short) / oi,
                published: None,
            },
        ));
    }
    out
}

/// Fetches one dataset, paging until a short page ends it
/// (capped, so a surprise cannot loop forever). Returns
/// observations grouped by series id, sorted and deduped.
pub fn fetch(dataset: &str, from: &str) -> Result<Vec<(&'static str, Vec<Observation>)>> {
    let mut all: Vec<(&'static str, Observation)> = Vec::new();
    for page in 0..10 {
        let v = provider::get_json(&Shared, &url(dataset, from, page * PAGE))?;
        let rows = v.as_array().map(|a| a.len()).unwrap_or(0);
        all.extend(parse(dataset, &v));
        if rows < PAGE {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1_000));
    }
    let mut grouped: Vec<(&'static str, Vec<Observation>)> = Vec::new();
    for (id, o) in all {
        match grouped.iter_mut().find(|(g, _)| *g == id) {
            Some((_, list)) => list.push(o),
            None => grouped.push((id, vec![o])),
        }
    }
    for (_, list) in &mut grouped {
        list.sort_by(|a, b| a.date.cmp(&b.date));
        list.dedup_by(|a, b| a.date == b.date);
    }
    Ok(grouped)
}

/// The two datasets, in sync order.
pub const DATASETS: [&str; 2] = [TFF, DISAGG];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_complete_and_honest() {
        assert_eq!(CATALOG.len(), 12);
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 12);
        for s in CATALOG {
            assert!(s.id.starts_with("COT:") && s.id.ends_with("_NETPCT"), "{}", s.id);
            assert_eq!(s.frequency, "weekly");
            assert!(s.licence.contains("Public domain"), "{}", s.id);
            assert!(s.note.contains("Tuesday"), "{}", s.id);
        }
        assert_eq!(CATALOG.iter().filter(|s| s.dataset == TFF).count(), 8);
        assert_eq!(CATALOG.iter().filter(|s| s.dataset == DISAGG).count(), 4);
        // URLs: keyless Socrata, codes quoted with the literal
        // plus encoded, futures only, paged.
        let u = url(TFF, "", 0);
        assert!(u.starts_with("https://publicreporting.cftc.gov/resource/gpe5-46if.json?"));
        assert!(u.contains("%2713874%2B%27"), "{u}");
        assert!(u.contains("FutOnly"));
        assert!(u.contains("$limit=5000") && u.contains("$offset=0"));
        assert!(!u.contains("report_date_as_yyyy_mm_dd%3E%3D"), "{u}");
        let u = url(DISAGG, "2026-01-01", PAGE);
        assert!(u.contains("72hh-3qpy.json"));
        assert!(u.contains("2026-01-01T00%3A00%3A00"), "{u}");
        assert!(u.contains("$offset=5000"));
    }

    #[test]
    fn parses_net_percent_skipping_bad_rows() {
        let v: serde_json::Value = serde_json::from_str(
            r#"[
                {"report_date_as_yyyy_mm_dd":"2026-12-15T00:00:00.000",
                 "cftc_contract_market_code":"13874+","open_interest_all":"2000000",
                 "lev_money_positions_long":"300000","lev_money_positions_short":"500000"},
                {"report_date_as_yyyy_mm_dd":"2026-12-15T00:00:00.000",
                 "cftc_contract_market_code":"999999","open_interest_all":"10",
                 "lev_money_positions_long":"1","lev_money_positions_short":"2"},
                {"report_date_as_yyyy_mm_dd":"2026-12-08T00:00:00.000",
                 "cftc_contract_market_code":"13874+","open_interest_all":"0",
                 "lev_money_positions_long":"1","lev_money_positions_short":"2"}
            ]"#,
        )
        .unwrap();
        let got = parse(TFF, &v);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "COT:ES_NETPCT");
        assert_eq!(got[0].1.date, "2026-12-15");
        assert_eq!(got[0].1.value, -10.0);
        let v: serde_json::Value = serde_json::from_str(
            r#"[{"report_date_as_yyyy_mm_dd":"2026-12-15T00:00:00.000",
                 "cftc_contract_market_code":"088691","open_interest_all":"400000",
                 "m_money_positions_long_all":"150000","m_money_positions_short_all":"50000"}]"#,
        )
        .unwrap();
        let got = parse(DISAGG, &v);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "COT:GOLD_NETPCT");
        assert_eq!(got[0].1.value, 25.0);
        assert!(parse(TFF, &serde_json::json!({})).is_empty());
    }
}
