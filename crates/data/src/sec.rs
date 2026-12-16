//! US company fundamentals from SEC EDGAR: the official filings, no
//! key and no aggregator. EDGAR asks for an identifying User-Agent and
//! at most 10 requests/second; this module makes at most two requests
//! per lookup (ticker → CIK, then the company's facts) and the caller
//! caches the result, so it stays far under the limit.
//!
//! Privacy: the SEC receives the user's IP and the ticker/CIK asked
//! for. Nothing else leaves the computer.

use crate::provider::{self, Error, Result, Shared};

/// EDGAR's fair-access rule: identify the app and a contact. No personal
/// data: the project's public repository is the contact.
const UA: &str = concat!(
    "OpenDesk Terminal/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/SpoaTxyx/opentern)"
);

/// A company's headline annual figures, as filed (USD).
#[derive(Clone, Debug, PartialEq)]
pub struct CompanyFacts {
    pub name: String,
    pub cik: u64,
    /// Latest annual revenue and the fiscal year it belongs to.
    pub revenue: Option<(f64, i64)>,
    pub net_income: Option<(f64, i64)>,
    pub assets: Option<(f64, i64)>,
    pub equity: Option<(f64, i64)>,
}

/// Finds a ticker in EDGAR's `company_tickers.json` reply.
pub fn parse_cik(v: &serde_json::Value, ticker: &str) -> Option<(u64, String)> {
    let rows = v.as_object()?;
    rows.values().find_map(|r| {
        (r["ticker"].as_str()? == ticker).then(|| {
            (
                r["cik_str"].as_u64().unwrap_or(0),
                r["title"].as_str().unwrap_or_default().to_string(),
            )
        })
    })
}

/// The latest annual (10-K, full-year) value of one XBRL concept.
fn annual(facts: &serde_json::Value, concept: &str) -> Option<(f64, i64)> {
    let units = facts["facts"]["us-gaap"][concept]["units"].as_object()?;
    let rows = units.values().next()?.as_array()?;
    rows.iter()
        .filter(|r| r["form"].as_str() == Some("10-K") && r["fp"].as_str() == Some("FY"))
        .filter_map(|r| Some((r["val"].as_f64()?, r["fy"].as_i64()?)))
        .max_by_key(|(_, fy)| *fy)
}

/// Parses a `companyfacts` reply into the headline figures. Revenue
/// goes by several concept names over the years; try the current ones.
pub fn parse_facts(v: &serde_json::Value, cik: u64) -> CompanyFacts {
    let revenue = [
        "RevenueFromContractWithCustomerExcludingAssessedTax",
        "Revenues",
        "SalesRevenueNet",
    ]
    .iter()
    .find_map(|c| annual(v, c));
    CompanyFacts {
        name: v["entityName"].as_str().unwrap_or_default().to_string(),
        cik,
        revenue,
        net_income: annual(v, "NetIncomeLoss"),
        assets: annual(v, "Assets"),
        equity: annual(v, "StockholdersEquity"),
    }
}

fn get(url: &str) -> Result<serde_json::Value> {
    provider::get_json_with(
        &Shared,
        url,
        &[("User-Agent", UA), ("Accept-Encoding", "gzip, deflate")],
    )
}

/// Looks a US ticker up on EDGAR and reads its headline annual figures.
pub fn lookup(ticker: &str) -> Result<CompanyFacts> {
    let ticker = ticker.trim().to_uppercase();
    let list = get("https://www.sec.gov/files/company_tickers.json")?;
    let (cik, _) =
        parse_cik(&list, &ticker).ok_or_else(|| Error::Bad(format!("SEC EDGAR has no company for {ticker}.")))?;
    let facts = get(&format!("https://data.sec.gov/api/xbrl/companyfacts/CIK{cik:010}.json"))?;
    Ok(parse_facts(&facts, cik))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_cik_by_ticker() {
        let v: serde_json::Value = serde_json::json!({
            "0": {"cik_str": 320193, "ticker": "AAPL", "title": "Apple Inc."},
            "1": {"cik_str": 789019, "ticker": "MSFT", "title": "MICROSOFT CORP"}
        });
        assert_eq!(parse_cik(&v, "AAPL"), Some((320193, "Apple Inc.".into())));
        assert_eq!(parse_cik(&v, "ZZZZ"), None);
    }

    #[test]
    fn reads_latest_annual_figures() {
        let v: serde_json::Value = serde_json::json!({
            "entityName": "Apple Inc.",
            "facts": {"us-gaap": {
                "Revenues": {"units": {"USD": [
                    {"val": 100.0, "fy": 2024, "fp": "FY", "form": "10-K"},
                    {"val": 120.0, "fy": 2025, "fp": "FY", "form": "10-K"},
                    {"val": 30.0, "fy": 2026, "fp": "Q1", "form": "10-Q"}
                ]}},
                "NetIncomeLoss": {"units": {"USD": [
                    {"val": 25.0, "fy": 2025, "fp": "FY", "form": "10-K"}
                ]}}
            }}
        });
        let f = parse_facts(&v, 320193);
        assert_eq!(f.name, "Apple Inc.");
        assert_eq!(f.revenue, Some((120.0, 2025)));
        assert_eq!(f.net_income, Some((25.0, 2025)));
        assert_eq!(f.assets, None);
    }
}
