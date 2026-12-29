//! Stock-market factors from Kenneth French's data library, no key
//! (files, terms and figures checked 2026-12-29): how the whole market
//! did, and how small, cheap, profitable, frugal and rising companies
//! did against their opposites. United States since 1963 (momentum
//! since 1927) and Europe since 1990, monthly, some five weeks late.
//!
//! The files give each month's return. Here they are compounded into
//! an index that starts at 100, so a chart shows the whole road and
//! its yearly change is the factor's return over twelve months.
//!
//! Terms: free for one's own statistics and charts; the data can't be
//! passed on in any form, nor inside a program. So the app carries
//! none of it (tests are made up), each user's copy downloads its own,
//! and exports leave it out.
//!
//! Privacy: Dartmouth College sees the user's IP. Nothing else leaves
//! the computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};
use std::io::Read;

pub const SOURCE: &str = "Kenneth R. French";
pub const LICENCE: &str = "For your own charts and statistics only; can't be shared or exported. Copyright Eugene F. Fama and Kenneth R. French.";
pub const CATEGORY: &str = "Stocks · Factors";
pub const FREQUENCY: &str = "monthly";
pub const UNITS: &str = "index, starts at 100";
pub const NOTE: &str = "Compounded on this computer from the monthly returns.";

/// One downloaded file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    Us,
    UsMomentum,
    Europe,
    EuropeMomentum,
}

impl File {
    pub const ALL: [File; 4] = [File::Us, File::UsMomentum, File::Europe, File::EuropeMomentum];

    pub fn url(self) -> String {
        let name = match self {
            File::Us => "F-F_Research_Data_5_Factors_2x3",
            File::UsMomentum => "F-F_Momentum_Factor",
            File::Europe => "Europe_5_Factors",
            File::EuropeMomentum => "Europe_Mom_Factor",
        };
        format!("https://mba.tuck.dartmouth.edu/pages/faculty/ken.french/ftp/{name}_CSV.zip")
    }
}

/// One catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`FF:US_VALUE`).
    pub id: &'static str,
    pub file: File,
    /// The file's column.
    column: &'static str,
    pub name: &'static str,
}

const fn factor(id: &'static str, file: File, column: &'static str, name: &'static str) -> Series {
    Series { id, file, column, name }
}

#[rustfmt::skip]
pub const CATALOG: &[Series] = &[
    factor("FF:US_MARKET", File::Us, "Mkt-RF", "US stocks over Treasury bills"),
    factor("FF:US_SIZE", File::Us, "SMB", "US factor: small companies against large"),
    factor("FF:US_VALUE", File::Us, "HML", "US factor: cheap companies against expensive"),
    factor("FF:US_PROFIT", File::Us, "RMW", "US factor: most profitable companies against least"),
    factor("FF:US_INVEST", File::Us, "CMA", "US factor: companies that invest little against much"),
    factor("FF:US_MOMENTUM", File::UsMomentum, "Mom", "US factor: past winners against past losers"),
    factor("FF:EU_MARKET", File::Europe, "Mkt-RF", "European stocks over Treasury bills, in dollars"),
    factor("FF:EU_SIZE", File::Europe, "SMB", "Europe factor: small companies against large"),
    factor("FF:EU_VALUE", File::Europe, "HML", "Europe factor: cheap companies against expensive"),
    factor("FF:EU_PROFIT", File::Europe, "RMW", "Europe factor: most profitable companies against least"),
    factor("FF:EU_INVEST", File::Europe, "CMA", "Europe factor: companies that invest little against much"),
    factor("FF:EU_MOMENTUM", File::EuropeMomentum, "WML", "Europe factor: past winners against past losers"),
];

pub type Found = Vec<(&'static Series, Vec<Observation>)>;

/// Downloads one file and reads its factors.
pub fn fetch(file: File) -> Result<Found> {
    let bad = |e: String| Error::Bad(format!("Kenneth French's file: {e}"));
    let bytes = provider::get_bytes(&Shared, &file.url())?.ok_or_else(|| bad("not found".into()))?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| bad(e.to_string()))?;
    let entry = zip.by_index(0).map_err(|e| bad(e.to_string()))?;
    let mut raw = Vec::new();
    // They unpack to well under 1 MB.
    entry
        .take(32 * 1024 * 1024)
        .read_to_end(&mut raw)
        .map_err(|e| bad(e.to_string()))?;
    let found = parse(file, &String::from_utf8_lossy(&raw));
    if found.is_empty() {
        return Err(bad("no figures in it".into()));
    }
    Ok(found)
}

/// Reads a file: some lines of text, a heading that starts with a
/// comma, a line per month (`202610, -1.37, …`, in percent) and, after a
/// blank, the same by year, which isn't read. -99.99 is a missing month.
pub fn parse(file: File, text: &str) -> Found {
    let mut lines = text.lines().map(str::trim).skip_while(|l| !l.starts_with(','));
    let heads: Vec<&str> = lines.next().unwrap_or_default().split(',').map(str::trim).collect();
    let rows: Vec<(String, Vec<&str>)> = lines
        .map_while(|l| {
            let cells: Vec<&str> = l.split(',').map(str::trim).collect();
            let (year, month) = cells[0].split_at_checked(4)?;
            let date = format!("{year}-{month}-01");
            date.parse::<jiff::civil::Date>().ok()?;
            Some((date, cells))
        })
        .collect();
    CATALOG
        .iter()
        .filter(|s| s.file == file)
        .filter_map(|s| {
            let at = heads.iter().position(|h| *h == s.column)?;
            let months = rows.iter().filter_map(|(date, cells)| {
                let percent: f64 = cells.get(at)?.parse().ok()?;
                (percent > -99.0).then_some((date, percent))
            });
            let mut level = 100.0;
            let obs: Vec<Observation> = months
                .map(|(date, percent)| {
                    level *= 1.0 + percent / 100.0;
                    Observation {
                        date: date.clone(),
                        value: level,
                        published: None,
                    }
                })
                .collect();
            (!obs.is_empty()).then_some((s, obs))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_series_is_unique_and_every_file_is_used() {
        let ids: std::collections::HashSet<&str> = CATALOG.iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), CATALOG.len());
        for file in File::ALL {
            assert!(CATALOG.iter().any(|s| s.file == file), "{file:?}");
        }
    }

    // Made-up figures: the real ones can't be passed on.
    #[test]
    fn compounds_the_months_and_stops_before_the_years() {
        let text = "Some words, with a comma.\r\n\r\n,Mkt-RF,SMB,HML,RMW,CMA,RF\r\n\
                    200001,   10.00,   -5.00, -99.99, 1.00, 1.00, 0.10\r\n\
                    200002   ,-10.00   ,0.00, 2.00, 1.00, 1.00, 0.10\r\n\r\n\
                    Annual Factors: January-December \r\n,Mkt-RF,SMB,HML,RMW,CMA,RF\r\n\
                    2000, 50.00, 50.00, 50.00, 50.00, 50.00, 1.00\r\n";
        let got = parse(File::Us, text);
        assert_eq!(got.len(), 5);
        let of = |id: &str| -> Vec<(&str, f64)> {
            let (_, obs) = got.iter().find(|(s, _)| s.id == id).unwrap();
            obs.iter()
                .map(|o| (o.date.as_str(), (o.value * 100.0).round() / 100.0))
                .collect()
        };
        assert_eq!(of("FF:US_MARKET"), [("2000-01-01", 110.0), ("2000-02-01", 99.0)]);
        assert_eq!(of("FF:US_SIZE"), [("2000-01-01", 95.0), ("2000-02-01", 95.0)]);
        assert_eq!(of("FF:US_VALUE"), [("2000-02-01", 102.0)], "a missing month is a gap");
        assert!(parse(File::Us, "<html>not here</html>").is_empty());
    }
}
