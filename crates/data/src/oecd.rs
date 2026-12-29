//! The OECD's monthly gauges of where each economy is heading, no key
//! (endpoint and figures checked 2026-12-29): the composite leading
//! indicator (CLI) and the harmonised business and consumer confidence.
//! 100 is the long-run trend in all three; the CLI is built to turn some
//! months before the economy does.
//!
//! One request brings every series whole, because each month the OECD
//! revises the whole history.
//!
//! Privacy: the OECD sees the user's IP and the series asked for.
//! Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};

pub const SOURCE: &str = "OECD";
pub const LICENCE: &str = "Free to use citing the OECD (CC BY 4.0). Source: OECD, Composite leading indicators.";
pub const CATEGORY: &str = "World · OECD cycle";
pub const FREQUENCY: &str = "monthly";
pub const UNITS: &str = "index, 100 = long-run trend";

/// One catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`OECD:US_CLI`).
    pub id: &'static str,
    /// The OECD's area and measure.
    pub area: &'static str,
    pub measure: &'static str,
    pub name: &'static str,
}

const fn cli(id: &'static str, area: &'static str, name: &'static str) -> Series {
    Series {
        id,
        area,
        measure: "LI",
        name,
    }
}

const fn business(id: &'static str, area: &'static str, name: &'static str) -> Series {
    Series {
        id,
        area,
        measure: "BCICP",
        name,
    }
}

const fn consumer(id: &'static str, area: &'static str, name: &'static str) -> Series {
    Series {
        id,
        area,
        measure: "CCICP",
        name,
    }
}

#[rustfmt::skip]
pub const CATALOG: &[Series] = &[
    cli("OECD:G20_CLI", "G20", "G20 leading indicator (CLI)"),
    cli("OECD:G7_CLI", "G7", "G7 leading indicator (CLI)"),
    cli("OECD:EU4_CLI", "G4E", "Big four of Europe, leading indicator (CLI)"),
    cli("OECD:ASIA5_CLI", "A5M", "Big five of Asia, leading indicator (CLI)"),
    cli("OECD:US_CLI", "USA", "United States leading indicator (CLI)"),
    cli("OECD:CN_CLI", "CHN", "China leading indicator (CLI)"),
    cli("OECD:JP_CLI", "JPN", "Japan leading indicator (CLI)"),
    cli("OECD:DE_CLI", "DEU", "Germany leading indicator (CLI)"),
    cli("OECD:FR_CLI", "FRA", "France leading indicator (CLI)"),
    cli("OECD:IT_CLI", "ITA", "Italy leading indicator (CLI)"),
    cli("OECD:ES_CLI", "ESP", "Spain leading indicator (CLI)"),
    cli("OECD:GB_CLI", "GBR", "United Kingdom leading indicator (CLI)"),
    cli("OECD:CA_CLI", "CAN", "Canada leading indicator (CLI)"),
    cli("OECD:AU_CLI", "AUS", "Australia leading indicator (CLI)"),
    cli("OECD:KR_CLI", "KOR", "South Korea leading indicator (CLI)"),
    cli("OECD:IN_CLI", "IND", "India leading indicator (CLI)"),
    cli("OECD:ID_CLI", "IDN", "Indonesia leading indicator (CLI)"),
    cli("OECD:BR_CLI", "BRA", "Brazil leading indicator (CLI)"),
    cli("OECD:MX_CLI", "MEX", "Mexico leading indicator (CLI)"),
    cli("OECD:TR_CLI", "TUR", "Turkey leading indicator (CLI)"),
    cli("OECD:ZA_CLI", "ZAF", "South Africa leading indicator (CLI)"),
    business("OECD:G7_BCI", "G7", "G7 business confidence"),
    business("OECD:US_BCI", "USA", "United States business confidence"),
    business("OECD:EA_BCI", "EA20", "Euro area business confidence"),
    business("OECD:DE_BCI", "DEU", "Germany business confidence"),
    business("OECD:FR_BCI", "FRA", "France business confidence"),
    business("OECD:IT_BCI", "ITA", "Italy business confidence"),
    business("OECD:ES_BCI", "ESP", "Spain business confidence"),
    business("OECD:PT_BCI", "PRT", "Portugal business confidence"),
    business("OECD:GB_BCI", "GBR", "United Kingdom business confidence"),
    business("OECD:JP_BCI", "JPN", "Japan business confidence"),
    business("OECD:CN_BCI", "CHN", "China business confidence"),
    consumer("OECD:G7_CCI", "G7", "G7 consumer confidence"),
    consumer("OECD:US_CCI", "USA", "United States consumer confidence"),
    consumer("OECD:EA_CCI", "EA20", "Euro area consumer confidence"),
    consumer("OECD:DE_CCI", "DEU", "Germany consumer confidence"),
    consumer("OECD:FR_CCI", "FRA", "France consumer confidence"),
    consumer("OECD:IT_CCI", "ITA", "Italy consumer confidence"),
    consumer("OECD:ES_CCI", "ESP", "Spain consumer confidence"),
    consumer("OECD:PT_CCI", "PRT", "Portugal consumer confidence"),
    consumer("OECD:GB_CCI", "GBR", "United Kingdom consumer confidence"),
    consumer("OECD:JP_CCI", "JPN", "Japan consumer confidence"),
    consumer("OECD:CN_CCI", "CHN", "China consumer confidence"),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// The address that asks for every series from a month (`YYYY-MM`) on.
pub fn url(from: &str) -> String {
    let mut areas: Vec<&str> = CATALOG.iter().map(|s| s.area).collect();
    areas.sort_unstable();
    areas.dedup();
    format!(
        "https://sdmx.oecd.org/public/rest/data/OECD.SDD.STES,DSD_STES@DF_CLI,/{}.M.LI+BCICP+CCICP...AA...H?startPeriod={from}&dimensionAtObservation=AllDimensions&format=csvfile",
        areas.join("+")
    )
}

pub type Found = Vec<(&'static Series, Vec<Observation>)>;

/// Asks for every series from a month (`YYYY-MM`) on.
pub fn fetch(from: &str) -> Result<Found> {
    let found = parse(&provider::get_text(&Shared, &url(from))?);
    if found.is_empty() {
        return Err(Error::Bad("The OECD answered without any figures".into()));
    }
    Ok(found)
}

/// Reads the OECD's table, one figure per line in no particular order.
/// No cell of this layout has a comma inside. Columns go by name.
pub fn parse(text: &str) -> Found {
    let mut lines = text.lines().map(str::trim);
    let heads: Vec<&str> = lines.next().unwrap_or_default().split(',').collect();
    let at = |name: &str| heads.iter().position(|h| *h == name);
    let (Some(area), Some(measure), Some(period), Some(value)) =
        (at("REF_AREA"), at("MEASURE"), at("TIME_PERIOD"), at("OBS_VALUE"))
    else {
        return Vec::new();
    };
    let mut by: std::collections::HashMap<(&str, &str), Vec<Observation>> = Default::default();
    for line in lines {
        let cells: Vec<&str> = line.split(',').collect();
        let cell = |i: usize| cells.get(i).copied().unwrap_or_default();
        let date = format!("{}-01", cell(period));
        let Ok(v) = cell(value).parse::<f64>() else {
            continue;
        };
        if !v.is_finite() || date.parse::<jiff::civil::Date>().is_err() {
            continue;
        }
        by.entry((cell(area), cell(measure))).or_default().push(Observation {
            date,
            value: v,
            published: None,
        });
    }
    CATALOG
        .iter()
        .filter_map(|s| {
            let mut obs = by.remove(&(s.area, s.measure))?;
            obs.sort_by(|a, b| a.date.cmp(&b.date));
            obs.dedup_by(|a, b| a.date == b.date);
            Some((s, obs))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_series_is_unique_and_named_for_what_it_measures() {
        let mut seen = std::collections::HashSet::new();
        for s in CATALOG {
            assert!(seen.insert(s.id.to_string()), "{} twice", s.id);
            assert!(seen.insert(format!("{} {}", s.area, s.measure)), "{} twice", s.id);
            let end = match s.measure {
                "LI" => "_CLI",
                "BCICP" => "_BCI",
                _ => "_CCI",
            };
            assert!(s.id.starts_with("OECD:") && s.id.ends_with(end), "{}", s.id);
        }
    }

    #[test]
    fn one_request_asks_for_each_area_once() {
        let u = url("1960-01");
        assert_eq!(u.matches("ESP").count(), 1, "{u}");
        assert!(u.contains(".M.LI+BCICP+CCICP...AA...H?startPeriod=1960-01&"), "{u}");
    }

    #[test]
    fn reads_the_table_whatever_its_order() {
        let text = "DATAFLOW,REF_AREA,FREQ,MEASURE,TIME_PERIOD,OBS_VALUE,OBS_STATUS\r\n\
                    X,ESP,M,LI,2026-11,99.37,A\r\n\
                    X,ESP,M,LI,2026-10,99.4,A\r\n\
                    X,ESP,M,CCICP,2026-11,,M\r\n\
                    X,HUN,M,BCICP,2026-11,99.5,A\r\n";
        let got = parse(text);
        assert_eq!(got.len(), 1, "a blank and a country not asked for are left out");
        assert_eq!(got[0].0.id, "OECD:ES_CLI");
        let dates: Vec<&str> = got[0].1.iter().map(|o| o.date.as_str()).collect();
        assert_eq!(dates, ["2026-10-01", "2026-11-01"]);
        assert!(parse("Not enough key values in query").is_empty());
    }
}
