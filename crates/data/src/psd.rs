//! World harvests from the US Department of Agriculture, no key (files
//! and figures checked 2026-12-29): how much of each crop is grown, used
//! and left over, for the world and the United States, by marketing
//! year since 1960. It's the database behind its monthly WASDE report,
//! and the running year is a forecast that changes with each one.
//!
//! The files list countries, not the world, so the world is their sum.
//! Stocks to use is what's left at the end of the year as a percent of
//! a year's use (plus exports, for a single country): the figure crop
//! prices react to.
//!
//! Terms: public domain, naming the U.S. Department of Agriculture.
//!
//! Privacy: the department sees the user's IP. Nothing else leaves the
//! computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read};
use std::sync::LazyLock;

pub const SOURCE: &str = "U.S. Department of Agriculture";
pub const LICENCE: &str = "Public domain, naming the source. Source: U.S. Department of Agriculture, PSD Online.";
pub const CATEGORY: &str = "World · Harvests";
pub const FREQUENCY: &str = "annual";
pub const NOTE: &str = "By marketing year, dated on the year it starts; the running one is a forecast.";

/// One downloaded file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    Grains,
    Oilseeds,
    Sugar,
    Coffee,
    Cotton,
}

impl File {
    pub const ALL: [File; 5] = [File::Grains, File::Oilseeds, File::Sugar, File::Coffee, File::Cotton];

    pub fn url(self) -> String {
        let name = match self {
            File::Grains => "grains_pulses",
            File::Oilseeds => "oilseeds",
            File::Sugar => "sugar",
            File::Coffee => "coffee",
            File::Cotton => "cotton",
        };
        format!("https://apps.fas.usda.gov/psdonline/downloads/psd_{name}_csv.zip")
    }
}

/// One crop: the department's code and name for its yearly use.
#[derive(Debug, PartialEq, Eq)]
pub struct Crop {
    code: &'static str,
    pub file: File,
    /// Ours, inside the ids (`PSD:WHEAT_STOCKS`).
    ours: &'static str,
    name: &'static str,
    used: &'static str,
    units: &'static str,
    /// Whether the United States' own figures are kept too.
    us: bool,
}

const TONNES: &str = "thousand tonnes";

#[rustfmt::skip]
const CROPS: &[Crop] = &[
    Crop { code: "0410000", file: File::Grains, ours: "WHEAT", name: "wheat", used: "Domestic Consumption", units: TONNES, us: true },
    Crop { code: "0440000", file: File::Grains, ours: "CORN", name: "corn", used: "Domestic Consumption", units: TONNES, us: true },
    Crop { code: "0422110", file: File::Grains, ours: "RICE", name: "rice", used: "Domestic Consumption", units: TONNES, us: false },
    Crop { code: "2222000", file: File::Oilseeds, ours: "SOYBEANS", name: "soybeans", used: "Domestic Consumption", units: TONNES, us: true },
    Crop { code: "4243000", file: File::Oilseeds, ours: "PALM_OIL", name: "palm oil", used: "Domestic Consumption", units: TONNES, us: false },
    Crop { code: "0612000", file: File::Sugar, ours: "SUGAR", name: "sugar", used: "Total Disappearance", units: TONNES, us: false },
    Crop { code: "0711100", file: File::Coffee, ours: "COFFEE", name: "coffee", used: "Domestic Consumption", units: "thousand 60 kg bags", us: false },
    Crop { code: "2631000", file: File::Cotton, ours: "COTTON", name: "cotton", used: "Domestic Use", units: "thousand 480 lb bales", us: true },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measure {
    Grown,
    Used,
    Left,
    LeftToUse,
}

const MEASURES: [(Measure, &str, &str); 4] = [
    (Measure::Grown, "GROWN", "production"),
    (Measure::Used, "USED", "consumption"),
    (Measure::Left, "STOCKS", "ending stocks"),
    (Measure::LeftToUse, "STOCKS_USE", "ending stocks, % of use"),
];

/// One catalogue series.
#[derive(Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`PSD:WHEAT_STOCKS_USE`,
    /// `PSD:US_CORN_STOCKS`).
    pub id: String,
    pub name: String,
    pub crop: &'static Crop,
    pub units: &'static str,
    us: bool,
    measure: Measure,
}

pub static CATALOG: LazyLock<Vec<Series>> = LazyLock::new(|| {
    let mut all = Vec::new();
    for us in [false, true] {
        for crop in CROPS.iter().filter(|c| !us || c.us) {
            for (measure, suffix, what) in MEASURES {
                let (prefix, place) = if us { ("US_", "United States") } else { ("", "World") };
                all.push(Series {
                    id: format!("PSD:{prefix}{}_{suffix}", crop.ours),
                    name: format!("{place} {}, {what}", crop.name),
                    crop,
                    units: if measure == Measure::LeftToUse {
                        "percent"
                    } else {
                        crop.units
                    },
                    us,
                    measure,
                });
            }
        }
    }
    all
});

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

pub type Found = Vec<(&'static Series, Vec<Observation>)>;

/// Downloads one file and adds up its countries.
pub fn fetch(file: File) -> Result<Found> {
    let bad = |e: String| Error::Bad(format!("The Department of Agriculture's file: {e}"));
    let bytes = provider::get_bytes(&Shared, &file.url())?.ok_or_else(|| bad("not found".into()))?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| bad(e.to_string()))?;
    let entry = zip.by_index(0).map_err(|e| bad(e.to_string()))?;
    // The largest unpacks to 80 MB, read line by line.
    let found = parse(file, BufReader::new(entry.take(512 * 1024 * 1024))).map_err(|e| bad(e.to_string()))?;
    if found.is_empty() {
        return Err(bad("no figures in it".into()));
    }
    Ok(found)
}

/// One place's crop in one year.
#[derive(Default)]
struct Year {
    grown: f64,
    used: f64,
    exported: f64,
    left: f64,
}

/// Reads a file: a line per crop, country, marketing year and
/// attribute. Columns go by name.
pub fn parse(file: File, mut text: impl BufRead) -> std::io::Result<Found> {
    let mut line = Vec::new();
    text.read_until(b'\n', &mut line)?;
    let heads = cells(&String::from_utf8_lossy(&line));
    let at = |name: &str| heads.iter().position(|h| h.trim_start_matches('\u{feff}') == name);
    let (Some(code), Some(country), Some(year), Some(what), Some(value)) = (
        at("Commodity_Code"),
        at("Country_Code"),
        at("Market_Year"),
        at("Attribute_Description"),
        at("Value"),
    ) else {
        return Ok(Vec::new());
    };
    let mut by: HashMap<(&str, bool), BTreeMap<i16, Year>> = HashMap::new();
    loop {
        line.clear();
        if text.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let row = cells(&String::from_utf8_lossy(&line));
        let cell = |i: usize| row.get(i).map(String::as_str).unwrap_or_default();
        let Some(crop) = CROPS.iter().find(|c| c.file == file && c.code == cell(code)) else {
            continue;
        };
        let (Ok(y), Ok(v)) = (cell(year).parse::<i16>(), cell(value).parse::<f64>()) else {
            continue;
        };
        let us = crop.us && cell(country) == "US";
        for place in [Some(false), us.then_some(true)].into_iter().flatten() {
            let sum = by.entry((crop.code, place)).or_default().entry(y).or_default();
            match cell(what) {
                "Production" => sum.grown += v,
                "Exports" => sum.exported += v,
                "Ending Stocks" => sum.left += v,
                w if w == crop.used => sum.used += v,
                _ => {}
            }
        }
    }
    Ok(CATALOG
        .iter()
        .filter_map(|s| {
            let years = by.get(&(s.crop.code, s.us))?;
            let obs: Vec<Observation> = years
                .iter()
                // Some crops start later than the file.
                .filter(|(_, y)| y.grown > 0.0 && y.used > 0.0)
                .map(|(year, y)| Observation {
                    date: format!("{year:04}-01-01"),
                    value: match s.measure {
                        Measure::Grown => y.grown,
                        Measure::Used => y.used,
                        Measure::Left => y.left,
                        // One place's exports are used too; the world's
                        // are somebody's consumption already.
                        Measure::LeftToUse => 100.0 * y.left / (y.used + if s.us { y.exported } else { 0.0 }),
                    },
                    published: None,
                })
                .collect();
            (!obs.is_empty()).then_some((s, obs))
        })
        .collect())
}

/// Splits a line at its commas, except those inside quotes.
fn cells(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in line.trim_end().chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_series_is_unique_and_every_file_is_used() {
        let ids: std::collections::HashSet<&str> = CATALOG.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids.len(), CATALOG.len());
        assert!(File::ALL.iter().all(|f| CROPS.iter().any(|c| c.file == *f)));
        assert_eq!(
            series("PSD:US_CORN_STOCKS_USE").unwrap().name,
            "United States corn, ending stocks, % of use"
        );
        assert!(series("PSD:US_RICE_STOCKS").is_none());
    }

    #[test]
    fn adds_up_the_countries_and_counts_a_countrys_exports_as_use() {
        let row = |code: &str, name: &str, country: &str, year: u16, what: &str, v: f64| {
            format!(
                "{code},\"{name}\",{country},\"Korea, South\",{year},{year},12,028,\"{what}\",08,\"(1000 MT)\",{v:.4}\r\n"
            )
        };
        let mut text = String::from(
            "Commodity_Code,Commodity_Description,Country_Code,Country_Name,Market_Year,Calendar_Year,Month,Attribute_ID,Attribute_Description,Unit_ID,Unit_Description,Value\r\n",
        );
        for (country, grown, used, exported, left) in
            [("US", 400.0, 300.0, 100.0, 40.0), ("KS", 100.0, 200.0, 0.0, 60.0)]
        {
            for (what, v) in [
                ("Production", grown),
                ("Domestic Consumption", used),
                ("Exports", exported),
                ("Ending Stocks", left),
                ("Total Supply", 999.0),
            ] {
                text += &row("0440000", "Corn", country, 2026, what, v);
                // A year before the crop's figures begin.
                text += &row("0440000", "Corn", country, 1959, what, 0.0);
                text += &row("0459100", "Millet", country, 2026, what, v);
            }
        }
        let got = parse(File::Grains, text.as_bytes()).unwrap();
        let of = |id: &str| -> Vec<(&str, f64)> {
            let (_, obs) = got.iter().find(|(s, _)| s.id == id).unwrap();
            obs.iter().map(|o| (o.date.as_str(), o.value)).collect()
        };
        assert_eq!(got.len(), 8, "corn, for the world and the United States");
        assert_eq!(of("PSD:CORN_GROWN"), [("2026-01-01", 500.0)]);
        assert_eq!(of("PSD:CORN_STOCKS_USE"), [("2026-01-01", 20.0)]);
        assert_eq!(of("PSD:US_CORN_STOCKS_USE"), [("2026-01-01", 10.0)]);
        assert!(parse(File::Grains, "<html>".as_bytes()).unwrap().is_empty());
    }
}
