//! US macro series from FRED (Federal Reserve Bank of St. Louis), the
//! official source for the cycle catalogue: policy rates, the yield
//! curve, inflation, jobs and credit spreads. FRED needs a free API key
//! of the user's own (Settings → Data providers); it lives in the OS
//! keychain and is only ever sent to api.stlouisfed.org. Without a key
//! the app works as before and Research explains how to get one.
//!
//! Privacy: FRED receives the user's IP, their key and the series ids
//! asked for. Nothing else leaves the computer.

use crate::provider::{self, Error, Result, Shared};

/// One catalogue series: what it is, in plain words, and how FRED
/// publishes it. The initial cycle catalogue — rates and curve first,
/// then inflation, jobs and spreads. It grows by adding rows here; the
/// history module stores whatever the catalogue lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    pub id: &'static str,
    pub name: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    /// Seasonally adjusted at source.
    pub adjusted: bool,
}

pub const CATALOG: &[Series] = &[
    Series {
        id: "FEDFUNDS",
        name: "Fed funds effective rate",
        units: "percent",
        frequency: "monthly",
        adjusted: false,
    },
    Series {
        id: "DGS3MO",
        name: "US Treasury 3-month yield",
        units: "percent",
        frequency: "daily",
        adjusted: false,
    },
    Series {
        id: "DGS2",
        name: "US Treasury 2-year yield",
        units: "percent",
        frequency: "daily",
        adjusted: false,
    },
    Series {
        id: "DGS10",
        name: "US Treasury 10-year yield",
        units: "percent",
        frequency: "daily",
        adjusted: false,
    },
    Series {
        id: "DGS30",
        name: "US Treasury 30-year yield",
        units: "percent",
        frequency: "daily",
        adjusted: false,
    },
    Series {
        id: "T10Y2Y",
        name: "10-year minus 2-year Treasury spread",
        units: "percent",
        frequency: "daily",
        adjusted: false,
    },
    Series {
        id: "T10Y3M",
        name: "10-year minus 3-month Treasury spread",
        units: "percent",
        frequency: "daily",
        adjusted: false,
    },
    Series {
        id: "CPIAUCSL",
        name: "US consumer prices (CPI)",
        units: "index",
        frequency: "monthly",
        adjusted: true,
    },
    Series {
        id: "PCEPI",
        name: "US PCE price index",
        units: "index",
        frequency: "monthly",
        adjusted: true,
    },
    Series {
        id: "UNRATE",
        name: "US unemployment rate",
        units: "percent",
        frequency: "monthly",
        adjusted: true,
    },
    Series {
        id: "PAYEMS",
        name: "US nonfarm payrolls",
        units: "thousands of jobs",
        frequency: "monthly",
        adjusted: true,
    },
    Series {
        id: "ICSA",
        name: "US initial jobless claims",
        units: "claims",
        frequency: "weekly",
        adjusted: true,
    },
    Series {
        id: "BAMLH0A0HYM2",
        name: "US high-yield credit spread",
        units: "percent",
        frequency: "daily",
        adjusted: false,
    },
    Series {
        id: "VIXCLS",
        name: "VIX volatility index",
        units: "index",
        frequency: "daily",
        adjusted: false,
    },
    Series {
        id: "INDPRO",
        name: "US industrial production",
        units: "index",
        frequency: "monthly",
        adjusted: true,
    },
    Series {
        id: "HOUST",
        name: "US housing starts",
        units: "thousands, annual rate",
        frequency: "monthly",
        adjusted: true,
    },
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// One observation: the period it describes, its value, and — when the
/// source gives it — when that value was published/revised (FRED's
/// realtime period), so backtests can avoid lookahead.
#[derive(Clone, Debug, PartialEq)]
pub struct Observation {
    /// Period start, `YYYY-MM-DD`.
    pub date: String,
    pub value: f64,
    /// When this vintage became known (`realtime_start`), if given.
    pub published: Option<String>,
}

/// Parses a FRED `series/observations` reply. Missing values (".") are
/// skipped, never stored as zero.
pub fn parse_observations(v: &serde_json::Value) -> Vec<Observation> {
    let Some(rows) = v["observations"].as_array() else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|r| {
            let date = r["date"].as_str()?.to_string();
            let value: f64 = r["value"].as_str()?.trim().parse().ok()?;
            let published = r["realtime_start"].as_str().map(str::to_string);
            Some(Observation { date, value, published })
        })
        .collect()
}

/// Fetches one series' observations since `from` (`YYYY-MM-DD`; empty =
/// FRED's whole history). One request; the caller spaces them out
/// (FRED allows 120/minute, the catalogue is ~16 series).
pub fn fetch(key: &str, id: &str, from: &str) -> Result<Vec<Observation>> {
    let mut url = format!(
        "https://api.stlouisfed.org/fred/series/observations?series_id={id}&api_key={key}&file_type=json&sort_order=asc"
    );
    if !from.is_empty() {
        url.push_str(&format!("&observation_start={from}"));
    }
    let v = provider::get_json(&Shared, &url).map_err(|e| match e {
        // FRED answers a bad key with 400; say so plainly.
        Error::Bad(_) => Error::Bad("FRED refused the key. Check it in Settings → Data providers.".into()),
        e => e,
    })?;
    Ok(parse_observations(&v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_observations_and_skips_missing() {
        let v: serde_json::Value = serde_json::json!({
            "observations": [
                {"date": "2026-11-01", "value": "4.12", "realtime_start": "2026-12-01", "realtime_end": "9999-12-31"},
                {"date": "2026-12-01", "value": ".", "realtime_start": "2026-12-16"},
                {"date": "2026-12-02", "value": "4.20"}
            ]
        });
        let obs = parse_observations(&v);
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].value, 4.12);
        assert_eq!(obs[0].published.as_deref(), Some("2026-12-01"));
        assert_eq!(obs[1].published, None);
    }

    #[test]
    fn catalogue_ids_are_unique() {
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        assert!(series("DGS10").is_some());
    }
}
