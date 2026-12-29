//! The World Bank's yearly figures by country, no key (endpoint,
//! licence and figures checked 2026-12-29): the size of each stock
//! market, growth, credit, reserves and trade, some since 1960.
//!
//! One request per indicator brings every country and year, because
//! past years are revised too. A year's figure comes out the summer
//! after, and is stored on that year's first day.
//!
//! Every indicator here says "CC BY-4.0" in the Bank's own metadata.
//!
//! Privacy: the World Bank sees the user's IP and the indicators
//! asked for. Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};
use std::sync::LazyLock;

pub const SOURCE: &str = "World Bank";
pub const LICENCE: &str =
    "Free to use and keep citing the source (CC BY 4.0). Source: World Bank, World Development Indicators.";
pub const CATEGORY: &str = "World · World Bank";
pub const FREQUENCY: &str = "annual";

/// One of the Bank's indicators: a request, a series per country.
#[derive(Debug, PartialEq, Eq)]
pub struct Indicator {
    pub code: &'static str,
    /// The end of the stored id (`WB:ES_MARKET_CAP`).
    suffix: &'static str,
    name: &'static str,
    pub units: &'static str,
    /// Areas it has no figures for, or whose figures stopped years ago.
    without: &'static [&'static str],
}

const fn indicator(
    code: &'static str,
    suffix: &'static str,
    name: &'static str,
    units: &'static str,
    without: &'static [&'static str],
) -> Indicator {
    Indicator {
        code,
        suffix,
        name,
        units,
        without,
    }
}

#[rustfmt::skip]
pub const INDICATORS: &[Indicator] = &[
    indicator("CM.MKT.LCAP.GD.ZS", "MARKET_CAP", "stock market size, % of GDP", "percent of GDP", &["EMU", "FRA", "ITA", "PRT", "GBR"]),
    indicator("FS.AST.PRVT.GD.ZS", "CREDIT", "private credit, % of GDP", "percent of GDP", &["CAN"]),
    indicator("NY.GDP.MKTP.CD", "GDP", "GDP in dollars", "US dollars", &[]),
    indicator("NY.GDP.MKTP.KD.ZG", "GROWTH", "GDP growth, yearly", "percent", &[]),
    indicator("NY.GDP.PCAP.CD", "GDP_HEAD", "GDP per person, dollars", "US dollars", &[]),
    indicator("FI.RES.TOTL.CD", "RESERVES", "reserves with gold, dollars", "US dollars", &["WLD"]),
    indicator("BN.CAB.XOKA.GD.ZS", "CURRENT_ACCOUNT", "current account, % of GDP", "percent of GDP", &["WLD", "EMU"]),
    indicator("NE.EXP.GNFS.ZS", "EXPORTS", "exports, % of GDP", "percent of GDP", &[]),
];

/// The Bank's code, ours and the name of each area.
const AREAS: &[(&str, &str, &str)] = &[
    ("WLD", "WORLD", "World"),
    ("USA", "US", "United States"),
    ("EMU", "EA", "Euro area"),
    ("ESP", "ES", "Spain"),
    ("DEU", "DE", "Germany"),
    ("FRA", "FR", "France"),
    ("ITA", "IT", "Italy"),
    ("PRT", "PT", "Portugal"),
    ("GBR", "GB", "United Kingdom"),
    ("CHE", "CH", "Switzerland"),
    ("JPN", "JP", "Japan"),
    ("CHN", "CN", "China"),
    ("IND", "IN", "India"),
    ("KOR", "KR", "South Korea"),
    ("BRA", "BR", "Brazil"),
    ("MEX", "MX", "Mexico"),
    ("CAN", "CA", "Canada"),
    ("AUS", "AU", "Australia"),
    ("TUR", "TR", "Turkey"),
];

/// One catalogue series.
#[derive(Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`WB:ES_MARKET_CAP`).
    pub id: String,
    pub name: String,
    area: &'static str,
    pub indicator: &'static Indicator,
}

pub static CATALOG: LazyLock<Vec<Series>> = LazyLock::new(|| {
    INDICATORS
        .iter()
        .flat_map(|i| {
            AREAS
                .iter()
                .filter(|(area, ..)| !i.without.contains(area))
                .map(move |(area, ours, place)| Series {
                    id: format!("WB:{ours}_{}", i.suffix),
                    name: format!("{place}, {}", i.name),
                    area,
                    indicator: i,
                })
        })
        .collect()
});

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

pub type Found = Vec<(&'static Series, Vec<Observation>)>;

/// Asks for one indicator, every area and year.
pub fn fetch(indicator: &'static Indicator) -> Result<Found> {
    let areas: Vec<&str> = AREAS.iter().map(|(area, ..)| *area).collect();
    let url = format!(
        "https://api.worldbank.org/v2/country/{}/indicator/{}?format=json&per_page=5000",
        areas.join(";"),
        indicator.code
    );
    let found = parse(indicator, &provider::get_json(&Shared, &url)?);
    if found.is_empty() {
        return Err(Error::Bad("The World Bank answered without any figures".into()));
    }
    Ok(found)
}

/// Reads a reply: a header, then one entry per area and year. A year
/// without a figure is null and stays a gap.
pub fn parse(indicator: &'static Indicator, v: &serde_json::Value) -> Found {
    let rows = v[1].as_array().map(Vec::as_slice).unwrap_or_default();
    CATALOG
        .iter()
        .filter(|s| s.indicator == indicator)
        .filter_map(|s| {
            let mut obs: Vec<Observation> = rows
                .iter()
                .filter(|r| r["countryiso3code"].as_str() == Some(s.area))
                .filter_map(|r| {
                    let year: i16 = r["date"].as_str()?.parse().ok()?;
                    Some(Observation {
                        date: format!("{year:04}-01-01"),
                        value: r["value"].as_f64()?,
                        published: None,
                    })
                })
                .collect();
            obs.sort_by(|a, b| a.date.cmp(&b.date));
            obs.dedup_by(|a, b| a.date == b.date);
            (!obs.is_empty()).then_some((s, obs))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_series_is_unique_and_what_has_no_figures_is_left_out() {
        let ids: std::collections::HashSet<&str> = CATALOG.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids.len(), CATALOG.len());
        assert_eq!(CATALOG.len(), INDICATORS.len() * AREAS.len() - 9);
        assert_eq!(
            series("WB:ES_MARKET_CAP").unwrap().name,
            "Spain, stock market size, % of GDP"
        );
        assert!(series("WB:FR_MARKET_CAP").is_none(), "it stopped in 2018");
        let known = |a: &str| AREAS.iter().any(|(area, ..)| *area == a);
        assert!(INDICATORS.iter().all(|i| i.without.iter().all(|a| known(a))));
    }

    #[test]
    fn reads_years_in_order_and_keeps_the_gaps() {
        let row = |area: &str, year: &str, value: serde_json::Value| serde_json::json!({"countryiso3code": area, "date": year, "value": value});
        let v = serde_json::json!([{"page": 1}, [
            row("ESP", "2025", 67.95.into()),
            row("ESP", "2024", serde_json::Value::Null),
            row("ESP", "2023", 43.0.into()),
            row("FRA", "2018", 85.0.into()),
        ]]);
        let got = parse(&INDICATORS[0], &v);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.id, "WB:ES_MARKET_CAP");
        let dates: Vec<&str> = got[0].1.iter().map(|o| o.date.as_str()).collect();
        assert_eq!(dates, ["2023-01-01", "2025-01-01"]);
        let refused = serde_json::json!([{"message": [{"id": "120"}]}]);
        assert!(parse(&INDICATORS[0], &refused).is_empty());
    }
}
