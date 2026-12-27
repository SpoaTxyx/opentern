//! US Treasury daily rates for the bonds block, direct from
//! the primary source (terms and feed checked 2026-12-27
//! against home.treasury.gov/treasury-daily-interest-rate-xml-feed):
//!
//! - Daily XML feed, no key: par yield curve (nominal, from
//!   1990), par real yield curve (TIPS, from 2003) and bill
//!   rates (from 2002), one request per dataset-year. The
//!   first sync backfills year by year, spaced out and
//!   resumable; after that only the current and previous
//!   year refresh, at most twice a day.
//! - U.S. government data: reuse and local storage with
//!   attribution to the U.S. Department of the Treasury, so
//!   the series are `open_official` and personally
//!   exportable like EIA's.
//! - Breakevens (nominal minus real) and curve spreads are
//!   derived locally from the stored legs and labelled as
//!   our own calculation, never as Treasury publications.
//!
//! FedWatch honesty: CME prohibits scraping/scripts on
//! cmegroup.com and its FedWatch API is paid (from
//! $25/month, checked 2026-12-27), and no clean free source
//! of 30-day Fed funds futures (ZQ) was found. So this cut
//! computes no rate probabilities at all — inventing them
//! without futures prices would be fiction. The catalogue
//! keeps CME FedWatch as a manual web tool (link only).
//!
//! Privacy: Treasury receives the user's IP and the years
//! asked for. Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Result, Shared};
use std::collections::BTreeMap;

/// One Treasury catalogue series and where it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`UST:10Y`).
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    pub adjusted: bool,
    pub licence: &'static str,
    pub note: &'static str,
    /// XML dataset key; empty for locally derived series.
    pub dataset: &'static str,
    /// XML field (`BC_10YEAR`); empty for derived series.
    pub field: &'static str,
    /// Legs of a derived series (difference, same day).
    pub legs: Option<(&'static str, &'static str)>,
}

const LICENCE: &str = "Source: U.S. Department of the Treasury. U.S. government data: reuse and local storage allowed with this attribution.";
const SOURCE: &str = "U.S. Department of the Treasury";
const DERIVED_NOTE: &str = "Derived locally in OpenDesk from the stored Treasury legs (same-day difference); \
     our own calculation, not a Treasury publication.";

#[allow(clippy::too_many_arguments)]
const fn make(
    id: &'static str,
    name: &'static str,
    category: &'static str,
    note: &'static str,
    dataset: &'static str,
    field: &'static str,
    legs: Option<(&'static str, &'static str)>,
) -> Series {
    Series {
        id,
        name,
        category,
        source: SOURCE,
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: LICENCE,
        note,
        dataset,
        field,
        legs,
    }
}

const NOMINAL: &str = "daily_treasury_yield_curve";
const REAL: &str = "daily_treasury_real_yield_curve";
const BILLS: &str = "daily_treasury_bill_rates";
const CAT_NOMINAL: &str = "Bonds · US Treasury par curve";
const CAT_REAL: &str = "Bonds · US Treasury real curve (TIPS)";
const CAT_BILLS: &str = "Bonds · US Treasury bills";
const CAT_DERIVED: &str = "Bonds · Derived locally (Treasury legs)";
const NOTE_NOMINAL: &str = "Daily Treasury par yield curve rate, business days, from the official Treasury XML feed (history from 1990; a tenor is blank before Treasury published it). Indicative closing quotations, not a tradable price.";
const NOTE_REAL: &str = "Daily Treasury par real yield curve rate (TIPS), business days, from the official Treasury XML feed (history from 2003). Indicative closing quotations, not a tradable price.";
const NOTE_BILL: &str = "Daily Treasury bill coupon-equivalent (investment) yield, business days, from the official Treasury XML feed (history from 2002; a term is blank before Treasury issued it). Secondary-market quotation on the most recently auctioned bill, not an auction result.";

/// The bonds cut: the full nominal par curve (1M…30Y,
/// including the 1.5-month point Treasury added in 2025),
/// the real TIPS curve, bill coupon-equivalent yields, and
/// breakevens/spreads derived locally. `FRED:DGS*` stays as
/// it was; this is the same market from the primary source.
pub const CATALOG: &[Series] = &[
    make(
        "UST:1M",
        "US Treasury par yield 1 month (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_1MONTH",
        None,
    ),
    make(
        "UST:1_5M",
        "US Treasury par yield 1.5 months (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_1_5MONTH",
        None,
    ),
    make(
        "UST:2M",
        "US Treasury par yield 2 months (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_2MONTH",
        None,
    ),
    make(
        "UST:3M",
        "US Treasury par yield 3 months (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_3MONTH",
        None,
    ),
    make(
        "UST:4M",
        "US Treasury par yield 4 months (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_4MONTH",
        None,
    ),
    make(
        "UST:6M",
        "US Treasury par yield 6 months (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_6MONTH",
        None,
    ),
    make(
        "UST:1Y",
        "US Treasury par yield 1 year (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_1YEAR",
        None,
    ),
    make(
        "UST:2Y",
        "US Treasury par yield 2 years (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_2YEAR",
        None,
    ),
    make(
        "UST:3Y",
        "US Treasury par yield 3 years (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_3YEAR",
        None,
    ),
    make(
        "UST:5Y",
        "US Treasury par yield 5 years (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_5YEAR",
        None,
    ),
    make(
        "UST:7Y",
        "US Treasury par yield 7 years (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_7YEAR",
        None,
    ),
    make(
        "UST:10Y",
        "US Treasury par yield 10 years (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_10YEAR",
        None,
    ),
    make(
        "UST:20Y",
        "US Treasury par yield 20 years (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_20YEAR",
        None,
    ),
    make(
        "UST:30Y",
        "US Treasury par yield 30 years (Treasury)",
        CAT_NOMINAL,
        NOTE_NOMINAL,
        NOMINAL,
        "BC_30YEAR",
        None,
    ),
    make(
        "UST:TIPS5Y",
        "US Treasury real par yield 5 years, TIPS (Treasury)",
        CAT_REAL,
        NOTE_REAL,
        REAL,
        "TC_5YEAR",
        None,
    ),
    make(
        "UST:TIPS7Y",
        "US Treasury real par yield 7 years, TIPS (Treasury)",
        CAT_REAL,
        NOTE_REAL,
        REAL,
        "TC_7YEAR",
        None,
    ),
    make(
        "UST:TIPS10Y",
        "US Treasury real par yield 10 years, TIPS (Treasury)",
        CAT_REAL,
        NOTE_REAL,
        REAL,
        "TC_10YEAR",
        None,
    ),
    make(
        "UST:TIPS20Y",
        "US Treasury real par yield 20 years, TIPS (Treasury)",
        CAT_REAL,
        NOTE_REAL,
        REAL,
        "TC_20YEAR",
        None,
    ),
    make(
        "UST:TIPS30Y",
        "US Treasury real par yield 30 years, TIPS (Treasury)",
        CAT_REAL,
        NOTE_REAL,
        REAL,
        "TC_30YEAR",
        None,
    ),
    make(
        "UST:BILL4W",
        "US Treasury bill 4 weeks, coupon-equivalent yield (Treasury)",
        CAT_BILLS,
        NOTE_BILL,
        BILLS,
        "ROUND_B1_YIELD_4WK",
        None,
    ),
    make(
        "UST:BILL6W",
        "US Treasury bill 6 weeks, coupon-equivalent yield (Treasury)",
        CAT_BILLS,
        NOTE_BILL,
        BILLS,
        "ROUND_B1_YIELD_6WK",
        None,
    ),
    make(
        "UST:BILL8W",
        "US Treasury bill 8 weeks, coupon-equivalent yield (Treasury)",
        CAT_BILLS,
        NOTE_BILL,
        BILLS,
        "ROUND_B1_YIELD_8WK",
        None,
    ),
    make(
        "UST:BILL13W",
        "US Treasury bill 13 weeks, coupon-equivalent yield (Treasury)",
        CAT_BILLS,
        NOTE_BILL,
        BILLS,
        "ROUND_B1_YIELD_13WK",
        None,
    ),
    make(
        "UST:BILL17W",
        "US Treasury bill 17 weeks, coupon-equivalent yield (Treasury)",
        CAT_BILLS,
        NOTE_BILL,
        BILLS,
        "ROUND_B1_YIELD_17WK",
        None,
    ),
    make(
        "UST:BILL26W",
        "US Treasury bill 26 weeks, coupon-equivalent yield (Treasury)",
        CAT_BILLS,
        NOTE_BILL,
        BILLS,
        "ROUND_B1_YIELD_26WK",
        None,
    ),
    make(
        "UST:BILL52W",
        "US Treasury bill 52 weeks, coupon-equivalent yield (Treasury)",
        CAT_BILLS,
        NOTE_BILL,
        BILLS,
        "ROUND_B1_YIELD_52WK",
        None,
    ),
    make(
        "UST:BE5Y",
        "US 5-year breakeven inflation, nominal minus real (derived locally)",
        CAT_DERIVED,
        DERIVED_NOTE,
        "",
        "",
        Some(("UST:5Y", "UST:TIPS5Y")),
    ),
    make(
        "UST:BE7Y",
        "US 7-year breakeven inflation, nominal minus real (derived locally)",
        CAT_DERIVED,
        DERIVED_NOTE,
        "",
        "",
        Some(("UST:7Y", "UST:TIPS7Y")),
    ),
    make(
        "UST:BE10Y",
        "US 10-year breakeven inflation, nominal minus real (derived locally)",
        CAT_DERIVED,
        DERIVED_NOTE,
        "",
        "",
        Some(("UST:10Y", "UST:TIPS10Y")),
    ),
    make(
        "UST:BE20Y",
        "US 20-year breakeven inflation, nominal minus real (derived locally)",
        CAT_DERIVED,
        DERIVED_NOTE,
        "",
        "",
        Some(("UST:20Y", "UST:TIPS20Y")),
    ),
    make(
        "UST:BE30Y",
        "US 30-year breakeven inflation, nominal minus real (derived locally)",
        CAT_DERIVED,
        DERIVED_NOTE,
        "",
        "",
        Some(("UST:30Y", "UST:TIPS30Y")),
    ),
    make(
        "UST:2S10S",
        "US Treasury 2s10s spread, 10Y minus 2Y (derived locally)",
        CAT_DERIVED,
        DERIVED_NOTE,
        "",
        "",
        Some(("UST:10Y", "UST:2Y")),
    ),
    make(
        "UST:3M10Y",
        "US Treasury 3m10y spread, 10Y minus 3M (derived locally)",
        CAT_DERIVED,
        DERIVED_NOTE,
        "",
        "",
        Some(("UST:10Y", "UST:3M")),
    ),
    make(
        "UST:5S30S",
        "US Treasury 5s30s spread, 30Y minus 5Y (derived locally)",
        CAT_DERIVED,
        DERIVED_NOTE,
        "",
        "",
        Some(("UST:30Y", "UST:5Y")),
    ),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// The three XML datasets and the first year Treasury
/// publishes each (official feed page, checked 2026-12-27).
pub const DATASETS: &[(&str, i64)] = &[(NOMINAL, 1990), (REAL, 2003), (BILLS, 2002)];

/// One dataset-year request. No key; the year is the whole
/// parameter set Treasury documents.
pub fn url(dataset: &str, year: i64) -> String {
    format!(
        "https://home.treasury.gov/resource-center/data-chart-center/interest-rates/pages/xml\
         ?data={dataset}&field_tdr_date_value={year}"
    )
}

/// The catalogue series a bill XML field feeds, if any. Bill
/// fields are `ROUND_B1_YIELD_<n>WK` (coupon-equivalent),
/// sometimes with a trailing `_2`; the bank-discount twins
/// (`ROUND_B1_CLOSE_<n>WK`) are deliberately not stored, so
/// a bill series is never silently the discount rate.
fn bill_series(field: &str) -> Option<&'static Series> {
    let rest = field.strip_prefix("ROUND_B1_YIELD_")?;
    let weeks = rest.strip_suffix("_2").unwrap_or(rest);
    CATALOG
        .iter()
        .find(|s| s.dataset == BILLS && s.field.strip_prefix("ROUND_B1_YIELD_") == Some(weeks))
}

/// Parses one dataset-year XML reply into observations by
/// series id. The feed is Atom/OData: each entry carries
/// `NEW_DATE` (curves) or `INDEX_DATE` (bills) and one
/// element per tenor, null (`m:null="true"`) before a tenor
/// existed. Nulls, placeholders and unparseable values are
/// skipped, never stored as zero; `BC_30YEARDISPLAY` (a
/// display copy of the 30-year) is not a series.
pub fn parse(xml: &str, dataset: &str) -> BTreeMap<&'static str, Vec<Observation>> {
    let mut out: BTreeMap<&'static str, Vec<Observation>> = BTreeMap::new();
    let mut date: Option<String> = None;
    let mut rest = xml;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('>') else { break };
        let tag = &rest[..close];
        let after = &rest[close + 1..];
        rest = after;
        if tag.starts_with('/') || tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        let name = tag
            .split([' ', '/'])
            .next()
            .unwrap_or("")
            .rsplit(':')
            .next()
            .unwrap_or("");
        let self_closing = tag.trim_end().ends_with('/');
        let text = if self_closing {
            ""
        } else {
            after.split('<').next().unwrap_or("").trim()
        };
        if name == "NEW_DATE" || name == "INDEX_DATE" {
            date = (text.len() >= 10).then(|| text[..10].to_string());
            continue;
        }
        let Some(day) = &date else { continue };
        let found = if dataset == BILLS {
            bill_series(name)
        } else {
            CATALOG.iter().find(|s| s.dataset == dataset && s.field == name)
        };
        let Some(s) = found else { continue };
        if let Ok(value) = text.parse::<f64>()
            && value.is_finite()
        {
            out.entry(s.id).or_default().push(Observation {
                date: day.clone(),
                value,
                published: None,
            });
        }
    }
    for obs in out.values_mut() {
        obs.sort_by(|a, b| a.date.cmp(&b.date));
        obs.dedup_by(|a, b| a.date == b.date);
    }
    out
}

/// Fetches one dataset-year. The caller spaces requests and
/// stores what comes back; an empty reply (a year Treasury
/// has not published yet) is no observations, not an error.
pub fn fetch_year(dataset: &str, year: i64) -> Result<BTreeMap<&'static str, Vec<Observation>>> {
    let text = provider::get_text(&Shared, &url(dataset, year))?;
    Ok(parse(&text, dataset))
}

/// A derived series from its stored legs: same-day
/// difference, days missing on either leg left blank, never
/// interpolated or carried forward.
pub fn difference(a: &[Observation], b: &[Observation]) -> Vec<Observation> {
    let legs: std::collections::HashMap<&str, f64> = b.iter().map(|o| (o.date.as_str(), o.value)).collect();
    a.iter()
        .filter_map(|o| {
            Some(Observation {
                date: o.date.clone(),
                value: o.value - legs.get(o.date.as_str())?,
                published: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_complete_and_honest() {
        assert_eq!(CATALOG.len(), 34);
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 34);
        for s in CATALOG {
            assert!(s.id.starts_with("UST:"), "{}", s.id);
            assert!(s.licence.contains("U.S. Department of the Treasury"), "{}", s.id);
            assert_eq!(s.units, "percent");
            if let Some((a, b)) = s.legs {
                assert!(s.dataset.is_empty() && s.field.is_empty(), "{}", s.id);
                assert!(s.note.contains("Derived locally"), "{}", s.id);
                assert!(series(a).is_some() && series(b).is_some(), "{}", s.id);
            } else {
                assert!(!s.dataset.is_empty() && !s.field.is_empty(), "{}", s.id);
            }
        }
        assert_eq!(CATALOG.iter().filter(|s| s.dataset == NOMINAL).count(), 14);
        assert_eq!(CATALOG.iter().filter(|s| s.dataset == REAL).count(), 5);
        assert_eq!(CATALOG.iter().filter(|s| s.dataset == BILLS).count(), 7);
        assert_eq!(CATALOG.iter().filter(|s| s.legs.is_some()).count(), 8);
        assert!(series("UST:10Y").is_some() && series("UST:BE10Y").is_some());
        assert!(series("UST:FEDWATCH").is_none());
        assert_eq!(
            url(NOMINAL, 2026),
            "https://home.treasury.gov/resource-center/data-chart-center/interest-rates/pages/xml?data=daily_treasury_yield_curve&field_tdr_date_value=2026"
        );
    }

    #[test]
    fn parses_nominal_curve_skipping_nulls_and_display_copy() {
        // Shape of the official feed (Atom/OData, d:/m:
        // namespaces), two business days, one tenor not yet
        // published on the first.
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<feed><entry><content><m:properties>
<d:Id m:type="Edm.Int32">368</d:Id>
<d:NEW_DATE m:type="Edm.DateTime">2026-12-01T00:00:00</d:NEW_DATE>
<d:BC_1MONTH m:type="Edm.Double">4.30</d:BC_1MONTH>
<d:BC_1_5MONTH m:type="Edm.Double">4.32</d:BC_1_5MONTH>
<d:BC_3MONTH m:null="true" />
<d:BC_2YEAR m:type="Edm.Double">4.85</d:BC_2YEAR>
<d:BC_10YEAR m:type="Edm.Double">4.96</d:BC_10YEAR>
<d:BC_30YEAR m:type="Edm.Double">5.41</d:BC_30YEAR>
<d:BC_30YEARDISPLAY m:type="Edm.Double">5.41</d:BC_30YEARDISPLAY>
</m:properties></content></entry>
<entry><content><m:properties>
<d:NEW_DATE m:type="Edm.DateTime">2026-12-02T00:00:00</d:NEW_DATE>
<d:BC_3MONTH m:type="Edm.Double">4.30</d:BC_3MONTH>
<d:BC_10YEAR m:type="Edm.Double">4.98</d:BC_10YEAR>
</m:properties></content></entry></feed>"#;
        let got = parse(xml, NOMINAL);
        assert_eq!(got["UST:1M"][0].value, 4.30);
        assert_eq!(got["UST:1_5M"][0].date, "2026-12-01");
        assert_eq!(got["UST:3M"].len(), 1, "null is skipped, not zero");
        assert_eq!(got["UST:3M"][0].date, "2026-12-02");
        assert_eq!(got["UST:10Y"].len(), 2);
        assert_eq!(got["UST:30Y"].len(), 1, "display copy is not a second point");
        assert!(!got.contains_key("UST:TIPS10Y"));
        // No results is an empty map, not invented zeros.
        assert!(parse("<feed><title>No results found.</title></feed>", NOMINAL).is_empty());
    }

    #[test]
    fn parses_real_curve_and_bill_yields_only() {
        let real = r#"<feed><entry><m:properties>
<d:NEW_DATE m:type="Edm.DateTime">2026-12-24T00:00:00</d:NEW_DATE>
<d:TC_5YEAR m:type="Edm.Double">2.70</d:TC_5YEAR>
<d:TC_10YEAR m:type="Edm.Double">2.87</d:TC_10YEAR>
<d:TC_30YEAR m:type="Edm.Double">3.27</d:TC_30YEAR>
</m:properties></entry></feed>"#;
        let got = parse(real, REAL);
        assert_eq!(got["UST:TIPS10Y"][0].value, 2.87);
        assert_eq!(got.len(), 3);

        // Bills: INDEX_DATE, coupon-equivalent YIELD fields
        // (with and without the _2 suffix); the bank-discount
        // CLOSE twins and CUSIPs are never stored.
        let bills = r#"<feed><entry><m:properties>
<d:INDEX_DATE m:type="Edm.DateTime">2026-12-24T00:00:00</d:INDEX_DATE>
<d:CUSIP_4WK>912797XX1</d:CUSIP_4WK>
<d:ROUND_B1_CLOSE_4WK_2 m:type="Edm.Double">4.16</d:ROUND_B1_CLOSE_4WK_2>
<d:ROUND_B1_YIELD_4WK_2 m:type="Edm.Double">4.23</d:ROUND_B1_YIELD_4WK_2>
<d:ROUND_B1_YIELD_13WK m:type="Edm.Double">4.45</d:ROUND_B1_YIELD_13WK>
<d:ROUND_B1_YIELD_52WK_2 m:null="true" />
</m:properties></entry></feed>"#;
        let got = parse(bills, BILLS);
        assert_eq!(got.len(), 2);
        assert_eq!(got["UST:BILL4W"][0].value, 4.23, "coupon equivalent, not discount");
        assert_eq!(got["UST:BILL13W"][0].date, "2026-12-24");
    }

    #[test]
    fn derived_difference_needs_both_legs_same_day() {
        let obs = |date: &str, value: f64| Observation {
            date: date.into(),
            value,
            published: None,
        };
        let nominal = vec![obs("2026-12-23", 4.93), obs("2026-12-24", 4.93)];
        let real = vec![obs("2026-12-24", 2.87)];
        let be = difference(&nominal, &real);
        assert_eq!(be.len(), 1);
        assert_eq!(be[0].date, "2026-12-24");
        assert!((be[0].value - 2.06).abs() < 1e-9);
    }
}
