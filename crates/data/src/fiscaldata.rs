//! US federal debt, cash and budget series plus recent
//! Treasury auctions, from Fiscal Data, the Bureau of the
//! Fiscal Service's open data service (terms and endpoints
//! checked 2026-12-27 against
//! fiscaldata.treasury.gov/api-documentation/ and the dataset
//! pages for Debt to the Penny, the Daily Treasury Statement,
//! the Monthly Treasury Statement and Treasury Securities
//! Auctions Data):
//!
//! - REST, GET only, JSON, no account and no token. The API
//!   documentation states the data is "offered free, without
//!   restriction, and available to copy, adapt, redistribute,
//!   or otherwise use for non-commercial or commercial
//!   purposes", so local storage (and personal export) is
//!   allowed with attribution to the U.S. Department of the
//!   Treasury. No numeric rate limit is published; this cut
//!   asks for three datasets at most twice a day, paged and
//!   spaced out.
//! - Debt to the Penny (`v2/accounting/od/debt_to_penny`,
//!   daily from 1993-04-01, posted at the end of each
//!   business day with the previous business day's figures):
//!   total public debt outstanding, debt held by the public
//!   and intragovernmental holdings, in dollars.
//! - Daily Treasury Statement operating cash
//!   (`v1/accounting/dts/operating_cash_balance`): the
//!   Treasury General Account (TGA) closing balance. Since
//!   the April 2022 statement redesign the closing-balance
//!   line carries its amount in `open_today_bal` and
//!   `close_today_bal` is null (the dataset dictionary says
//!   so); earlier layouts are not spliced in, so this series
//!   starts with the current layout. Published rounded to
//!   the nearest million; stored in dollars.
//! - Monthly Treasury Statement summary
//!   (`v1/accounting/mts/mts_receipts_outlays_deficit_surplus`,
//!   monthly from 1980-10): receipts, outlays and the
//!   deficit/surplus of the month, published in millions of
//!   dollars and stored in dollars. The deficit is positive
//!   and a surplus negative, as published.
//! - Recent auctions (`v1/accounting/od/
//!   treasury_securities_auctions_v2`, the current table
//!   since the October 2026 update; the old `auctions_query`
//!   table stopped filling then and is kept only until
//!   spring 2027): the latest settled auctions with their
//!   high yield (notes/bonds/TIPS; bills report a discount
//!   rate instead, not shown) and bid-to-cover ratio, for
//!   the Research strip. Display only, nothing stored: an
//!   auction is an event, not a daily series, and reopenings
//!   would need original-term matching this cut does not
//!   invent.
//!
//! `FRED:` debt/deficit series and the `UST:` yield curve
//! stay as they were; this is the primary source for the
//! stock of debt, the cash balance and the monthly budget
//! result, which neither of those carries daily.
//!
//! Privacy: Fiscal Data receives the user's IP and the
//! datasets asked for. Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Result, Shared};

/// One Fiscal Data catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`FD:DEBT_TOTAL`).
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    pub adjusted: bool,
    pub licence: &'static str,
    pub note: &'static str,
}

const LICENCE: &str = "Source: U.S. Department of the Treasury, Bureau of the Fiscal Service (Fiscal Data). Offered free, without restriction: copy, adapt and redistribute allowed with this attribution.";
const SOURCE: &str = "U.S. Department of the Treasury (Fiscal Data)";

const fn make(
    id: &'static str,
    name: &'static str,
    category: &'static str,
    frequency: &'static str,
    note: &'static str,
) -> Series {
    Series {
        id,
        name,
        category,
        source: SOURCE,
        units: "dollars",
        frequency,
        adjusted: false,
        licence: LICENCE,
        note,
    }
}

const CAT_DEBT: &str = "Bonds · US federal debt (Fiscal Data)";
const CAT_CASH: &str = "Bonds · US Treasury cash (Fiscal Data)";
const CAT_BUDGET: &str = "Bonds · US federal budget (Fiscal Data)";
const NOTE_DEBT: &str = "Debt to the Penny, daily on business days from 1993-04-01, posted at the end of each business day with the previous business day's figures. Nominal dollars, not seasonally adjusted.";
const NOTE_TGA: &str = "Treasury General Account (TGA) closing balance from the Daily Treasury Statement, daily on business days. Current statement layout since April 2022 (earlier layouts not spliced in); published rounded to the nearest million dollars and stored in dollars.";
const NOTE_MTS: &str = "Monthly Treasury Statement summary, monthly from 1980-10, released about the 8th business day after the month ends. Published in millions of dollars and stored in dollars; nominal, not seasonally adjusted.";

/// The Fiscal Data cut: the stock of debt (total, held by
/// the public, intragovernmental), the TGA cash balance and
/// the monthly budget result (receipts, outlays, deficit).
pub const CATALOG: &[Series] = &[
    make(
        "FD:DEBT_TOTAL",
        "US total public debt outstanding, daily (Fiscal Data)",
        CAT_DEBT,
        "daily",
        NOTE_DEBT,
    ),
    make(
        "FD:DEBT_PUBLIC",
        "US debt held by the public, daily (Fiscal Data)",
        CAT_DEBT,
        "daily",
        NOTE_DEBT,
    ),
    make(
        "FD:DEBT_INTRAGOV",
        "US intragovernmental holdings, daily (Fiscal Data)",
        CAT_DEBT,
        "daily",
        NOTE_DEBT,
    ),
    make(
        "FD:TGA",
        "US Treasury General Account closing balance, daily (Fiscal Data)",
        CAT_CASH,
        "daily",
        NOTE_TGA,
    ),
    make(
        "FD:RECEIPTS",
        "US federal receipts, monthly (Fiscal Data)",
        CAT_BUDGET,
        "monthly",
        NOTE_MTS,
    ),
    make(
        "FD:OUTLAYS",
        "US federal outlays, monthly (Fiscal Data)",
        CAT_BUDGET,
        "monthly",
        NOTE_MTS,
    ),
    make(
        "FD:DEFICIT",
        "US federal deficit (+) / surplus (-), monthly (Fiscal Data)",
        CAT_BUDGET,
        "monthly",
        "Monthly Treasury Statement summary, monthly from 1980-10. Deficit positive and surplus negative, as published; published in millions of dollars and stored in dollars; nominal, not seasonally adjusted.",
    ),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// Rows per request. The API defaults to 100; 1,000 keeps a
/// full debt history to about nine spaced requests.
pub const PAGE: usize = 1_000;

const BASE: &str = "https://api.fiscaldata.treasury.gov/services/api/fiscal_service";

/// The three stored datasets, one request chain each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dataset {
    Debt,
    Tga,
    Mts,
}

pub const DATASETS: [Dataset; 3] = [Dataset::Debt, Dataset::Tga, Dataset::Mts];

impl Dataset {
    /// Series this dataset fills (its staleness gate).
    pub fn gate(self) -> &'static str {
        match self {
            Dataset::Debt => "FD:DEBT_TOTAL",
            Dataset::Tga => "FD:TGA",
            Dataset::Mts => "FD:DEFICIT",
        }
    }

    fn url(self, from: &str, page: usize) -> String {
        let (path, fields, filter) = match self {
            Dataset::Debt => (
                "v2/accounting/od/debt_to_penny",
                "record_date,debt_held_public_amt,intragov_hold_amt,tot_pub_debt_out_amt",
                String::new(),
            ),
            Dataset::Tga => (
                "v1/accounting/dts/operating_cash_balance",
                "record_date,account_type,open_today_bal,close_today_bal",
                "account_type:eq:Treasury%20General%20Account%20(TGA)%20Closing%20Balance".to_string(),
            ),
            Dataset::Mts => (
                "v1/accounting/mts/mts_receipts_outlays_deficit_surplus",
                "record_date,amt_category,mil_amt",
                String::new(),
            ),
        };
        let mut filter = filter;
        if !from.is_empty() {
            if !filter.is_empty() {
                filter.push(',');
            }
            filter.push_str(&format!("record_date:gte:{from}"));
        }
        let mut url = format!("{BASE}/{path}?fields={fields}&sort=record_date&page[size]={PAGE}&page[number]={page}");
        if !filter.is_empty() {
            url.push_str(&format!("&filter={filter}"));
        }
        url
    }

    fn parse(self, v: &serde_json::Value) -> Vec<(&'static str, Observation)> {
        match self {
            Dataset::Debt => parse_debt(v),
            Dataset::Tga => parse_tga(v),
            Dataset::Mts => parse_mts(v),
        }
    }
}

fn rows(v: &serde_json::Value) -> Vec<serde_json::Value> {
    v["data"].as_array().cloned().unwrap_or_default()
}

fn date(row: &serde_json::Value) -> Option<String> {
    let d = row["record_date"].as_str()?;
    (d.len() == 10).then(|| d.to_string())
}

fn obs(date: String, value: f64) -> Observation {
    Observation {
        date,
        value,
        published: None,
    }
}

/// Debt to the Penny rows: one per business day, three
/// dollar amounts as strings. A missing component (early
/// records) is skipped, never stored as zero.
pub fn parse_debt(v: &serde_json::Value) -> Vec<(&'static str, Observation)> {
    let mut out = Vec::new();
    for row in rows(v) {
        let Some(date) = date(&row) else { continue };
        for (id, field) in [
            ("FD:DEBT_TOTAL", "tot_pub_debt_out_amt"),
            ("FD:DEBT_PUBLIC", "debt_held_public_amt"),
            ("FD:DEBT_INTRAGOV", "intragov_hold_amt"),
        ] {
            if let Some(value) = provider::num(&row[field]).filter(|n| n.is_finite()) {
                out.push((id, obs(date.clone(), value)));
            }
        }
    }
    out
}

/// DTS operating-cash rows for the TGA closing-balance line.
/// Since April 2022 the amount sits in `open_today_bal` and
/// `close_today_bal` is null; prefer the closing column when
/// it carries a number, else the opening one. Millions of
/// dollars as published, stored in dollars.
pub fn parse_tga(v: &serde_json::Value) -> Vec<(&'static str, Observation)> {
    let mut out = Vec::new();
    for row in rows(v) {
        if row["account_type"].as_str() != Some("Treasury General Account (TGA) Closing Balance") {
            continue;
        }
        let Some(date) = date(&row) else { continue };
        let millions = provider::num(&row["close_today_bal"])
            .or_else(|| provider::num(&row["open_today_bal"]))
            .filter(|n| n.is_finite());
        if let Some(millions) = millions {
            out.push(("FD:TGA", obs(date, millions * 1_000_000.0)));
        }
    }
    out
}

/// MTS summary rows: one category per month. Only the three
/// budget totals are kept (borrowing/cash financing rows are
/// a different question); millions stored as dollars, the
/// deficit positive and a surplus negative as published.
pub fn parse_mts(v: &serde_json::Value) -> Vec<(&'static str, Observation)> {
    let mut out = Vec::new();
    for row in rows(v) {
        let id = match row["amt_category"].as_str() {
            Some("Receipts") => "FD:RECEIPTS",
            Some("Outlays") => "FD:OUTLAYS",
            Some("Deficit/Surplus (-)") => "FD:DEFICIT",
            _ => continue,
        };
        let Some(date) = date(&row) else { continue };
        if let Some(millions) = provider::num(&row["mil_amt"]).filter(|n| n.is_finite()) {
            out.push((id, obs(date, millions * 1_000_000.0)));
        }
    }
    out
}

/// Fetches one dataset, paging until the API's own
/// `total-pages` runs out (capped, so a surprise cannot loop
/// forever). `from` is the incremental start
/// (`YYYY-MM-DD`); empty asks the whole history. Returns
/// observations grouped by series id, sorted and deduped.
pub fn fetch(dataset: Dataset, from: &str) -> Result<Vec<(&'static str, Vec<Observation>)>> {
    let mut all: Vec<(&'static str, Observation)> = Vec::new();
    for page in 1..=50 {
        let v = provider::get_json(&Shared, &dataset.url(from, page))?;
        let total_pages = provider::num(&v["meta"]["total-pages"]).map(|n| n as usize);
        all.extend(dataset.parse(&v));
        if total_pages.is_some_and(|t| page >= t) {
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

/// One settled Treasury auction, for the Research strip.
#[derive(Clone, Debug, PartialEq)]
pub struct Auction {
    /// Competitive auction close date (`YYYY-MM-DD`).
    pub date: String,
    /// Term and type as Treasury writes it (`10-Year Note`).
    pub desc: String,
    /// High (stop-out) yield, percent. For bills, their
    /// investment rate: the same yield on a coupon basis.
    pub high_yield: Option<f64>,
    /// Dollars bid per dollar accepted.
    pub bid_to_cover: Option<f64>,
}

/// Recent-auctions request: settled auctions only (close
/// date not in the future), newest first. Announced but
/// unsettled rows carry null results and are dropped in
/// `parse_auctions`.
pub fn auctions_url(today: &str) -> String {
    format!(
        "{BASE}/v1/accounting/od/treasury_securities_auctions_v2\
         ?fields=comp_auction_close_date,security_type,security_desc,high_yield,investment_rate,bid_to_cover_ratio\
         &filter=comp_auction_close_date:lte:{today}\
         &sort=-comp_auction_close_date&page[size]=25&page[number]=1"
    )
}

pub fn parse_auctions(v: &serde_json::Value) -> Vec<Auction> {
    rows(v)
        .iter()
        .filter_map(|row| {
            let date = row["comp_auction_close_date"].as_str()?;
            if date.len() != 10 {
                return None;
            }
            let desc = row["security_desc"].as_str()?.trim().to_string();
            if desc.is_empty() {
                return None;
            }
            let high_yield = ["high_yield", "investment_rate"]
                .iter()
                .find_map(|k| provider::num(&row[*k]).filter(|n| n.is_finite()));
            let bid_to_cover = provider::num(&row["bid_to_cover_ratio"]).filter(|n| n.is_finite());
            // Announced, not yet settled: no results to show.
            if high_yield.is_none() && bid_to_cover.is_none() {
                return None;
            }
            Some(Auction {
                date: date.to_string(),
                desc,
                high_yield,
                bid_to_cover,
            })
        })
        .collect()
}

/// The latest settled auctions (one request). Display only:
/// nothing is stored, and a failure shows as no panel, never
/// as invented results.
pub fn fetch_recent_auctions(today: &str) -> Result<Vec<Auction>> {
    let v = provider::get_json(&Shared, &auctions_url(today))?;
    Ok(parse_auctions(&v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_complete_and_honest() {
        assert_eq!(CATALOG.len(), 7);
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 7);
        for s in CATALOG {
            assert!(s.id.starts_with("FD:"), "{}", s.id);
            assert!(s.licence.contains("without restriction"), "{}", s.id);
            assert!(matches!(s.frequency, "daily" | "monthly"), "{}", s.id);
            assert_eq!(s.units, "dollars", "{}", s.id);
        }
        // The TGA layout break and the deficit sign are said
        // out loud, not smoothed over.
        assert!(series("FD:TGA").unwrap().note.contains("April 2022"));
        assert!(series("FD:DEFICIT").unwrap().note.contains("positive"));
        assert!(series("FD:DEBT").is_none());
        // URLs: keyless Fiscal Data, fields named, paged.
        let u = Dataset::Debt.url("", 2);
        assert!(u.starts_with(
            "https://api.fiscaldata.treasury.gov/services/api/fiscal_service/v2/accounting/od/debt_to_penny?"
        ));
        assert!(u.contains("page[size]=1000") && u.contains("page[number]=2"));
        assert!(!u.contains("filter="));
        let u = Dataset::Tga.url("2026-01-01", 1);
        assert!(u.contains("operating_cash_balance"));
        assert!(u.contains("Closing%20Balance,record_date:gte:2026-01-01"));
        let u = auctions_url("2026-12-27");
        assert!(u.contains("treasury_securities_auctions_v2"));
        assert!(u.contains("comp_auction_close_date:lte:2026-12-27"));
    }

    #[test]
    fn parses_debt_tga_and_mts_skipping_nulls() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"data":[
                {"record_date":"2026-12-23","debt_held_public_amt":"33053726903343.55",
                 "intragov_hold_amt":"7780207632739.32","tot_pub_debt_out_amt":"40833934536082.87"},
                {"record_date":"1993-04-01","debt_held_public_amt":"null",
                 "intragov_hold_amt":null,"tot_pub_debt_out_amt":"4150000000000.00"}
            ],"meta":{"total-pages":9}}"#,
        )
        .unwrap();
        let got = parse_debt(&v);
        assert_eq!(got.len(), 4);
        assert!(got.contains(&("FD:DEBT_TOTAL", obs("2026-12-23".into(), 40833934536082.87))));

        // Post-2022 layout: closing amount in the opening
        // column, closing column null; other lines ignored.
        let v: serde_json::Value = serde_json::from_str(
            r#"{"data":[
                {"record_date":"2026-12-22","account_type":"Treasury General Account (TGA) Opening Balance",
                 "open_today_bal":"916207","close_today_bal":"null"},
                {"record_date":"2026-12-22","account_type":"Treasury General Account (TGA) Closing Balance",
                 "open_today_bal":"905768","close_today_bal":"null"}
            ]}"#,
        )
        .unwrap();
        let got = parse_tga(&v);
        assert_eq!(got, vec![("FD:TGA", obs("2026-12-22".into(), 905_768_000_000.0))]);

        // MTS: totals only, millions to dollars, surplus
        // negative as published.
        let v: serde_json::Value = serde_json::from_str(
            r#"{"data":[
                {"record_date":"2026-10-31","amt_category":"Receipts","mil_amt":"404371"},
                {"record_date":"2026-10-31","amt_category":"Outlays","mil_amt":"688721"},
                {"record_date":"2026-10-31","amt_category":"Deficit/Surplus (-)","mil_amt":"284350"},
                {"record_date":"2026-10-31","amt_category":"Borrowing from the Public","mil_amt":"300000"},
                {"record_date":"2026-04-30","amt_category":"Deficit/Surplus (-)","mil_amt":"-1200"}
            ]}"#,
        )
        .unwrap();
        let got = parse_mts(&v);
        assert_eq!(got.len(), 4);
        assert!(got.contains(&("FD:DEFICIT", obs("2026-10-31".into(), 284_350_000_000.0))));
        assert!(got.contains(&("FD:DEFICIT", obs("2026-04-30".into(), -1_200_000_000.0))));
        // Malformed replies are no observations, not zeros.
        assert!(parse_debt(&serde_json::json!({})).is_empty());
        assert!(parse_tga(&serde_json::json!({})).is_empty());
        assert!(parse_mts(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn parses_settled_auctions_only() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"data":[
                {"comp_auction_close_date":"2026-12-23","security_type":"Note",
                 "security_desc":"5-Year Note","high_yield":"4.010","bid_to_cover_ratio":"2.31"},
                {"comp_auction_close_date":"2026-12-22","security_type":"Bill",
                 "security_desc":"13-Week Bill","high_yield":"null","investment_rate":"4.313","bid_to_cover_ratio":"2.85"},
                {"comp_auction_close_date":"2026-12-29","security_type":"Note",
                 "security_desc":"10-Year Note","high_yield":"null","bid_to_cover_ratio":"null"}
            ]}"#,
        )
        .unwrap();
        let got = parse_auctions(&v);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].desc, "5-Year Note");
        assert_eq!(got[0].high_yield, Some(4.01));
        assert_eq!(got[1].high_yield, Some(4.313));
        assert_eq!(got[1].bid_to_cover, Some(2.85));
        assert!(parse_auctions(&serde_json::json!({})).is_empty());
    }
}
