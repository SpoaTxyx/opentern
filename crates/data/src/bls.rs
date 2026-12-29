//! US jobs and inflation from the Bureau of Labor Statistics itself, no
//! key (terms and API checked 2026-12-29).
//!
//! The first version of its public API takes 25 series and ten years a
//! request and 25 requests a day per connection, so the catalogue is
//! one request, twice a day at most, and the years before come in two
//! more, once. Public domain. The BLS asks to be cited with the date
//! the data were retrieved and with the sentence in `LICENCE`.
//!
//! The figures are the ones FRED republishes: a board's row that comes
//! from FRED shows these while there is no FRED key
//! (`board::stand_in`).
//!
//! Privacy: the BLS sees the user's IP and the list of series, the
//! same for everyone. Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};

const URL: &str = "https://api.bls.gov/publicAPI/v1/timeseries/data/";
/// Years a request may span, and series it may hold.
pub const YEARS: i16 = 10;
pub const SERIES: usize = 25;
/// Where the history starts: thirty years are three requests.
pub const FIRST_YEAR: i16 = 1997;

pub const SOURCE: &str = "US Bureau of Labor Statistics";
pub const LICENCE: &str = "Public domain. Source: US Bureau of Labor Statistics. BLS.gov cannot vouch for the data or analyses derived from these data after the data have been retrieved from BLS.gov.";
pub const CATEGORY: &str = "United States · Jobs and prices (BLS)";

/// One catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`BLS:CPI`).
    pub id: &'static str,
    /// The BLS's own code.
    pub code: &'static str,
    pub frequency: &'static str,
    pub units: &'static str,
    pub adjusted: bool,
    pub name: &'static str,
}

const fn sa(id: &'static str, code: &'static str, units: &'static str, name: &'static str) -> Series {
    Series {
        id,
        code,
        frequency: "monthly",
        units,
        adjusted: true,
        name,
    }
}

const fn raw(s: Series) -> Series {
    Series { adjusted: false, ..s }
}

const fn quarterly(s: Series) -> Series {
    Series {
        frequency: "quarterly",
        ..s
    }
}

const CPI: &str = "index, 1982-84 = 100";
const PPI: &str = "index, Nov 2009 = 100";

#[rustfmt::skip]
pub const CATALOG: &[Series] = &[
    sa("BLS:CPI", "CUSR0000SA0", CPI, "US consumer prices (CPI)"),
    sa("BLS:CPI_CORE", "CUSR0000SA0L1E", CPI, "US core consumer prices, without food and energy"),
    sa("BLS:CPI_SHELTER", "CUSR0000SAH1", CPI, "US consumer prices, shelter"),
    sa("BLS:CPI_FOOD", "CUSR0000SAF1", CPI, "US consumer prices, food"),
    sa("BLS:CPI_ENERGY", "CUSR0000SA0E", CPI, "US consumer prices, energy"),
    sa("BLS:CPI_SERVICES", "CUSR0000SASLE", CPI, "US consumer prices, services without energy"),
    raw(sa("BLS:PPI", "WPUFD4", PPI, "US producer prices, final demand")),
    raw(sa("BLS:IMPORT_PRICES", "EIUIR", "index, 2000 = 100", "US import prices")),
    sa("BLS:UNEMPLOYMENT", "LNS14000000", "percent", "US unemployment rate"),
    sa("BLS:U6", "LNS13327709", "percent", "US broad unemployment rate (U-6)"),
    sa("BLS:PARTICIPATION", "LNS11300000", "percent", "US participation rate"),
    sa("BLS:PARTICIPATION_25_54", "LNS11300060", "percent", "US participation rate, 25 to 54 years"),
    sa("BLS:EMPLOYMENT_RATIO", "LNS12300000", "percent", "US employment to population"),
    sa("BLS:WEEKS_UNEMPLOYED", "LNS13008275", "weeks", "US weeks unemployed, average"),
    sa("BLS:PAYROLLS", "CES0000000001", "thousands of jobs", "US payrolls, total nonfarm"),
    sa("BLS:PAYROLLS_PRIVATE", "CES0500000001", "thousands of jobs", "US payrolls, private sector"),
    sa("BLS:PAYROLLS_FACTORY", "CES3000000001", "thousands of jobs", "US payrolls, manufacturing"),
    sa("BLS:PAYROLLS_TEMP", "CES6056132001", "thousands of jobs", "US payrolls, temporary help"),
    sa("BLS:EARNINGS", "CES0500000003", "dollars per hour", "US hourly earnings, private sector"),
    sa("BLS:HOURS", "CES0500000002", "hours a week", "US weekly hours, private sector"),
    sa("BLS:OPENINGS", "JTS000000000000000JOL", "thousands of jobs", "US job openings (JOLTS)"),
    sa("BLS:QUITS", "JTS000000000000000QUR", "percent", "US quits rate (JOLTS)"),
    sa("BLS:LAYOFFS", "JTS000000000000000LDR", "percent", "US layoffs rate (JOLTS)"),
    raw(quarterly(sa("BLS:LABOUR_COST", "CIU1010000000000A", "percent", "US employment cost index, yearly change"))),
    quarterly(sa("BLS:PRODUCTIVITY", "PRS85006092", "percent", "US productivity, quarterly change at a yearly rate")),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// Asks for the whole catalogue over the ten years up to `last`.
pub fn fetch(last: i16) -> Result<Vec<(&'static Series, Vec<Observation>)>> {
    let codes: Vec<&str> = CATALOG.iter().map(|s| s.code).collect();
    let body = serde_json::json!({
        "seriesid": codes,
        "startyear": (last - YEARS + 1).to_string(),
        "endyear": last.to_string(),
    });
    parse(&provider::post_json(&Shared, URL, &body)?)
}

/// Reads a reply. A month without a figure (October 2025, when the
/// office was shut) is left out, and so are yearly averages.
pub fn parse(v: &serde_json::Value) -> Result<Vec<(&'static Series, Vec<Observation>)>> {
    if v["status"].as_str() != Some("REQUEST_SUCCEEDED") {
        let said = v["message"][0].as_str().unwrap_or("no reason given");
        return Err(Error::Bad(if said.contains("daily threshold") {
            "The BLS gives 25 free requests a day per connection and today's are used up".into()
        } else {
            format!("The BLS refused the request: {said}")
        }));
    }
    let found: Vec<_> = v["Results"]["series"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|s| {
            let of = CATALOG.iter().find(|c| Some(c.code) == s["seriesID"].as_str())?;
            let mut obs: Vec<Observation> = s["data"].as_array()?.iter().filter_map(point).collect();
            obs.sort_by(|a, b| a.date.cmp(&b.date));
            (!obs.is_empty()).then_some((of, obs))
        })
        .collect();
    if found.is_empty() {
        return Err(Error::Bad("The BLS answered without any figures".into()));
    }
    Ok(found)
}

fn point(v: &serde_json::Value) -> Option<Observation> {
    let year: u16 = v["year"].as_str()?.parse().ok()?;
    let period = v["period"].as_str()?;
    let n: u8 = period.get(1..)?.parse().ok()?;
    let month = match period.get(..1)? {
        "M" if (1..=12).contains(&n) => n,
        "Q" if (1..=4).contains(&n) => n * 3 - 2,
        _ => return None,
    };
    let value: f64 = v["value"].as_str()?.replace(',', "").parse().ok()?;
    value.is_finite().then(|| Observation {
        date: format!("{year:04}-{month:02}-01"),
        value,
        published: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_is_one_request() {
        assert!(CATALOG.len() <= SERIES);
        let mut seen = std::collections::HashSet::new();
        for s in CATALOG {
            assert!(
                s.id.starts_with("BLS:") && seen.insert(s.id) && seen.insert(s.code),
                "{}",
                s.id
            );
        }
    }

    #[test]
    fn reads_months_quarters_and_gaps() {
        let v = serde_json::json!({"status": "REQUEST_SUCCEEDED", "message": [], "Results": {"series": [
            {"seriesID": "CUSR0000SA0", "data": [
                {"year": "2025", "period": "M11", "value": "324.122"},
                {"year": "2025", "period": "M10", "value": "-"},
                {"year": "2025", "period": "M09", "value": "324.368"},
                {"year": "2025", "period": "M13", "value": "321.0"}]},
            {"seriesID": "PRS85006092", "data": [{"year": "2026", "period": "Q03", "value": "4.9"}]},
            {"seriesID": "UNKNOWN", "data": [{"year": "2026", "period": "M01", "value": "1"}]}
        ]}});
        let got = parse(&v).unwrap();
        assert_eq!(got.len(), 2);
        let dates: Vec<_> = got[0].1.iter().map(|o| o.date.as_str()).collect();
        assert_eq!(dates, ["2025-09-01", "2025-11-01"]);
        assert_eq!(
            (got[1].0.id, got[1].1[0].date.as_str()),
            ("BLS:PRODUCTIVITY", "2026-07-01")
        );
    }

    #[test]
    fn a_refusal_says_why() {
        let v = serde_json::json!({"status": "REQUEST_NOT_PROCESSED", "Results": {}, "message": [
            "Request could not be serviced, as the daily threshold for total number of requests has been reached."]});
        assert!(parse(&v).unwrap_err().to_string().contains("25 free requests a day"));
    }
}
