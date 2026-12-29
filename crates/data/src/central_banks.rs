//! The Bank of England's and the Bank of Canada's own statistics, no
//! key (endpoints, terms and figures checked 2026-12-29):
//!
//! - `BOE:`: the Bank of England's interactive database, one CSV per
//!   request with up to 300 series. Open Government Licence v3.0,
//!   except some exchange rates and LSEG's data, which aren't here.
//! - `BOC:`: the Bank of Canada's Valet API. Free to reuse naming the
//!   Bank, except what belongs to others: its benchmark bond yields
//!   are CanDeal's and its exchange rates come from LSEG, so neither
//!   is here.
//!
//! Series of one bank and one frequency go in a single request.
//!
//! Privacy: each bank sees the user's IP and the series asked for.
//! Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    England,
    Canada,
}

impl Bank {
    pub const ALL: [Bank; 2] = [Bank::England, Bank::Canada];

    /// The catalogue and sync id.
    pub fn source_id(self) -> &'static str {
        match self {
            Bank::England => "boe",
            Bank::Canada => "boc",
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Bank::England => "Bank of England",
            Bank::Canada => "Bank of Canada",
        }
    }

    pub fn licence(self) -> &'static str {
        match self {
            Bank::England => {
                "Open Government Licence v3.0, free to use with attribution. Source: Bank of England; SONIA data licensed under the Open Government Licence v3.0."
            }
            Bank::Canada => {
                "Free to use naming the Bank, which endorses nothing here. Source: Bank of Canada, bankofcanada.ca."
            }
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            Bank::England => "United Kingdom · Bank of England",
            Bank::Canada => "Canada · Bank of Canada",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Every {
    Day,
    Week,
    Month,
}

impl Every {
    pub const ALL: [Every; 3] = [Every::Day, Every::Week, Every::Month];

    pub fn label(self) -> &'static str {
        match self {
            Every::Day => "daily",
            Every::Week => "weekly",
            Every::Month => "monthly",
        }
    }
}

/// One catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`BOE:RATE`).
    pub id: &'static str,
    pub bank: Bank,
    /// The bank's own code.
    pub code: &'static str,
    pub every: Every,
    pub units: &'static str,
    pub adjusted: bool,
    pub name: &'static str,
}

const fn uk(id: &'static str, code: &'static str, every: Every, units: &'static str, name: &'static str) -> Series {
    Series {
        id,
        bank: Bank::England,
        code,
        every,
        units,
        adjusted: false,
        name,
    }
}

const fn ca(id: &'static str, code: &'static str, every: Every, units: &'static str, name: &'static str) -> Series {
    Series {
        id,
        bank: Bank::Canada,
        code,
        every,
        units,
        adjusted: false,
        name,
    }
}

/// The same series, seasonally adjusted.
const fn adjusted(s: Series) -> Series {
    Series { adjusted: true, ..s }
}

#[rustfmt::skip]
pub const CATALOG: &[Series] = &[
    uk("BOE:RATE", "IUDBEDR", Every::Day, "percent", "Bank Rate, Bank of England"),
    uk("BOE:SONIA", "IUDSOIA", Every::Day, "percent", "SONIA overnight rate"),
    uk("BOE:GILT5Y", "IUDSNPY", Every::Day, "percent", "UK gilt yield, 5 years (par)"),
    uk("BOE:GILT10Y", "IUDMNPY", Every::Day, "percent", "UK gilt yield, 10 years (par)"),
    uk("BOE:GILT20Y", "IUDLNPY", Every::Day, "percent", "UK gilt yield, 20 years (par)"),
    uk("BOE:REAL10Y", "IUDMRZC", Every::Day, "percent", "UK real yield, 10 years (zero coupon)"),
    uk("BOE:INFL10Y", "IUDMIZC", Every::Day, "percent", "UK inflation priced in gilts (RPI), 10 years"),
    uk("BOE:RESERVES", "RPWB56A", Every::Week, "GBP millions", "Bank reserves at the Bank of England"),
    uk("BOE:NOTES", "RPWB55A", Every::Week, "GBP millions", "Sterling notes in circulation"),
    uk("BOE:MORTGAGE_2Y", "IUMBV34", Every::Month, "percent", "UK mortgage rate, 2-year fixed, 75% of value"),
    uk("BOE:MORTGAGE_5Y", "IUMBV42", Every::Month, "percent", "UK mortgage rate, 5-year fixed, 75% of value"),
    uk("BOE:MORTGAGE_STOCK", "CFMHSDE", Every::Month, "percent", "UK average rate on outstanding mortgages"),
    uk("BOE:CARD", "IUMCCTL", Every::Month, "percent", "UK credit card rate"),
    adjusted(uk("BOE:APPROVALS", "LPMVTVX", Every::Month, "approvals", "UK mortgage approvals for house purchase")),
    adjusted(uk("BOE:M4_YOY", "LPMVQJW", Every::Month, "percent", "UK money supply (M4), 12-month growth")),
    adjusted(uk("BOE:M4L_YOY", "LPMVWVP", Every::Month, "percent", "UK lending (M4 lending), 12-month growth")),
    ca("BOC:RATE", "V39079", Every::Day, "percent", "Policy rate, Bank of Canada"),
    ca("BOC:CORRA", "AVG.INTWO", Every::Day, "percent", "CORRA overnight rate, Canada"),
    ca("BOC:TBILL3M", "V80691344", Every::Week, "percent", "Canada 3-month Treasury bill yield"),
    ca("BOC:PRIME", "V80691311", Every::Week, "percent", "Canada prime rate"),
    ca("BOC:MORTGAGE_5Y", "V80691335", Every::Week, "percent", "Canada posted 5-year mortgage rate"),
    ca("BOC:ASSETS", "V36610", Every::Week, "CAD millions", "Bank of Canada total assets"),
    ca("BOC:RESERVES", "V36636", Every::Week, "CAD millions", "Bank reserves at the Bank of Canada"),
    ca("BOC:BCPI", "W.BCPI", Every::Week, "index, 1972 = 100", "Commodity price index, Bank of Canada"),
    ca("BOC:BCPI_ENERGY", "M.ENER", Every::Month, "index, 1972 = 100", "Energy price index, Bank of Canada"),
    ca("BOC:CPI_YOY", "STATIC_TOTALCPICHANGE", Every::Month, "percent", "Canada inflation (CPI), yearly"),
    ca("BOC:CPI_TRIM", "CPI_TRIM", Every::Month, "percent", "Canada core inflation (CPI-trim), yearly"),
    ca("BOC:CPI_MEDIAN", "CPI_MEDIAN", Every::Month, "percent", "Canada core inflation (CPI-median), yearly"),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// The series that come from one bank.
pub fn ids(source: &'static str) -> impl Iterator<Item = &'static str> {
    CATALOG
        .iter()
        .filter(move |s| s.bank.source_id() == source)
        .map(|s| s.id)
}

/// One bank's series of one frequency: a single request.
pub fn batch(bank: Bank, every: Every) -> impl Iterator<Item = &'static Series> {
    CATALOG.iter().filter(move |s| s.bank == bank && s.every == every)
}

/// The address that asks for a batch from a day on.
pub fn url(bank: Bank, every: Every, from: jiff::civil::Date) -> String {
    let codes: Vec<&str> = batch(bank, every).map(|s| s.code).collect();
    let codes = codes.join(",");
    match bank {
        Bank::England => format!(
            "https://www.bankofengland.co.uk/boeapps/database/_iadb-fromshowcolumns.asp?csv.x=yes&Datefrom={}&Dateto=now&SeriesCodes={codes}&CSVF=TN&UsingCodes=Y&VPD=Y&VFD=N",
            from.strftime("%d/%b/%Y")
        ),
        Bank::Canada => {
            format!("https://www.bankofcanada.ca/valet/observations/{codes}/json?start_date={from}")
        }
    }
}

type Found = Vec<(&'static Series, Vec<Observation>)>;

/// Asks a bank for its series of one frequency, from a day
/// (`YYYY-MM-DD`) on or, without one, since they begin.
pub fn fetch(bank: Bank, every: Every, from: Option<&str>) -> Result<Found> {
    let from = from
        .and_then(|d| d.parse().ok())
        .unwrap_or(jiff::civil::date(1970, 1, 1));
    let url = url(bank, every, from);
    let found = match bank {
        Bank::England => parse_england(every, &provider::get_text(&Shared, &url)?),
        Bank::Canada => parse_canada(every, &provider::get_json(&Shared, &url)?),
    };
    if found.is_empty() {
        return Err(Error::Bad(format!(
            "The {} answered without any figures",
            bank.source()
        )));
    }
    Ok(found)
}

/// Reads the Bank of England's table: a heading of codes, then a row
/// per day with blanks where a series has nothing. When it can't
/// answer it sends a web page, which has no such heading.
pub fn parse_england(every: Every, text: &str) -> Found {
    let mut lines = text.lines().map(str::trim);
    let heads: Vec<&str> = lines.next().unwrap_or_default().split(',').map(str::trim).collect();
    if heads.first() != Some(&"DATE") {
        return Vec::new();
    }
    let rows: Vec<(String, Vec<&str>)> = lines
        .filter_map(|l| {
            let cells: Vec<&str> = l.split(',').map(str::trim).collect();
            let day = jiff::civil::Date::strptime("%d %b %Y", cells[0]).ok()?;
            Some((dated(every, day), cells))
        })
        .collect();
    collect(Bank::England, every, |s| {
        let Some(at) = heads.iter().position(|h| *h == s.code) else {
            return Vec::new();
        };
        rows.iter()
            .filter_map(|(date, cells)| point(date, cells.get(at)?))
            .collect()
    })
}

/// Reads a Valet reply: a list of days, each with the series that
/// have a figure for it.
pub fn parse_canada(every: Every, v: &serde_json::Value) -> Found {
    let days = v["observations"].as_array().map(Vec::as_slice).unwrap_or_default();
    collect(Bank::Canada, every, |s| {
        days.iter()
            .filter_map(|day| {
                let date = dated(every, day["d"].as_str()?.parse().ok()?);
                point(&date, day[s.code]["v"].as_str()?)
            })
            .collect()
    })
}

fn collect(bank: Bank, every: Every, read: impl Fn(&Series) -> Vec<Observation>) -> Found {
    batch(bank, every)
        .map(|s| {
            let mut obs = read(s);
            obs.sort_by(|a, b| a.date.cmp(&b.date));
            obs.dedup_by(|a, b| a.date == b.date);
            (s, obs)
        })
        .filter(|(_, obs)| !obs.is_empty())
        .collect()
}

/// A month's figure goes on its first day, as in every other source.
fn dated(every: Every, day: jiff::civil::Date) -> String {
    match every {
        Every::Month => day.first_of_month(),
        Every::Day | Every::Week => day,
    }
    .to_string()
}

fn point(date: &str, value: &str) -> Option<Observation> {
    let value: f64 = value.parse().ok().filter(|v: &f64| v.is_finite())?;
    Some(Observation {
        date: date.to_string(),
        value,
        published: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_series_is_unique_and_carries_its_bank() {
        let mut seen = std::collections::HashSet::new();
        for s in CATALOG {
            assert!(seen.insert(s.id) && seen.insert(s.code), "{} twice", s.id);
            let prefix = s.id.split(':').next().unwrap().to_lowercase();
            assert_eq!(prefix, s.bank.source_id(), "{}", s.id);
        }
        for bank in Bank::ALL {
            for every in Every::ALL {
                assert!(batch(bank, every).next().is_some(), "{bank:?} {every:?}");
            }
        }
    }

    #[test]
    fn a_request_names_its_series_and_first_day() {
        let day = jiff::civil::date(2026, 12, 1);
        let uk = url(Bank::England, Every::Week, day);
        assert!(
            uk.contains("Datefrom=01/Dec/2026") && uk.contains("SeriesCodes=RPWB56A,RPWB55A&"),
            "{uk}"
        );
        let ca = url(Bank::Canada, Every::Day, day);
        assert!(ca.ends_with("/V39079,AVG.INTWO/json?start_date=2026-12-01"), "{ca}");
    }

    #[test]
    fn reads_the_bank_of_englands_table() {
        let text = "DATE,IUDBEDR,IUDMNPY\r\n17 Dec 2026,4,5\r\n18 Dec 2026,4,\r\n";
        let got = parse_england(Every::Day, text);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].0.id, got[0].1.len()), ("BOE:RATE", 2));
        assert_eq!(got[1].1.len(), 1, "a blank is skipped, not read as zero");
        let monthly = parse_england(Every::Month, "DATE,IUMBV34\n30 Nov 2026,5.3\n");
        assert_eq!(monthly[0].1[0].date, "2026-11-01");
        assert!(parse_england(Every::Day, "<!DOCTYPE html>\n<html>").is_empty());
    }

    #[test]
    fn reads_a_valet_reply() {
        let v = serde_json::json!({"observations": [
            {"d": "2026-12-22", "V39079": {"v": "2.75"}, "AVG.INTWO": {"v": "2.81"}},
            {"d": "2026-12-23", "V39079": {"v": "2.75"}, "AVG.INTWO": {}},
        ]});
        let got = parse_canada(Every::Day, &v);
        assert_eq!((got[0].0.id, got[0].1.len()), ("BOC:RATE", 2));
        assert_eq!((got[1].1.len(), got[1].1[0].value), (1, 2.81));
        assert!(parse_canada(Every::Day, &serde_json::json!({"message": "not found"})).is_empty());
    }
}
