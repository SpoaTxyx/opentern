//! Stress and risk gauges from their authors' own files, no key
//! (files, terms and figures checked 2026-12-29):
//!
//! - `OFR:FSI`: the Office of Financial Research's Financial Stress
//!   Index, daily since 2000, with what each market and region adds.
//!   Zero is average stress. A US government work.
//! - `GPR:`: the Caldara and Iacoviello Geopolitical Risk index, the
//!   share of newspaper articles on geopolitical tensions, daily and
//!   monthly since 1985. CC BY.
//! - `EPU:`: the Economic Policy Uncertainty indices of Baker, Bloom
//!   and Davis and the authors who follow their method, monthly by
//!   country and daily for the United States. CC BY 4.0.
//!
//! Each source keeps one file with the whole history, revised in
//! place, so an update replaces what is stored.
//!
//! Privacy: the publishers see the user's IP. Nothing else leaves the
//! computer.

use std::collections::HashMap;
use std::io::Cursor;

use calamine::{Data, Reader};

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};

/// One published file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    Stress,
    GeoDaily,
    GeoMonthly,
    PolicyDaily,
    PolicyMonthly,
}

impl File {
    pub const ALL: [File; 5] = [
        File::Stress,
        File::GeoDaily,
        File::GeoMonthly,
        File::PolicyDaily,
        File::PolicyMonthly,
    ];

    pub fn url(self) -> &'static str {
        match self {
            File::Stress => "https://www.financialresearch.gov/financial-stress-index/data/fsi.csv",
            File::GeoDaily => "https://www.matteoiacoviello.com/gpr_files/data_gpr_daily_recent.xls",
            File::GeoMonthly => "https://www.matteoiacoviello.com/gpr_files/data_gpr_export.xls",
            File::PolicyDaily => "https://www.policyuncertainty.com/media/All_Daily_Policy_Data.csv",
            File::PolicyMonthly => "https://www.policyuncertainty.com/media/All_Country_Data.xlsx",
        }
    }

    /// The catalogue and sync id of its publisher.
    pub fn source_id(self) -> &'static str {
        match self {
            File::Stress => "ofr",
            File::GeoDaily | File::GeoMonthly => "gpr",
            File::PolicyDaily | File::PolicyMonthly => "epu",
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            File::Stress => "OFR Financial Stress Index",
            File::GeoDaily | File::GeoMonthly => "Geopolitical Risk Index (Caldara and Iacoviello)",
            File::PolicyDaily | File::PolicyMonthly => "Economic Policy Uncertainty",
        }
    }

    pub fn licence(self) -> &'static str {
        match self {
            File::Stress => {
                "US government work, free to use citing the source. Source: Office of Financial Research, OFR Financial Stress Index."
            }
            File::GeoDaily | File::GeoMonthly => {
                "CC BY, free to use with attribution. Source: Dario Caldara and Matteo Iacoviello, Geopolitical Risk Index, matteoiacoviello.com/gpr.htm."
            }
            File::PolicyDaily | File::PolicyMonthly => {
                "CC BY 4.0, free to use with attribution. Source: Economic Policy Uncertainty, Baker, Bloom and Davis and country authors, PolicyUncertainty.com."
            }
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            File::Stress => "Markets · Financial stress (OFR)",
            File::GeoDaily | File::GeoMonthly => "World · Geopolitical risk",
            File::PolicyDaily | File::PolicyMonthly => "World · Economic policy uncertainty",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            File::Stress => {
                "Zero is average stress and above it is more than usual. The parts by market add up to the index; the ones by region show where the stress comes from."
            }
            File::GeoDaily | File::GeoMonthly => {
                "Counts newspaper articles on geopolitical tensions, so it measures press attention, not a probability of conflict. Past figures can be revised."
            }
            File::PolicyDaily | File::PolicyMonthly => {
                "Counts newspaper articles on economic policy uncertainty. Each country has its own newspapers and base, so levels do not compare across countries. Past figures can be revised."
            }
        }
    }

    pub fn frequency(self) -> &'static str {
        match self {
            File::Stress | File::GeoDaily | File::PolicyDaily => "daily",
            File::GeoMonthly | File::PolicyMonthly => "monthly",
        }
    }

    /// How long a stored copy is good for, in hours.
    pub fn stale_hours(self) -> i64 {
        if self.frequency() == "daily" { 12 } else { 72 }
    }
}

/// One catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`OFR:FSI`).
    pub id: &'static str,
    pub file: File,
    /// The column's heading in the file.
    pub column: &'static str,
    pub name: &'static str,
}

impl Series {
    pub fn units(&self) -> &'static str {
        match self.file {
            File::Stress => "index, 0 = average stress",
            File::GeoMonthly if self.column.starts_with("GPRC_") => "percent of articles",
            File::GeoDaily | File::GeoMonthly => "index, 1985-2019 = 100",
            File::PolicyDaily | File::PolicyMonthly => "index",
        }
    }
}

const fn make(id: &'static str, file: File, column: &'static str, name: &'static str) -> Series {
    Series { id, file, column, name }
}

#[rustfmt::skip]
pub const CATALOG: &[Series] = &[
    make("OFR:FSI", File::Stress, "OFR FSI", "Financial Stress Index (OFR)"),
    make("OFR:FSI_CREDIT", File::Stress, "Credit", "Financial stress, credit part (OFR)"),
    make("OFR:FSI_EQUITY", File::Stress, "Equity valuation", "Financial stress, equity valuation part (OFR)"),
    make("OFR:FSI_SAFE", File::Stress, "Safe assets", "Financial stress, safe assets part (OFR)"),
    make("OFR:FSI_FUNDING", File::Stress, "Funding", "Financial stress, funding part (OFR)"),
    make("OFR:FSI_VOL", File::Stress, "Volatility", "Financial stress, volatility part (OFR)"),
    make("OFR:FSI_US", File::Stress, "United States", "Financial stress, United States part (OFR)"),
    make("OFR:FSI_AE", File::Stress, "Other advanced economies", "Financial stress, other advanced economies part (OFR)"),
    make("OFR:FSI_EM", File::Stress, "Emerging markets", "Financial stress, emerging markets part (OFR)"),
    make("GPR:DAILY", File::GeoDaily, "GPRD", "Geopolitical risk, daily"),
    make("GPR:DAILY_30D", File::GeoDaily, "GPRD_MA30", "Geopolitical risk, 30-day average"),
    make("GPR:INDEX", File::GeoMonthly, "GPR", "Geopolitical risk, monthly"),
    make("GPR:THREATS", File::GeoMonthly, "GPRT", "Geopolitical threats, monthly"),
    make("GPR:ACTS", File::GeoMonthly, "GPRA", "Geopolitical acts, monthly"),
    make("GPR:US", File::GeoMonthly, "GPRC_USA", "Geopolitical risk, United States"),
    make("GPR:ES", File::GeoMonthly, "GPRC_ESP", "Geopolitical risk, Spain"),
    make("GPR:DE", File::GeoMonthly, "GPRC_DEU", "Geopolitical risk, Germany"),
    make("GPR:FR", File::GeoMonthly, "GPRC_FRA", "Geopolitical risk, France"),
    make("GPR:IT", File::GeoMonthly, "GPRC_ITA", "Geopolitical risk, Italy"),
    make("GPR:GB", File::GeoMonthly, "GPRC_GBR", "Geopolitical risk, United Kingdom"),
    make("GPR:PL", File::GeoMonthly, "GPRC_POL", "Geopolitical risk, Poland"),
    make("GPR:RU", File::GeoMonthly, "GPRC_RUS", "Geopolitical risk, Russia"),
    make("GPR:UA", File::GeoMonthly, "GPRC_UKR", "Geopolitical risk, Ukraine"),
    make("GPR:TR", File::GeoMonthly, "GPRC_TUR", "Geopolitical risk, Turkey"),
    make("GPR:IL", File::GeoMonthly, "GPRC_ISR", "Geopolitical risk, Israel"),
    make("GPR:SA", File::GeoMonthly, "GPRC_SAU", "Geopolitical risk, Saudi Arabia"),
    make("GPR:CN", File::GeoMonthly, "GPRC_CHN", "Geopolitical risk, China"),
    make("GPR:TW", File::GeoMonthly, "GPRC_TWN", "Geopolitical risk, Taiwan"),
    make("GPR:JP", File::GeoMonthly, "GPRC_JPN", "Geopolitical risk, Japan"),
    make("GPR:KR", File::GeoMonthly, "GPRC_KOR", "Geopolitical risk, South Korea"),
    make("GPR:IN", File::GeoMonthly, "GPRC_IND", "Geopolitical risk, India"),
    make("GPR:CA", File::GeoMonthly, "GPRC_CAN", "Geopolitical risk, Canada"),
    make("GPR:MX", File::GeoMonthly, "GPRC_MEX", "Geopolitical risk, Mexico"),
    make("GPR:BR", File::GeoMonthly, "GPRC_BRA", "Geopolitical risk, Brazil"),
    make("GPR:VE", File::GeoMonthly, "GPRC_VEN", "Geopolitical risk, Venezuela"),
    make("EPU:US_DAILY", File::PolicyDaily, "daily_policy_index", "Economic policy uncertainty, United States, daily"),
    make("EPU:GLOBAL", File::PolicyMonthly, "GEPU_current", "Economic policy uncertainty, global"),
    make("EPU:US", File::PolicyMonthly, "US", "Economic policy uncertainty, United States"),
    make("EPU:ES", File::PolicyMonthly, "Spain", "Economic policy uncertainty, Spain"),
    make("EPU:DE", File::PolicyMonthly, "Germany", "Economic policy uncertainty, Germany"),
    make("EPU:FR", File::PolicyMonthly, "France", "Economic policy uncertainty, France"),
    make("EPU:IT", File::PolicyMonthly, "Italy", "Economic policy uncertainty, Italy"),
    make("EPU:GB", File::PolicyMonthly, "UK", "Economic policy uncertainty, United Kingdom"),
    make("EPU:IE", File::PolicyMonthly, "Ireland", "Economic policy uncertainty, Ireland"),
    make("EPU:GR", File::PolicyMonthly, "Greece", "Economic policy uncertainty, Greece"),
    make("EPU:RU", File::PolicyMonthly, "Russia", "Economic policy uncertainty, Russia"),
    make("EPU:CN", File::PolicyMonthly, "China", "Economic policy uncertainty, China"),
    make("EPU:JP", File::PolicyMonthly, "Japan", "Economic policy uncertainty, Japan"),
    make("EPU:KR", File::PolicyMonthly, "Korea", "Economic policy uncertainty, South Korea"),
    make("EPU:IN", File::PolicyMonthly, "India", "Economic policy uncertainty, India"),
    make("EPU:SG", File::PolicyMonthly, "Singapore", "Economic policy uncertainty, Singapore"),
    make("EPU:PK", File::PolicyMonthly, "Pakistan", "Economic policy uncertainty, Pakistan"),
    make("EPU:AU", File::PolicyMonthly, "Australia", "Economic policy uncertainty, Australia"),
    make("EPU:CA", File::PolicyMonthly, "Canada", "Economic policy uncertainty, Canada"),
    make("EPU:MX", File::PolicyMonthly, "Mexico", "Economic policy uncertainty, Mexico"),
    make("EPU:BR", File::PolicyMonthly, "Brazil", "Economic policy uncertainty, Brazil"),
    make("EPU:CL", File::PolicyMonthly, "Chile", "Economic policy uncertainty, Chile"),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// The series that come from one source.
pub fn ids(source: &'static str) -> impl Iterator<Item = &'static str> {
    CATALOG
        .iter()
        .filter(move |s| s.file.source_id() == source)
        .map(|s| s.id)
}

/// Downloads a file and reads its catalogue series.
pub fn fetch(file: File) -> Result<Vec<(&'static Series, Vec<Observation>)>> {
    let bytes = provider::get_bytes(&Shared, file.url())?
        .ok_or_else(|| Error::Bad(format!("{} is not at its address any more", file.source())))?;
    parse(file, &bytes)
}

/// Reads a file. Columns go by their heading, never their position;
/// a missing figure is skipped, and a series the file no longer
/// carries is left out.
pub fn parse(file: File, bytes: &[u8]) -> Result<Vec<(&'static Series, Vec<Observation>)>> {
    // The spreadsheet reader is the one part that meets a foreign
    // binary format: should it trip on a broken file, that's an error
    // to report like any other.
    let rows = std::panic::catch_unwind(|| match file {
        File::Stress | File::PolicyDaily => Ok(csv(bytes)),
        File::GeoDaily | File::GeoMonthly => sheet(calamine::Xls::new(Cursor::new(bytes))),
        File::PolicyMonthly => sheet(calamine::Xlsx::new(Cursor::new(bytes))),
    })
    .unwrap_or_else(|_| Err("the file is damaged".into()))
    .map_err(|e| Error::Bad(format!("{}: {e}", file.source())))?;
    let mut rows = rows.into_iter();
    let heads: HashMap<String, usize> = rows
        .next()
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .filter_map(|(i, c)| match c {
            Data::String(s) => Some((s.trim().to_string(), i)),
            _ => None,
        })
        .collect();
    let wanted: Vec<(&Series, usize)> = CATALOG
        .iter()
        .filter(|s| s.file == file)
        .filter_map(|s| Some((s, *heads.get(s.column)?)))
        .collect();
    let mut found: Vec<(&'static Series, Vec<Observation>)> = wanted.iter().map(|(s, _)| (*s, Vec::new())).collect();
    for row in rows {
        let Some(date) = date(file, &heads, &row) else {
            continue;
        };
        for ((_, at), (_, obs)) in wanted.iter().zip(&mut found) {
            let Some(value) = row.get(*at).and_then(number) else {
                continue;
            };
            obs.push(Observation {
                date: date.clone(),
                value,
                published: None,
            });
        }
    }
    found.retain(|(_, obs)| !obs.is_empty());
    if found.is_empty() {
        return Err(Error::Bad(format!("{} answered without any figures", file.source())));
    }
    for (_, obs) in &mut found {
        obs.sort_by(|a, b| a.date.cmp(&b.date));
        obs.dedup_by(|a, b| a.date == b.date);
    }
    Ok(found)
}

fn csv(bytes: &[u8]) -> Vec<Vec<Data>> {
    String::from_utf8_lossy(bytes)
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|l| l.split(',').map(|c| Data::String(c.trim().to_string())).collect())
        .collect()
}

/// The first sheet's cells, headings first.
fn sheet<R: Reader<Cursor<B>, Error: std::fmt::Display>, B: AsRef<[u8]>>(
    book: std::result::Result<R, R::Error>,
) -> std::result::Result<Vec<Vec<Data>>, String> {
    let mut book = book.map_err(|e| e.to_string())?;
    let range = book.worksheet_range_at(0).ok_or("the file has no sheets")?;
    let range = range.map_err(|e| e.to_string())?;
    Ok(range.rows().map(<[Data]>::to_vec).collect())
}

fn number(cell: &Data) -> Option<f64> {
    match cell {
        Data::Float(n) => Some(*n),
        Data::Int(n) => Some(*n as f64),
        Data::DateTime(d) => Some(d.as_f64()),
        Data::String(s) => s.parse().ok(),
        _ => None,
    }
    .filter(|n: &f64| n.is_finite())
}

/// A row's date, `YYYY-MM-DD`; none for the notes under the table.
fn date(file: File, heads: &HashMap<String, usize>, row: &[Data]) -> Option<String> {
    let cell = |head: &str| row.get(*heads.get(head)?);
    let whole = |head: &str| cell(head).and_then(number).map(|n| n as i64);
    let (y, m, d) = match file {
        File::Stress => {
            let Data::String(s) = cell("Date")? else {
                return None;
            };
            let day: jiff::civil::Date = s.parse().ok()?;
            return Some(day.to_string());
        }
        File::GeoDaily => {
            let day = whole("DAY")?;
            (day / 10_000, day / 100 % 100, day % 100)
        }
        File::GeoMonthly => {
            // Days since Excel's epoch; 25,569 is 1970-01-01.
            let ms = (whole("month")? - 25_569).checked_mul(86_400_000)?;
            let day = jiff::Timestamp::from_millisecond(ms).ok()?;
            return Some(
                day.to_zoned(jiff::tz::TimeZone::UTC)
                    .date()
                    .first_of_month()
                    .to_string(),
            );
        }
        File::PolicyDaily => (whole("year")?, whole("month")?, whole("day")?),
        File::PolicyMonthly => (whole("Year")?, whole("Month")?, 1),
    };
    jiff::civil::Date::new(y.try_into().ok()?, m.try_into().ok()?, d.try_into().ok()?)
        .ok()
        .map(|d| d.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_series_is_complete_and_unique() {
        let mut seen = std::collections::HashSet::new();
        for s in CATALOG {
            assert!(seen.insert(s.id), "{} twice", s.id);
            let prefix = s.id.split(':').next().unwrap().to_lowercase();
            assert_eq!(prefix, s.file.source_id(), "{}", s.id);
            assert!(s.file.licence().contains("Source: "), "{}", s.id);
        }
        for file in File::ALL {
            assert!(CATALOG.iter().any(|s| s.file == file), "{file:?}");
        }
    }

    #[test]
    fn reads_the_stress_index_with_its_parts() {
        let text =
            "\u{feff}Date,OFR FSI,Credit,Equity valuation\r\n2026-12-23,-1.5,-0.2,\r\n2026-12-24,-1.612,-0.3,-0.1\r\n";
        let got = parse(File::Stress, text.as_bytes()).unwrap();
        assert_eq!(got.len(), 3, "only the columns the file has");
        assert_eq!(got[0].0.id, "OFR:FSI");
        assert_eq!((got[0].1[1].date.as_str(), got[0].1[1].value), ("2026-12-24", -1.612));
        assert_eq!(got[2].1.len(), 1, "a blank is skipped, not read as zero");
    }

    #[test]
    fn reads_the_daily_uncertainty_index_and_skips_impossible_days() {
        let text = "day,month,year,daily_policy_index\n28,12,2026,310.5\n31,2,2026,99\n1,1,1985,103.83\n";
        let got = parse(File::PolicyDaily, text.as_bytes()).unwrap();
        let dates: Vec<_> = got[0].1.iter().map(|o| o.date.as_str()).collect();
        assert_eq!(dates, ["1985-01-01", "2026-12-28"]);
    }

    #[test]
    fn spreadsheet_dates_follow_each_file() {
        let heads = |names: &[&str]| -> HashMap<String, usize> {
            names.iter().enumerate().map(|(i, n)| (n.to_string(), i)).collect()
        };
        let f = |n: f64| Data::Float(n);
        let day = |file, h: &[&str], row: &[Data]| date(file, &heads(h), row);
        assert_eq!(
            day(File::GeoDaily, &["DAY"], &[f(20_261_228.0)]).as_deref(),
            Some("2026-12-28")
        );
        assert_eq!(
            day(File::GeoMonthly, &["month"], &[f(46_327.0)]).as_deref(),
            Some("2026-11-01")
        );
        let ym = ["Year", "Month"];
        assert_eq!(
            day(File::PolicyMonthly, &ym, &[f(2026.0), f(11.0)]).as_deref(),
            Some("2026-11-01")
        );
        let note = [Data::String("If you use the indices, please cite".into()), Data::Empty];
        assert_eq!(day(File::PolicyMonthly, &ym, &note), None);
    }

    #[test]
    fn a_broken_file_is_an_error() {
        for file in File::ALL {
            assert!(parse(file, b"<html>Service unavailable</html>").is_err(), "{file:?}");
        }
    }
}
