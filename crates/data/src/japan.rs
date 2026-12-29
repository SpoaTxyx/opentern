//! Japan, no key (endpoints, terms and figures checked 2026-12-29):
//! the Bank of Japan's rates, money, prices, balance sheet and Tankan
//! survey, through its data search API; and the yields of the
//! government's bonds, from the Ministry of Finance's files.
//!
//! The API answers with one statistic and frequency per request, so
//! there are twelve, each with its whole history (indices are rebased
//! and old months corrected). The bonds come in two files: everything
//! up to last month, and this month.
//!
//! Terms: the Bank allows non-commercial copying that names it and
//! asks for the credit in `BOJ_LICENCE`; the Ministry uses the Public
//! Data License 1.0.
//!
//! Privacy: both see the user's IP and the series asked for. Nothing
//! else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};

pub const BOJ_SOURCE: &str = "Bank of Japan";
pub const BOJ_LICENCE: &str = "Non-commercial use naming the source. This service uses the API provided by the \"Bank of Japan Time-Series Data Search.\" The Bank of Japan does not guarantee the content of the service.";
pub const JGB_SOURCE: &str = "Ministry of Finance, Japan";
pub const JGB_LICENCE: &str =
    "Free to use naming the source (Public Data License 1.0). Source: Ministry of Finance, Japan, Interest Rate.";
pub const CATEGORY: &str = "Japan";

/// One of the Bank's statistics, at one frequency: one request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table {
    db: &'static str,
    pub frequency: &'static str,
}

const fn table(db: &'static str, frequency: &'static str) -> Table {
    Table { db, frequency }
}

const CALL: Table = table("FM01", "daily");
const LOAN_RATE: Table = table("IR01", "monthly");
const BANK_RATES: Table = table("IR04", "monthly");
const YEN: Table = table("FM09", "monthly");
const BASE: Table = table("MD01", "monthly");
const MONEY: Table = table("MD02", "monthly");
const LENDING: Table = table("MD13", "monthly");
const ACCOUNTS: Table = table("BS01", "monthly");
const PRODUCER: Table = table("PR01", "monthly");
const SERVICES: Table = table("PR02", "monthly");
const BALANCE: Table = table("BP01", "monthly");
const TANKAN: Table = table("CO", "quarterly");

pub const TABLES: &[Table] = &[
    CALL, LOAN_RATE, BANK_RATES, YEN, BASE, MONEY, LENDING, ACCOUNTS, PRODUCER, SERVICES, BALANCE, TANKAN,
];

/// One of the Bank's series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`BOJ:CALL`).
    pub id: &'static str,
    pub table: Table,
    /// The Bank's code.
    pub code: &'static str,
    pub name: &'static str,
    pub units: &'static str,
}

const fn s(id: &'static str, table: Table, code: &'static str, name: &'static str, units: &'static str) -> Series {
    Series {
        id,
        table,
        code,
        name,
        units,
    }
}

const PCT: &str = "percent";
const YOY: &str = "percent, year over year";
const YEN100M: &str = "100 million yen";
const INDEX: &str = "index, 2020 = 100";
const DI: &str = "net percent of companies";

#[rustfmt::skip]
pub const CATALOG: &[Series] = &[
    s("BOJ:CALL", CALL, "STRDCLUCON", "Japan overnight call rate", PCT),
    s("BOJ:LOAN_RATE", LOAN_RATE, "MADR1M", "Bank of Japan basic loan rate", PCT),
    s("BOJ:BANK_NEW_LOANS", BANK_RATES, "DLLR2CIDBNL1", "Japan bank rate on new loans", PCT),
    s("BOJ:BANK_ALL_LOANS", BANK_RATES, "DLLR2CIDBST1", "Japan bank rate on all loans", PCT),
    s("BOJ:YEN_NOMINAL", YEN, "FX180110001", "Yen against its trading partners, nominal", INDEX),
    s("BOJ:YEN_REAL", YEN, "FX180110002", "Yen against its trading partners, real", INDEX),
    s("BOJ:MONETARY_BASE", BASE, "MABS1AN11", "Japan monetary base", YEN100M),
    s("BOJ:M2_YOY", MONEY, "MAM1YAM2M2MO", "Japan M2 money, yearly change", YOY),
    s("BOJ:M3_YOY", MONEY, "MAM1YAM3M3MO", "Japan M3 money, yearly change", YOY),
    s("BOJ:LENDING_YOY", LENDING, "FAAPOBAL1@", "Japan bank lending, yearly change", YOY),
    s("BOJ:ASSETS", ACCOUNTS, "MABJMTA", "Bank of Japan total assets", YEN100M),
    s("BOJ:BONDS", ACCOUNTS, "MABJMA5B", "Government bonds held by the Bank of Japan", YEN100M),
    s("BOJ:ETFS", ACCOUNTS, "MABJMA003", "Stock funds (ETFs) held by the Bank of Japan", YEN100M),
    s("BOJ:PPI", PRODUCER, "PRCG20_2200000000", "Japan producer prices", INDEX),
    s("BOJ:IMPORT_PRICES", PRODUCER, "PRCG20_2600000000", "Japan import prices, in yen", INDEX),
    s("BOJ:EXPORT_PRICES", PRODUCER, "PRCG20_2400000000", "Japan export prices, in yen", INDEX),
    s("BOJ:SERVICES_PPI", SERVICES, "PRCS20_5200000000", "Japan services producer prices", INDEX),
    s("BOJ:CURRENT_ACCOUNT", BALANCE, "BPBP6JYNCB", "Japan current account", YEN100M),
    s("BOJ:GOODS_BALANCE", BALANCE, "BPBP6JYNTB", "Japan trade in goods, balance", YEN100M),
    s("BOJ:TANKAN_LARGE_MFG", TANKAN, "TK99F1000601GCQ01000", "Tankan, large manufacturers", DI),
    s("BOJ:TANKAN_LARGE_SVC", TANKAN, "TK99F2000601GCQ01000", "Tankan, large non-manufacturers", DI),
    s("BOJ:TANKAN_SMALL_MFG", TANKAN, "TK99F1000601GCQ03000", "Tankan, small manufacturers", DI),
    s("BOJ:TANKAN_SMALL_SVC", TANKAN, "TK99F2000601GCQ03000", "Tankan, small non-manufacturers", DI),
    s("BOJ:EXPECTED_CPI_1Y", TANKAN, "TK99F0000204HCQ00000", "Inflation companies in Japan expect in 1 year", PCT),
    s("BOJ:EXPECTED_CPI_5Y", TANKAN, "TK99F0000206HCQ00000", "Inflation companies in Japan expect in 5 years", PCT),
];

/// One maturity of the government's bonds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bond {
    /// Stored id and chart symbol (`JGB:10Y`).
    pub id: &'static str,
    /// The column of the Ministry's files.
    column: &'static str,
    pub name: &'static str,
}

const fn bond(id: &'static str, column: &'static str, name: &'static str) -> Bond {
    Bond { id, column, name }
}

pub const BONDS: &[Bond] = &[
    bond("JGB:1Y", "1Y", "Japan 1-year government bond yield"),
    bond("JGB:2Y", "2Y", "Japan 2-year government bond yield"),
    bond("JGB:5Y", "5Y", "Japan 5-year government bond yield"),
    bond("JGB:10Y", "10Y", "Japan 10-year government bond yield"),
    bond("JGB:20Y", "20Y", "Japan 20-year government bond yield"),
    bond("JGB:30Y", "30Y", "Japan 30-year government bond yield"),
    bond("JGB:40Y", "40Y", "Japan 40-year government bond yield"),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// The Bank's series that go below zero.
pub fn signed(id: &str) -> bool {
    series(id).is_some_and(|s| s.table == BALANCE || s.units == DI || s.units == YOY || s.units == PCT)
}

/// The Bank's series of one table.
pub fn batch(table: Table) -> impl Iterator<Item = &'static Series> {
    CATALOG.iter().filter(move |s| s.table == table)
}

pub type Found<T> = Vec<(&'static T, Vec<Observation>)>;

/// The address that asks for one table's series, whole.
pub fn url(table: Table) -> String {
    let codes: Vec<String> = batch(table).map(|s| s.code.replace('@', "%40")).collect();
    format!(
        "https://www.stat-search.boj.or.jp/api/v1/getDataCode?format=json&lang=en&db={}&code={}",
        table.db,
        codes.join(",")
    )
}

/// Asks the Bank for one table.
pub fn fetch(table: Table) -> Result<Found<Series>> {
    let found = parse(table, &provider::get_json(&Shared, &url(table))?);
    if found.is_empty() {
        return Err(Error::Bad("The Bank of Japan answered without any figures".into()));
    }
    Ok(found)
}

/// Reads the Bank's answer: per series, its dates and its values.
/// Days and months without a figure come as null.
pub fn parse(table: Table, v: &serde_json::Value) -> Found<Series> {
    let sets = v["RESULTSET"].as_array().map(Vec::as_slice).unwrap_or_default();
    batch(table)
        .filter_map(|s| {
            let set = sets.iter().find(|r| r["SERIES_CODE"].as_str() == Some(s.code))?;
            let dates = set["VALUES"]["SURVEY_DATES"].as_array()?;
            let values = set["VALUES"]["VALUES"].as_array()?;
            let obs: Vec<Observation> = dates
                .iter()
                .zip(values)
                .filter_map(|(d, v)| {
                    Some(Observation {
                        date: day(d.as_i64()?, table.frequency)?,
                        value: v.as_f64()?,
                        published: None,
                    })
                })
                .collect();
            (!obs.is_empty()).then_some((s, obs))
        })
        .collect()
}

/// `20261225`, `202611` (month) or `202604` (quarter) as the first day
/// it covers.
fn day(n: i64, frequency: &str) -> Option<String> {
    let (year, month, day) = match frequency {
        "daily" => (n / 10_000, n / 100 % 100, n % 100),
        "quarterly" => (n / 100, n % 100 * 3 - 2, 1),
        _ => (n / 100, n % 100, 1),
    };
    let date = jiff::civil::Date::new(year.try_into().ok()?, month.try_into().ok()?, day.try_into().ok()?);
    Some(date.ok()?.to_string())
}

const BOND_FILES: &str = "https://www.mof.go.jp/english/policy/jgbs/reference/interest_rate";

/// The bonds' yields this month.
pub fn fetch_bonds_month() -> Result<Found<Bond>> {
    fetch_bonds("jgbcme.csv")
}

/// The bonds' yields since 1974, up to the end of last month.
pub fn fetch_bonds_all() -> Result<Found<Bond>> {
    fetch_bonds("historical/jgbcme_all.csv")
}

fn fetch_bonds(file: &str) -> Result<Found<Bond>> {
    // Bytes, because the note that closes the file isn't UTF-8.
    let bytes = provider::get_bytes(&Shared, &format!("{BOND_FILES}/{file}"))?.unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    if !text.contains("Date,1Y") {
        return Err(Error::Bad(
            "Japan's Ministry of Finance answered without its table".into(),
        ));
    }
    Ok(parse_bonds(&text))
}

/// Reads the Ministry's table: a title, the maturities, then a day per
/// line (`2026/12/1`), `-` where a maturity had no bond.
pub fn parse_bonds(text: &str) -> Found<Bond> {
    let mut lines = text.lines().map(str::trim).skip_while(|l| !l.starts_with("Date,"));
    let heads: Vec<&str> = lines.next().unwrap_or_default().split(',').collect();
    let rows: Vec<(String, Vec<&str>)> = lines
        .filter_map(|line| {
            let cells: Vec<&str> = line.split(',').collect();
            let mut date = cells[0].split('/');
            let mut next = || date.next()?.parse::<i16>().ok();
            let (year, month, day) = (next()?, next()?, next()?);
            let date = jiff::civil::Date::new(year, month.try_into().ok()?, day.try_into().ok()?).ok()?;
            Some((date.to_string(), cells))
        })
        .collect();
    BONDS
        .iter()
        .filter_map(|b| {
            let at = heads.iter().position(|h| *h == b.column)?;
            let obs: Vec<Observation> = rows
                .iter()
                .filter_map(|(date, cells)| {
                    Some(Observation {
                        date: date.clone(),
                        value: cells.get(at)?.parse().ok()?,
                        published: None,
                    })
                })
                .collect();
            (!obs.is_empty()).then_some((b, obs))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_series_is_unique_and_in_a_table_that_is_asked_for() {
        let mut seen = std::collections::HashSet::new();
        for s in CATALOG {
            assert!(seen.insert(s.id) && seen.insert(s.code), "{} twice", s.id);
            assert!(s.id.starts_with("BOJ:"), "{}", s.id);
        }
        assert_eq!(TABLES.iter().map(|t| batch(*t).count()).sum::<usize>(), CATALOG.len());
        assert!(TABLES.iter().all(|t| batch(*t).count() > 0));
        assert!(url(LENDING).ends_with("&db=MD13&code=FAAPOBAL1%40"));
        assert!(signed("BOJ:CURRENT_ACCOUNT") && !signed("BOJ:ASSETS"));
    }

    #[test]
    fn reads_the_banks_answer_and_skips_empty_days() {
        let v = serde_json::json!({"RESULTSET": [{
            "SERIES_CODE": "STRDCLUCON",
            "VALUES": {"SURVEY_DATES": [20261224, 20261225, 20261226], "VALUES": [1.478, 1.5, null]},
        }]});
        let got = parse(CALL, &v);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.id, "BOJ:CALL");
        assert_eq!(got[0].1.len(), 2);
        assert_eq!(got[0].1[1].date, "2026-12-25");
        assert!(parse(CALL, &serde_json::json!({"STATUS": 400, "RESULTSET": []})).is_empty());
    }

    #[test]
    fn months_and_quarters_are_dated_on_their_first_day() {
        assert_eq!(day(202611, "monthly").unwrap(), "2026-11-01");
        assert_eq!(day(202604, "quarterly").unwrap(), "2026-10-01");
        assert_eq!(day(202613, "monthly"), None);
    }

    #[test]
    fn reads_the_bonds_table_up_to_its_closing_note() {
        let text = "Interest Rate,,,(Unit : %)\r\nDate,1Y,10Y,40Y\r\n2026/12/1,1.6,2.7,-\r\n2026/12/25,1.7,2.8,4.0\r\n,,,\r\n\"  please clear, the cache\",,,\r\n";
        let got = parse_bonds(text);
        let ids: Vec<&str> = got.iter().map(|(b, _)| b.id).collect();
        assert_eq!(ids, ["JGB:1Y", "JGB:10Y", "JGB:40Y"]);
        assert_eq!(got[1].1[0].date, "2026-12-01");
        assert_eq!(got[1].1[1].value, 2.8);
        assert_eq!(got[2].1.len(), 1, "a dash is no figure");
        assert!(parse_bonds("<html>").is_empty());
    }
}
