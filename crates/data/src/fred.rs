//! US macro series from FRED (Federal Reserve Bank of St. Louis), the
//! source for the cycle catalogue: recession, jobs, growth, inflation,
//! rates and curve, credit and stress, housing, liquidity and the
//! market — 36 series that between them tell the whole cycle. FRED
//! needs a free API key of the user's own (Settings → Data providers);
//! it lives in the OS keychain and is only ever sent to
//! api.stlouisfed.org. Without a key the app works as before and
//! Research explains how to get one.
//!
//! Personal, local use: this terminal is built for its owner alone,
//! never distributed or sold. The catalogue and its observations live
//! in the owner's own `history.db` on their computer and are not
//! shared or republished; each series keeps its original source and
//! licence below so that stays visible. That is the intended use, not
//! a legal guarantee — the FRED terms and each series' own licence
//! still govern.
//!
//! Privacy: FRED receives the user's IP, their key and the series ids
//! asked for. Nothing else leaves the computer.

use crate::provider::{self, Error, Result, Shared};

/// The notice the FRED API terms ask applications to carry.
pub const NOTICE: &str = "This product uses the FRED\u{ae} API but is not \
    endorsed or certified by the Federal Reserve Bank of St. Louis.";

/// One catalogue series: what it is, in plain words, who originally
/// publishes it, and under what licence it reaches this computer via
/// FRED. The 36-series cycle catalogue; it grows by adding rows here
/// and the history module stores whatever the catalogue lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    pub id: &'static str,
    pub name: &'static str,
    /// The block of the cycle it belongs to ("Employment", …).
    pub category: &'static str,
    /// The original publisher, before FRED.
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    /// Seasonally adjusted at source.
    pub adjusted: bool,
    /// Licence/attribution for this series, as shown in the app.
    pub licence: &'static str,
    /// What to know before reading it (history limits, revisions…).
    pub note: &'static str,
}

pub const CATALOG: &[Series] = &[
    Series {
        id: "USREC",
        name: "US recession indicator (NBER)",
        category: "Recession and cycle",
        source: "National Bureau of Economic Research",
        units: "1 = recession, 0 = expansion",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Shades recessions; announced with a long lag.",
    },
    Series {
        id: "SAHMREALTIME",
        name: "Sahm rule, real time",
        category: "Recession and cycle",
        source: "Claudia Sahm, from Bureau of Labor Statistics data",
        units: "percentage points",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "0.50 or more has marked the start of recessions.",
    },
    Series {
        id: "UNRATE",
        name: "US unemployment rate",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "percent",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Revised after first release.",
    },
    Series {
        id: "PAYEMS",
        name: "US nonfarm payrolls",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "thousands of jobs",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Read the monthly change; revised heavily.",
    },
    Series {
        id: "ICSA",
        name: "US initial jobless claims",
        category: "Employment",
        source: "Department of Labor",
        units: "claims",
        frequency: "weekly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Earliest layoff signal; a 4-week average reads better.",
    },
    Series {
        id: "CCSA",
        name: "US continued jobless claims",
        category: "Employment",
        source: "Department of Labor",
        units: "claims",
        frequency: "weekly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Published a week later than initial claims.",
    },
    Series {
        id: "GDPC1",
        name: "US real GDP",
        category: "Growth and activity",
        source: "Bureau of Economic Analysis",
        units: "billions of chained dollars, annual rate",
        frequency: "quarterly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Revised several times after first release.",
    },
    Series {
        id: "INDPRO",
        name: "US industrial production",
        category: "Growth and activity",
        source: "Federal Reserve Board",
        units: "index 2017=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Revised after first release.",
    },
    Series {
        id: "RSAFS",
        name: "US retail sales",
        category: "Growth and activity",
        source: "Census Bureau",
        units: "millions of dollars",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Revised after first release.",
    },
    Series {
        id: "CPIAUCSL",
        name: "US consumer prices (CPI)",
        category: "Inflation",
        source: "Bureau of Labor Statistics",
        units: "index 1982-84=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "An index: chart the year-on-year change for inflation.",
    },
    Series {
        id: "CPILFESL",
        name: "US core consumer prices (CPI)",
        category: "Inflation",
        source: "Bureau of Labor Statistics",
        units: "index 1982-84=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Excludes food and energy; chart the year-on-year change.",
    },
    Series {
        id: "PCEPILFE",
        name: "US core PCE price index",
        category: "Inflation",
        source: "Bureau of Economic Analysis",
        units: "index 2017=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "The Fed's preferred inflation gauge, core version.",
    },
    Series {
        id: "DFF",
        name: "Federal funds effective rate",
        category: "Rates and curve",
        source: "Federal Reserve Board",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "The policy rate in force.",
    },
    Series {
        id: "DGS3MO",
        name: "US Treasury 3-month yield",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Short end of the curve; the bill the Fed's stance anchors.",
    },
    Series {
        id: "DGS2",
        name: "US Treasury 2-year yield",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "",
    },
    Series {
        id: "DGS5",
        name: "US Treasury 5-year yield",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Belly of the curve.",
    },
    Series {
        id: "DGS10",
        name: "US Treasury 10-year yield",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "",
    },
    Series {
        id: "DGS30",
        name: "US Treasury 30-year yield",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Long end: term premium and fiscal supply live here.",
    },
    Series {
        id: "T10Y2Y",
        name: "10-year minus 2-year Treasury spread",
        category: "Rates and curve",
        source: "FRED, from Federal Reserve Board (H.15) yields",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Negative means the curve is inverted.",
    },
    Series {
        id: "T10Y3M",
        name: "10-year minus 3-month Treasury spread",
        category: "Rates and curve",
        source: "FRED, from Federal Reserve Board (H.15) yields",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "The inversion the Fed watches; negative means inverted.",
    },
    Series {
        id: "DFII10",
        name: "US 10-year real yield (TIPS)",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Real financial conditions.",
    },
    Series {
        id: "T10YIE",
        name: "10-year breakeven inflation",
        category: "Rates and curve",
        source: "FRED, from Federal Reserve Board (H.15) yields",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Market-implied inflation over 10 years.",
    },
    Series {
        id: "BAA10Y",
        name: "Moody's Baa corporate bond spread",
        category: "Credit and stress",
        source: "Moody's, via FRED",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Moody's data via FRED; personal use on this computer, do not redistribute.",
        note: "Baa yield minus the 10-year Treasury; history since 1986.",
    },
    Series {
        id: "BAMLH0A0HYM2",
        name: "US high-yield credit spread (ICE BofA)",
        category: "Credit and stress",
        source: "ICE BofA, via FRED",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "ICE BofA data via FRED; personal use on this computer, do not redistribute.",
        note: "Only about 3 years in FRED since Apr 2026 (ICE licence); use BAA10Y for long credit history.",
    },
    Series {
        id: "NFCI",
        name: "Chicago Fed financial conditions index",
        category: "Credit and stress",
        source: "Federal Reserve Bank of Chicago",
        units: "index",
        frequency: "weekly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "105 indicators in one; 0 is average conditions. Re-estimated.",
    },
    Series {
        id: "STLFSI4",
        name: "St. Louis Fed financial stress index",
        category: "Credit and stress",
        source: "Federal Reserve Bank of St. Louis",
        units: "index",
        frequency: "weekly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "18 stress series in one; 0 is normal stress. Re-estimated.",
    },
    Series {
        id: "VIXCLS",
        name: "VIX volatility index",
        category: "Credit and stress",
        source: "Cboe, via FRED",
        units: "index",
        frequency: "daily",
        adjusted: false,
        licence: "Cboe data via FRED; personal use on this computer, do not redistribute.",
        note: "Implied volatility of the S&P 500.",
    },
    Series {
        id: "HOUST",
        name: "US housing starts",
        category: "Housing and consumer",
        source: "Census Bureau",
        units: "thousands, annual rate",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Classic leading indicator; revised after first release.",
    },
    Series {
        id: "PERMIT",
        name: "US building permits",
        category: "Housing and consumer",
        source: "Census Bureau",
        units: "thousands, annual rate",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Leads housing starts; revised after first release.",
    },
    Series {
        id: "MORTGAGE30US",
        name: "US 30-year fixed mortgage rate",
        category: "Housing and consumer",
        source: "Freddie Mac, via FRED",
        units: "percent",
        frequency: "weekly",
        adjusted: false,
        licence: "Freddie Mac data via FRED; personal use on this computer, do not redistribute.",
        note: "The housing-rates channel.",
    },
    Series {
        id: "UMCSENT",
        name: "Consumer sentiment (Michigan)",
        category: "Housing and consumer",
        source: "University of Michigan, via FRED",
        units: "index 1966Q1=100",
        frequency: "monthly",
        adjusted: false,
        licence: "University of Michigan data via FRED; personal use on this computer, do not redistribute.",
        note: "Household sentiment.",
    },
    Series {
        id: "M2SL",
        name: "US money stock M2",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Board",
        units: "billions of dollars",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Broad liquidity; chart the year-on-year change.",
    },
    Series {
        id: "WALCL",
        name: "Federal Reserve balance sheet",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Board",
        units: "millions of dollars",
        frequency: "weekly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "QE/QT in one series.",
    },
    Series {
        id: "DTWEXBGS",
        name: "Nominal broad US dollar index",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Board",
        units: "index Jan 2006=100",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "The dollar against 26 currencies.",
    },
    Series {
        id: "DCOILWTICO",
        name: "Crude oil WTI",
        category: "Liquidity, dollar and commodities",
        source: "Energy Information Administration",
        units: "dollars per barrel",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Energy and imported inflation.",
    },
    Series {
        id: "SP500",
        name: "S&P 500",
        category: "Market",
        source: "S&P Dow Jones Indices, via FRED",
        units: "index",
        frequency: "daily",
        adjusted: false,
        licence: "S&P Dow Jones Indices data via FRED; personal use on this computer, do not redistribute.",
        note: "Only about 10 years in FRED (S&P licence); not a long-run index.",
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
/// (FRED allows 120/minute; the 33-series catalogue is spaced well
/// under that, one request at a time).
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

/// One upcoming (or recent) data publication from FRED's release
/// calendar: which release, and the date it is published. FRED
/// gives a date only — no hour, no timezone — so the app shows a
/// date and never invents a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub name: String,
    /// Publication date, `YYYY-MM-DD`.
    pub date: String,
}

/// Parses a `releases/dates` reply, keeping dates from `from`
/// (`YYYY-MM-DD`) on, oldest first, one row per release per date.
pub fn parse_releases(v: &serde_json::Value, from: &str) -> Vec<Release> {
    let Some(rows) = v["release_dates"].as_array() else {
        return Vec::new();
    };
    let mut out: Vec<Release> = rows
        .iter()
        .filter_map(|r| {
            let date = r["date"].as_str()?.to_string();
            (date.as_str() >= from).then(|| Release {
                name: r["release_name"].as_str().unwrap_or_default().to_string(),
                date,
            })
        })
        .filter(|r| !r.name.is_empty())
        .collect();
    out.sort_by(|a, b| a.date.cmp(&b.date).then(a.name.cmp(&b.name)));
    out.dedup();
    out
}

/// Fetches the release calendar from `from` to `to` (dates). Needs
/// `include_release_dates_with_no_data=true`, or future dates with
/// no data yet are left out — which is the whole point here.
pub fn fetch_releases(key: &str, from: &str, to: &str) -> Result<Vec<Release>> {
    let url = format!(
        "https://api.stlouisfed.org/fred/releases/dates?api_key={key}&file_type=json         &realtime_start={from}&realtime_end={to}         &include_release_dates_with_no_data=true         &order_by=release_date&sort_order=asc&limit=1000"
    );
    let v = provider::get_json(&Shared, &url).map_err(|e| match e {
        Error::Bad(_) => Error::Bad("FRED refused the key. Check it in Settings → Data providers.".into()),
        e => e,
    })?;
    Ok(parse_releases(&v, from))
}

/// One cheap request proving a FRED key works (Settings check).
pub fn check(key: &str) -> Result<()> {
    let url = format!("https://api.stlouisfed.org/fred/releases/dates?api_key={key}&file_type=json&limit=1");
    provider::get_json(&Shared, &url).map(|_| ()).map_err(|e| match e {
        Error::Bad(_) => Error::Bad(crate::provider::KEY_REFUSED.into()),
        e => e,
    })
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
    fn parses_the_release_calendar_from_a_date_on() {
        let v: serde_json::Value = serde_json::json!({
            "release_dates": [
                {"release_id": 10, "release_name": "Consumer Price Index", "date": "2026-12-10"},
                {"release_id": 50, "release_name": "Employment Situation", "date": "2027-01-08"},
                {"release_id": 10, "release_name": "Consumer Price Index", "date": "2027-01-13"},
                {"release_id": 10, "release_name": "Consumer Price Index", "date": "2027-01-13"},
                {"release_id": 99, "date": "2027-01-20"}
            ]
        });
        let got = parse_releases(&v, "2026-12-17");
        assert_eq!(got.len(), 2, "past, duplicate and nameless rows go");
        assert_eq!(got[0].name, "Employment Situation");
        assert_eq!(got[1].date, "2027-01-13");
        assert!(parse_releases(&serde_json::json!({}), "2026-01-01").is_empty());
    }

    #[test]
    fn catalogue_ids_are_unique() {
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        assert!(series("DGS10").is_some());
    }

    #[test]
    fn catalogue_is_the_36_cycle_series_with_metadata() {
        assert_eq!(CATALOG.len(), 36);
        // Every block of the cycle is present.
        for block in [
            "Recession and cycle",
            "Employment",
            "Growth and activity",
            "Inflation",
            "Rates and curve",
            "Credit and stress",
            "Housing and consumer",
            "Liquidity, dollar and commodities",
            "Market",
        ] {
            assert!(CATALOG.iter().any(|s| s.category == block), "missing block {block}");
        }
        // Metadata is complete enough to show provenance per series.
        for s in CATALOG {
            assert!(!s.name.is_empty() && !s.source.is_empty(), "{}", s.id);
            assert!(!s.units.is_empty() && !s.licence.is_empty(), "{}", s.id);
            assert!(
                ["daily", "weekly", "monthly", "quarterly"].contains(&s.frequency),
                "{}",
                s.id
            );
        }
        // The licence-limited series carry their warning.
        assert!(series("BAMLH0A0HYM2").unwrap().note.contains("3 years"));
        assert!(series("BAA10Y").unwrap().note.contains("1986"));
        assert!(series("SP500").unwrap().note.contains("10 years"));
        assert!(series("VIXCLS").unwrap().licence.contains("Cboe"));
        assert!(NOTICE.contains("FRED"));
    }
}
