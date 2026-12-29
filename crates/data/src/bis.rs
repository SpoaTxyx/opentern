//! BIS statistics (credit, debt service, house prices,
//! effective exchange rates, policy rates) from the Bank
//! for International Settlements' SDMX REST API v2
//! (terms, flows and series keys checked 2026-12-28
//! against data.bis.org and stats.bis.org/api-doc/v2;
//! the keys below were confirmed to exist that day. The
//! API itself was down (a 503 from the BIS's own router)
//! on 28 and 29 December 2026, so while it doesn't answer
//! the series come from the BIS's bulk files, checked with
//! real data on the 29th):
//!
//! - No key and no registration. One small SDMX-CSV
//!   request per series, spaced, at most once a day; no
//!   numeric quota is published and the BIS may limit
//!   an abusive IP, which this stays far inside.
//! - Dataflow versions are tried as `1.0` then `2.0`
//!   when the first answers with no observations: the
//!   BIS re-versions flows in place (WS_TC moved to
//!   2.0) and a stale version answers empty, not error.
//! - Quarterly series are dated at the quarter's first
//!   month and monthly ones at the month's first day,
//!   as the other macro catalogues date their periods;
//!   the BIS publishes them a quarter or so in arrears.
//!
//! Licence: BIS statistics may be used without
//! restriction citing the BIS as source, without
//! implying endorsement, so local storage and personal
//! export are allowed with attribution.
//!
//! Privacy: the BIS receives the user's IP and the
//! series asked for. Nothing else leaves the computer.

use std::io::Read;

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};

/// One BIS catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`BIS:TC_ES`).
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    pub adjusted: bool,
    pub licence: &'static str,
    pub note: &'static str,
    /// SDMX dataflow (`WS_TC`).
    pub flow: &'static str,
    /// SDMX series key (`Q.ES.P.A.M.770.A`).
    pub key: &'static str,
}

const LICENCE: &str = "Source: Bank for International Settlements (BIS) statistics. Use without restriction citing the BIS; no endorsement implied.";
const SOURCE: &str = "BIS statistics";
const CAT_CREDIT: &str = "Macro · Global credit (BIS)";
const CAT_HOUSE: &str = "Macro · House prices (BIS)";
const CAT_FX: &str = "Macro · Effective exchange rates (BIS)";
const CAT_RATES: &str = "Macro · Policy rates (BIS)";
const NOTE_TC: &str = "Credit to the private non-financial sector from all lenders, market value, % of GDP, quarterly (BIS WS_TC). Dated at the quarter's first month; published about a quarter in arrears and revised.";
const NOTE_GAP: &str = "Credit-to-GDP gap: private credit ratio minus its long-run trend (Basel III reference indicator for the countercyclical capital buffer), percentage points, quarterly (BIS WS_CREDIT_GAP). Dated at the quarter's first month.";
const NOTE_DSR: &str = "Debt service ratio of the private non-financial sector, % of income, quarterly (BIS WS_DSR). Dated at the quarter's first month.";
const NOTE_SPP: &str = "Real residential property price index, 2010 = 100, quarterly (BIS WS_SPP, selected series). Dated at the quarter's first month.";
const NOTE_EER: &str = "Real effective exchange rate, broad basket (64 economies), index 2020 = 100, monthly (BIS WS_EER). Dated at the month's first day.";
const NOTE_CBPOL: &str =
    "Central bank policy rate, % per year, monthly end of period (BIS WS_CBPOL). Dated at the month's first day.";

#[allow(clippy::too_many_arguments)]
const fn make(
    id: &'static str,
    name: &'static str,
    category: &'static str,
    units: &'static str,
    frequency: &'static str,
    note: &'static str,
    flow: &'static str,
    key: &'static str,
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
        flow,
        key,
    }
}

/// The BIS cut: private credit and its gap, debt
/// service, real house prices, real effective exchange
/// rates and the policy rates FRED/ECB do not carry.
pub const CATALOG: &[Series] = &[
    make(
        "BIS:TC_ES",
        "Spain private credit, % of GDP (BIS)",
        CAT_CREDIT,
        "percent of GDP",
        "quarterly",
        NOTE_TC,
        "WS_TC",
        "Q.ES.P.A.M.770.A",
    ),
    make(
        "BIS:TC_US",
        "United States private credit, % of GDP (BIS)",
        CAT_CREDIT,
        "percent of GDP",
        "quarterly",
        NOTE_TC,
        "WS_TC",
        "Q.US.P.A.M.770.A",
    ),
    make(
        "BIS:TC_CN",
        "China private credit, % of GDP (BIS)",
        CAT_CREDIT,
        "percent of GDP",
        "quarterly",
        NOTE_TC,
        "WS_TC",
        "Q.CN.P.A.M.770.A",
    ),
    make(
        "BIS:TC_JP",
        "Japan private credit, % of GDP (BIS)",
        CAT_CREDIT,
        "percent of GDP",
        "quarterly",
        NOTE_TC,
        "WS_TC",
        "Q.JP.P.A.M.770.A",
    ),
    make(
        "BIS:TC_DE",
        "Germany private credit, % of GDP (BIS)",
        CAT_CREDIT,
        "percent of GDP",
        "quarterly",
        NOTE_TC,
        "WS_TC",
        "Q.DE.P.A.M.770.A",
    ),
    make(
        "BIS:GAP_ES",
        "Spain credit-to-GDP gap, pp (BIS)",
        CAT_CREDIT,
        "percentage points",
        "quarterly",
        NOTE_GAP,
        "WS_CREDIT_GAP",
        "Q.ES.P.A.C",
    ),
    make(
        "BIS:GAP_US",
        "United States credit-to-GDP gap, pp (BIS)",
        CAT_CREDIT,
        "percentage points",
        "quarterly",
        NOTE_GAP,
        "WS_CREDIT_GAP",
        "Q.US.P.A.C",
    ),
    make(
        "BIS:GAP_CN",
        "China credit-to-GDP gap, pp (BIS)",
        CAT_CREDIT,
        "percentage points",
        "quarterly",
        NOTE_GAP,
        "WS_CREDIT_GAP",
        "Q.CN.P.A.C",
    ),
    make(
        "BIS:DSR_ES",
        "Spain private debt service ratio, % of income (BIS)",
        CAT_CREDIT,
        "percent of income",
        "quarterly",
        NOTE_DSR,
        "WS_DSR",
        "Q.ES.P",
    ),
    make(
        "BIS:DSR_US",
        "United States private debt service ratio, % of income (BIS)",
        CAT_CREDIT,
        "percent of income",
        "quarterly",
        NOTE_DSR,
        "WS_DSR",
        "Q.US.P",
    ),
    make(
        "BIS:DSR_CN",
        "China private debt service ratio, % of income (BIS)",
        CAT_CREDIT,
        "percent of income",
        "quarterly",
        NOTE_DSR,
        "WS_DSR",
        "Q.CN.P",
    ),
    make(
        "BIS:HOUSE_ES",
        "Spain real house price index, 2010 = 100 (BIS)",
        CAT_HOUSE,
        "index, 2010 = 100",
        "quarterly",
        NOTE_SPP,
        "WS_SPP",
        "Q.ES.R.628",
    ),
    make(
        "BIS:HOUSE_US",
        "United States real house price index, 2010 = 100 (BIS)",
        CAT_HOUSE,
        "index, 2010 = 100",
        "quarterly",
        NOTE_SPP,
        "WS_SPP",
        "Q.US.R.628",
    ),
    make(
        "BIS:REER_USD",
        "US dollar real effective exchange rate, broad (BIS)",
        CAT_FX,
        "index, 2020 = 100",
        "monthly",
        NOTE_EER,
        "WS_EER",
        "M.R.B.US",
    ),
    make(
        "BIS:REER_EUR",
        "Euro real effective exchange rate, broad (BIS)",
        CAT_FX,
        "index, 2020 = 100",
        "monthly",
        NOTE_EER,
        "WS_EER",
        "M.R.B.XM",
    ),
    make(
        "BIS:REER_CNY",
        "Chinese yuan real effective exchange rate, broad (BIS)",
        CAT_FX,
        "index, 2020 = 100",
        "monthly",
        NOTE_EER,
        "WS_EER",
        "M.R.B.CN",
    ),
    make(
        "BIS:POLICY_JP",
        "Japan policy rate, % (BIS)",
        CAT_RATES,
        "percent per year",
        "monthly",
        NOTE_CBPOL,
        "WS_CBPOL",
        "M.JP",
    ),
    make(
        "BIS:POLICY_GB",
        "United Kingdom policy rate, % (BIS)",
        CAT_RATES,
        "percent per year",
        "monthly",
        NOTE_CBPOL,
        "WS_CBPOL",
        "M.GB",
    ),
    make(
        "BIS:POLICY_CN",
        "China policy rate, % (BIS)",
        CAT_RATES,
        "percent per year",
        "monthly",
        NOTE_CBPOL,
        "WS_CBPOL",
        "M.CN",
    ),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

const BASE: &str = "https://stats.bis.org/api/v2/data/dataflow/BIS";

/// Dataflow versions tried, in order, when the first
/// answers with no observations.
pub const VERSIONS: [&str; 2] = ["1.0", "2.0"];

pub fn url(s: &Series, version: &str) -> String {
    format!("{BASE}/{}/{version}/{}?format=csv", s.flow, s.key)
}

/// Splits one CSV line, honouring quoted fields.
fn csv_fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    out.push(field);
    out
}

/// SDMX period to a stored date: `2024-Q4` → `2024-10-01`
/// (the quarter's first month), `2024-06` → `2024-06-01`,
/// a full date stays, a bare year starts in January.
pub fn period_date(period: &str) -> Option<String> {
    let p = period.trim();
    if let Some((y, q)) = p.split_once("-Q") {
        let y: i64 = y.parse().ok()?;
        let q: i64 = q.parse().ok()?;
        if !(1..=4).contains(&q) {
            return None;
        }
        return Some(format!("{y:04}-{:02}-01", (q - 1) * 3 + 1));
    }
    let parts: Vec<&str> = p.split('-').collect();
    match parts.len() {
        1 if p.len() == 4 && p.chars().all(|c| c.is_ascii_digit()) => Some(format!("{p}-01-01")),
        2 if parts[0].len() == 4 && parts[1].len() == 2 => Some(format!("{p}-01")),
        3 if p.len() == 10 => Some(p.to_string()),
        _ => None,
    }
}

/// SDMX-CSV reply as observations: the `TIME_PERIOD` and
/// `OBS_VALUE` columns wherever they sit; rows without a
/// numeric value are skipped, never stored as zero.
pub fn parse_csv(text: &str) -> Vec<Observation> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(header) = lines.next() else { return Vec::new() };
    let cols = csv_fields(header);
    let (Some(ti), Some(vi)) = (
        cols.iter().position(|c| c.trim() == "TIME_PERIOD"),
        cols.iter().position(|c| c.trim() == "OBS_VALUE"),
    ) else {
        return Vec::new();
    };
    let mut out: Vec<Observation> = lines
        .filter_map(|line| {
            let f = csv_fields(line);
            let date = period_date(f.get(ti)?)?;
            let value: f64 = f.get(vi)?.trim().parse().ok()?;
            value.is_finite().then_some(Observation {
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

/// One series' whole history from the API (a few hundred
/// quarterly/monthly rows at most), trying the next
/// dataflow version only when the first answers empty.
/// An HTTP error is returned as it is: retrying another
/// version against a refusing host helps nobody.
pub fn fetch_api(s: &Series) -> Result<Vec<Observation>> {
    for version in VERSIONS {
        let text = provider::get_text(&Shared, &url(s, version))?;
        let obs = parse_csv(&text);
        if !obs.is_empty() {
            return Ok(obs);
        }
    }
    Ok(Vec::new())
}

/// One series from the API, or from its dataflow's bulk
/// file while the API is down.
pub fn fetch(s: &'static Series) -> Result<Vec<Observation>> {
    fetch_api(s).or_else(|e| match fetch_bulk(s.flow, &[s]) {
        Ok(mut got) if !got.is_empty() => Ok(got.remove(0).1),
        _ => Err(e),
    })
}

/// The BIS's own file with a whole dataflow, one line per
/// series (data.bis.org/bulkdownload): 10 KB to 2 MB each.
/// It comes from another server than the API, which was
/// down for days in December 2026.
pub fn bulk_url(flow: &str) -> String {
    format!("https://data.bis.org/static/bulk/{flow}_csv_col.zip")
}

/// The `wanted` series of a dataflow, from its bulk file.
/// One that isn't in it is left out.
pub fn fetch_bulk(flow: &str, wanted: &[&'static Series]) -> Result<Vec<(&'static str, Vec<Observation>)>> {
    let bad = |e: String| Error::Bad(format!("BIS bulk file {flow}: {e}"));
    let bytes = provider::get_bytes(&Shared, &bulk_url(flow))?.ok_or_else(|| bad("not found".into()))?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| bad(e.to_string()))?;
    let file = zip.by_index(0).map_err(|e| bad(e.to_string()))?;
    let mut text = String::new();
    // The largest is 11 MB unpacked.
    file.take(256 * 1024 * 1024)
        .read_to_string(&mut text)
        .map_err(|e| bad(e.to_string()))?;
    Ok(parse_bulk(&text, wanted))
}

/// A bulk file's columns: descriptions, the key under
/// `Series` (`Q:ES:P:A:M:770:A`), then one per period, of
/// every frequency in the file.
pub fn parse_bulk(text: &str, wanted: &[&'static Series]) -> Vec<(&'static str, Vec<Observation>)> {
    let mut rows = records(text);
    let Some(header) = rows.next() else { return Vec::new() };
    let cols = csv_fields(header);
    let Some(key_at) = cols.iter().position(|c| c.trim() == "Series") else {
        return Vec::new();
    };
    let dates: Vec<Option<String>> = cols[key_at + 1..].iter().map(|c| period_date(c)).collect();
    let mut out = Vec::new();
    for row in rows {
        let f = csv_fields(row);
        let Some(key) = f.get(key_at).map(|k| k.trim().replace(':', ".")) else {
            continue;
        };
        for s in wanted.iter().filter(|s| s.key == key) {
            let mut obs: Vec<Observation> = f[key_at + 1..]
                .iter()
                .zip(&dates)
                .filter_map(|(v, date)| {
                    let value: f64 = v.trim().parse().ok()?;
                    value.is_finite().then_some(Observation {
                        date: date.clone()?,
                        value,
                        published: None,
                    })
                })
                .collect();
            obs.sort_by(|a, b| a.date.cmp(&b.date));
            obs.dedup_by(|a, b| a.date == b.date);
            if !obs.is_empty() {
                out.push((s.id, obs));
            }
        }
    }
    out
}

/// A CSV's records: lines, except that a quoted field can
/// hold line breaks (the BIS's notes do).
fn records(text: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    text.split(move |c| {
        if c == '"' {
            quoted = !quoted;
        }
        c == '\n' && !quoted
    })
    .map(|l| l.trim_end_matches('\r'))
    .filter(|l| !l.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_bulk_files_layout() {
        let tc = series("BIS:TC_ES").unwrap();
        let text = "FREQ,Frequency,Notes,Series,2025-Q4,2026,2026-Q1,2026-Q2\r\n\
                    Q,Quarterly,\"a \"\"note\"\",\nin two lines\",Q:FR:P:A:M:770:A,1,,2,3\r\n\
                    Q,Quarterly,,Q:ES:P:A:M:770:A,120.5,,,119.8\r\n";
        let got = parse_bulk(text, &[tc]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "BIS:TC_ES");
        let rows: Vec<_> = got[0].1.iter().map(|o| (o.date.as_str(), o.value)).collect();
        assert_eq!(
            rows,
            [("2025-10-01", 120.5), ("2026-04-01", 119.8)],
            "empty cells are gaps"
        );
        assert!(parse_bulk("nothing here", &[tc]).is_empty());
    }

    #[test]
    fn catalogue_is_complete_and_honest() {
        assert_eq!(CATALOG.len(), 19);
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 19);
        for s in CATALOG {
            assert!(s.id.starts_with("BIS:"), "{}", s.id);
            assert!(matches!(s.frequency, "quarterly" | "monthly"), "{}", s.id);
            assert!(s.licence.contains("citing the BIS"), "{}", s.id);
            assert!(s.note.contains(s.flow), "{}", s.id);
        }
        let u = url(series("BIS:TC_ES").unwrap(), "1.0");
        assert_eq!(
            u,
            "https://stats.bis.org/api/v2/data/dataflow/BIS/WS_TC/1.0/Q.ES.P.A.M.770.A?format=csv"
        );
    }

    #[test]
    fn parses_sdmx_csv_periods_and_skips_gaps() {
        assert_eq!(period_date("2024-Q4").as_deref(), Some("2024-10-01"));
        assert_eq!(period_date("2024-Q1").as_deref(), Some("2024-01-01"));
        assert_eq!(period_date("2024-06").as_deref(), Some("2024-06-01"));
        assert_eq!(period_date("2024-06-15").as_deref(), Some("2024-06-15"));
        assert_eq!(period_date("2024").as_deref(), Some("2024-01-01"));
        assert_eq!(period_date("2024-Q5"), None);
        assert_eq!(period_date(""), None);
        let text = "DATAFLOW,FREQ,BORROWERS_CTY,TIME_PERIOD,OBS_VALUE,OBS_STATUS\n\
                    BIS:WS_TC(1.0),Q,ES,2024-Q3,125.4,A\n\
                    BIS:WS_TC(1.0),Q,ES,2024-Q4,124.0,A\n\
                    BIS:WS_TC(1.0),Q,ES,2025-Q1,,A\n";
        let got = parse_csv(text);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].date, "2024-07-01");
        assert_eq!(got[1].value, 124.0);
        // An HTML refusal page is no observations, not zeros.
        assert!(parse_csv("<html><head><title>503</title>").is_empty());
        assert!(parse_csv("").is_empty());
    }
}
