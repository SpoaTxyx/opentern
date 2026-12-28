//! Monthly world benchmark prices for metals and
//! agriculture, from the IMF Primary Commodity Price System
//! (PCPS), through the IMF's keyless SDMX 2.1 API (terms and
//! coverage checked 2026-12-28 against imf.org: the
//! commodity-prices page and FAQ, and the Copyright and
//! Usage page's special terms for statistical data):
//!
//! - No account and no key. PCPS is monthly, in current US
//!   dollars, updated during the first full week of each
//!   month with the previous month's prices; some prices
//!   start in 1980. These are monthly average benchmark
//!   prices, not tradable quotes and not daily data: the
//!   daily metals/agriculture symbols stay on labelled
//!   Yahoo, and energy spot/inventories stay on the EIA.
//! - The special terms name Primary Commodity Prices as
//!   statistical Data users may download, copy and use with
//!   attribution to the IMF, without altering its integrity.
//!   Commercial reuse needs IMF permission and bulk
//!   automated downloading is prohibited, so this cut is
//!   personal and local only: 17 named series in one small
//!   request at most twice a day, stored in the owner's
//!   database, never exported or redistributed
//!   (`personal_only` in the `od_*` catalogue).
//! - LBMA/LME/CME prices are not used: LBMA benchmark use
//!   needs an IBA licence, LME market data is a paid licence
//!   (annual fees in its official schedule) and CME
//!   prohibits scraping. USDA farm-gate prices and the World
//!   Bank Pink Sheet stay possible later cuts; PCPS already
//!   covers both families monthly from one official source.
//!
//! Privacy: the IMF only receives the user's IP and the series
//! asked for. Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Result, Shared};

/// One IMF PCPS catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`IMF:PGOLD`).
    pub id: &'static str,
    /// PCPS indicator code (`PGOLD`).
    pub code: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    pub adjusted: bool,
    pub licence: &'static str,
    pub note: &'static str,
}

const LICENCE: &str = "Source: International Monetary Fund, Primary Commodity Price System (PCPS), https://data.imf.org/en/datasets/IMF.RES:PCPS. Statistical data reusable with this attribution; commercial reuse needs IMF permission, so personal local use only, no export or redistribution.";
const SOURCE: &str = "International Monetary Fund (PCPS)";
const NOTE: &str = "Monthly average world benchmark price in current US dollars, IMF Primary Commodity Price System, updated in the first full week of each month with the previous month. Not a tradable quote and not daily data; daily symbols stay on labelled Yahoo.";

const fn make(code: &'static str, name: &'static str, category: &'static str, units: &'static str) -> Series {
    Series {
        // Filled by the `series!` macro from the code.
        id: "",
        code,
        name,
        category,
        source: SOURCE,
        units,
        frequency: "monthly",
        adjusted: false,
        licence: LICENCE,
        note: NOTE,
    }
}

const CAT_METALS: &str = "Commodities · Metals, monthly (IMF PCPS)";
const CAT_AGRI: &str = "Commodities · Agriculture, monthly (IMF PCPS)";
const TON: &str = "US dollars per metric ton";
const OZ: &str = "US dollars per troy ounce";
const CENT_LB: &str = "US cents per pound";

macro_rules! series {
    ($code:literal, $name:literal, $cat:expr, $units:expr) => {
        Series {
            id: concat!("IMF:", $code),
            ..make($code, $name, $cat, $units)
        }
    };
}

/// The metals/agriculture cut: precious and base metals
/// plus the main grains, softs and palm oil. Energy is not
/// duplicated here (EIA daily spot already covers it).
pub const CATALOG: &[Series] = &[
    series!("PGOLD", "Gold, monthly average (IMF PCPS)", CAT_METALS, OZ),
    series!("PSILVER", "Silver, monthly average (IMF PCPS)", CAT_METALS, OZ),
    series!("PCOPP", "Copper, monthly average (IMF PCPS)", CAT_METALS, TON),
    series!("PALUM", "Aluminium, monthly average (IMF PCPS)", CAT_METALS, TON),
    series!("PNICK", "Nickel, monthly average (IMF PCPS)", CAT_METALS, TON),
    series!("PZINC", "Zinc, monthly average (IMF PCPS)", CAT_METALS, TON),
    series!("PLEAD", "Lead, monthly average (IMF PCPS)", CAT_METALS, TON),
    series!("PTIN", "Tin, monthly average (IMF PCPS)", CAT_METALS, TON),
    series!("PIORECR", "Iron ore, monthly average (IMF PCPS)", CAT_METALS, TON),
    series!("PWHEAMT", "Wheat, monthly average (IMF PCPS)", CAT_AGRI, TON),
    series!("PMAIZMT", "Maize (corn), monthly average (IMF PCPS)", CAT_AGRI, TON),
    series!("PSOYB", "Soybeans, monthly average (IMF PCPS)", CAT_AGRI, TON),
    series!("PCOCO", "Cocoa, monthly average (IMF PCPS)", CAT_AGRI, TON),
    series!("PPOIL", "Palm oil, monthly average (IMF PCPS)", CAT_AGRI, TON),
    series!(
        "PCOFFOTM",
        "Coffee arabica, monthly average (IMF PCPS)",
        CAT_AGRI,
        CENT_LB
    ),
    series!("PSUGAISA", "Sugar, monthly average (IMF PCPS)", CAT_AGRI, CENT_LB),
    series!("PCOTTIND", "Cotton, monthly average (IMF PCPS)", CAT_AGRI, CENT_LB),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// Series whose staleness gates the sync.
pub const GATE: &str = "IMF:PGOLD";

/// One SDMX-CSV request for every catalogue series:
/// `G001` is the world, `USD` the price transformation,
/// `M` monthly. `from_year` is the incremental start;
/// `1980` asks the whole published history. One small
/// request, never a bulk download of the dataset.
pub fn url(from_year: i64) -> String {
    let codes = CATALOG.iter().map(|s| s.code).collect::<Vec<_>>().join("+");
    format!("https://api.imf.org/external/sdmx/2.1/data/IMF.RES,PCPS/G001.{codes}.USD.M?startPeriod={from_year}")
}

/// Splits one CSV line, honouring double-quoted fields.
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

/// `2026-M09` (SDMX monthly) or `2026-09` → `2026-09-01`.
fn month_date(period: &str) -> Option<String> {
    let (year, month) = period.split_once("-M").or_else(|| period.split_once('-'))?;
    if year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let month: u32 = month.parse().ok()?;
    (1..=12).contains(&month).then(|| format!("{year}-{month:02}-01"))
}

/// Parses SDMX-CSV by header name, so extra attribute
/// columns never shift the values. Only catalogue
/// indicators are kept; missing or non-finite values are
/// skipped, never stored as zero.
pub fn parse_csv(text: &str) -> Vec<(&'static str, Vec<Observation>)> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    let cols = csv_fields(header);
    let at = |name: &str| cols.iter().position(|c| c.trim() == name);
    let (Some(ind), Some(per), Some(val)) = (at("INDICATOR"), at("TIME_PERIOD"), at("OBS_VALUE")) else {
        return Vec::new();
    };
    let mut grouped: Vec<(&'static str, Vec<Observation>)> = Vec::new();
    for line in lines {
        let f = csv_fields(line);
        let (Some(code), Some(period), Some(raw)) = (f.get(ind), f.get(per), f.get(val)) else {
            continue;
        };
        let Some(s) = CATALOG.iter().find(|s| s.code == code.trim()) else {
            continue;
        };
        let (Some(date), Ok(value)) = (month_date(period.trim()), raw.trim().parse::<f64>()) else {
            continue;
        };
        if !value.is_finite() {
            continue;
        }
        let obs = Observation {
            date,
            value,
            published: None,
        };
        match grouped.iter_mut().find(|(g, _)| *g == s.id) {
            Some((_, list)) => list.push(obs),
            None => grouped.push((s.id, vec![obs])),
        }
    }
    for (_, list) in &mut grouped {
        list.sort_by(|a, b| a.date.cmp(&b.date));
        list.dedup_by(|a, b| a.date == b.date);
    }
    grouped
}

/// Fetches the catalogue in one request from `from_year`.
pub fn fetch(from_year: i64) -> Result<Vec<(&'static str, Vec<Observation>)>> {
    let text = provider::get_text(&Shared, &url(from_year))?;
    Ok(parse_csv(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_complete_and_honest() {
        assert_eq!(CATALOG.len(), 17);
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 17);
        for s in CATALOG {
            assert_eq!(s.id, format!("IMF:{}", s.code));
            assert_eq!(s.frequency, "monthly", "{}", s.id);
            assert!(s.licence.contains("International Monetary Fund"), "{}", s.id);
            assert!(s.licence.contains("no export"), "{}", s.id);
            assert!(s.note.contains("Not a tradable quote"), "{}", s.id);
        }
        assert!(series("IMF:PGOLD").unwrap().units.contains("troy ounce"));
        assert!(series("IMF:PWHEAMT").unwrap().units.contains("metric ton"));
        assert!(series("IMF:POILBRE").is_none(), "energy stays on the EIA");
        let u = url(1980);
        assert!(u.starts_with("https://api.imf.org/external/sdmx/2.1/data/IMF.RES,PCPS/G001.PGOLD+PSILVER+PCOPP+"));
        assert!(u.ends_with(".USD.M?startPeriod=1980"));
        assert!(!u.contains("all"), "never a bulk download");
    }

    #[test]
    fn parses_sdmx_csv_by_header_skipping_gaps() {
        // Extra attribute columns, quoted fields, a missing
        // value and an indicator outside the catalogue.
        let text = "DATAFLOW,COUNTRY,INDICATOR,DATA_TRANSFORMATION,FREQUENCY,TIME_PERIOD,OBS_VALUE,UNIT\n\
            IMF.RES:PCPS(1.0.0),G001,PGOLD,USD,M,2026-M09,3650.5,\"US dollars, per troy ounce\"\n\
            IMF.RES:PCPS(1.0.0),G001,PGOLD,USD,M,2026-M08,3400.25,USD\n\
            IMF.RES:PCPS(1.0.0),G001,PCOPP,USD,M,2026-M09,,USD\n\
            IMF.RES:PCPS(1.0.0),G001,POILBRE,USD,M,2026-M09,82.1,USD\n\
            IMF.RES:PCPS(1.0.0),G001,PWHEAMT,USD,M,2026-09,210.4,USD\n";
        let got = parse_csv(text);
        assert_eq!(got.len(), 2);
        let gold = &got.iter().find(|(id, _)| *id == "IMF:PGOLD").unwrap().1;
        assert_eq!(gold.len(), 2);
        assert_eq!(gold[0].date, "2026-08-01");
        assert_eq!(gold[1].value, 3650.5);
        let wheat = &got.iter().find(|(id, _)| *id == "IMF:PWHEAMT").unwrap().1;
        assert_eq!(wheat[0].date, "2026-09-01");
        assert!(parse_csv("").is_empty());
        assert!(parse_csv("a,b,c\n1,2,3").is_empty());
        assert_eq!(month_date("2026-M13"), None);
    }
}
