//! growthepie's daily activity of Ethereum and the networks built on
//! it (its layer 2s), no key (endpoints, terms and figures checked
//! 2026-12-29): transactions, active addresses, fees paid by users and
//! what each network keeps after paying Ethereum. Since 2020 or since
//! each network opened, up to the day before.
//!
//! The first time it asks for one file per measure with all its
//! history (3 to 7 MB each); then one with the last 90 days of
//! everything.
//!
//! Licence: CC BY-NC 4.0, for non-commercial use naming growthepie.
//! They say access may change when their paid plan arrives in 2027.
//!
//! Privacy: growthepie sees the user's IP. Nothing else leaves the
//! computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};
use std::collections::HashMap;
use std::sync::LazyLock;

pub const SOURCE: &str = "growthepie";
pub const LICENCE: &str =
    "Personal, non-commercial use naming the source (CC BY-NC 4.0). Source: growthepie, https://www.growthepie.com.";
pub const CATEGORY: &str = "Crypto · Networks";
pub const FREQUENCY: &str = "daily";
/// Days covered by the file with everything in it.
pub const RECENT_DAYS: i64 = 90;

/// One of the measures.
#[derive(Debug, PartialEq, Eq)]
pub struct Metric {
    /// Its file with the whole history.
    file: &'static str,
    /// Its name inside the files.
    key: &'static str,
    /// The end of the stored id (`GTP:BASE_TX`).
    suffix: &'static str,
    name: &'static str,
    pub units: &'static str,
}

pub const METRICS: &[Metric] = &[
    Metric {
        file: "txcount",
        key: "txcount",
        suffix: "TX",
        name: "transactions a day",
        units: "transactions",
    },
    Metric {
        file: "daa",
        key: "daa",
        suffix: "ADDRESSES",
        name: "active addresses a day",
        units: "addresses",
    },
    Metric {
        file: "fees",
        key: "fees_paid_usd",
        suffix: "FEES",
        name: "fees paid a day",
        units: "US dollars",
    },
    Metric {
        file: "profit",
        key: "profit_usd",
        suffix: "PROFIT",
        name: "fees kept after paying Ethereum, a day",
        units: "US dollars",
    },
];

/// growthepie's name of each network, ours and the one shown.
const NETWORKS: &[(&str, &str, &str)] = &[
    ("ethereum", "ETH", "Ethereum"),
    ("base", "BASE", "Base"),
    ("arbitrum", "ARB", "Arbitrum"),
    ("optimism", "OP", "OP Mainnet"),
    ("polygon_pos", "POLYGON", "Polygon PoS"),
    ("celo", "CELO", "Celo"),
    ("ink", "INK", "Ink"),
    ("linea", "LINEA", "Linea"),
    ("starknet", "STARKNET", "Starknet"),
    ("unichain", "UNICHAIN", "Unichain"),
    ("worldchain", "WORLD", "World Chain"),
];

/// One catalogue series.
#[derive(Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`GTP:BASE_TX`).
    pub id: String,
    pub name: String,
    network: &'static str,
    pub metric: &'static Metric,
}

pub static CATALOG: LazyLock<Vec<Series>> = LazyLock::new(|| {
    METRICS
        .iter()
        .flat_map(|m| {
            NETWORKS
                .iter()
                // Ethereum pays nobody: it has no such figure.
                .filter(|(network, ..)| *network != "ethereum" || m.file != "profit")
                .map(move |(network, ours, shown)| Series {
                    id: format!("GTP:{ours}_{}", m.suffix),
                    name: format!("{shown}, {}", m.name),
                    network,
                    metric: m,
                })
        })
        .collect()
});

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

pub type Found = Vec<(&'static Series, Vec<Observation>)>;

/// The whole history of one measure.
pub fn fetch_all(metric: &'static Metric) -> Result<Found> {
    ask(&format!("https://api.growthepie.com/v1/export/{}.json", metric.file))
}

/// The last 90 days of everything.
pub fn fetch_recent() -> Result<Found> {
    ask("https://api.growthepie.com/v1/fundamentals.json")
}

fn ask(url: &str) -> Result<Found> {
    let found = parse(&provider::get_json(&Shared, url)?);
    if found.is_empty() {
        return Err(Error::Bad("growthepie answered without any figures".into()));
    }
    Ok(found)
}

/// Reads a file: one entry per network, measure and day.
pub fn parse(v: &serde_json::Value) -> Found {
    let rows = v.as_array().map(Vec::as_slice).unwrap_or_default();
    let mut by: HashMap<(&str, &str), Vec<Observation>> = HashMap::new();
    for r in rows {
        let (Some(network), Some(key), Some(date), Some(value)) = (
            r["origin_key"].as_str(),
            r["metric_key"].as_str(),
            r["date"].as_str(),
            r["value"].as_f64(),
        ) else {
            continue;
        };
        if date.parse::<jiff::civil::Date>().is_err() {
            continue;
        }
        by.entry((network, key)).or_default().push(Observation {
            date: date.to_string(),
            value,
            published: None,
        });
    }
    CATALOG
        .iter()
        .filter_map(|s| {
            let mut obs = by.remove(&(s.network, s.metric.key))?;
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
    fn every_series_is_unique_and_ethereum_keeps_no_profit() {
        let ids: std::collections::HashSet<&str> = CATALOG.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids.len(), CATALOG.len());
        assert_eq!(CATALOG.len(), METRICS.len() * NETWORKS.len() - 1);
        assert_eq!(series("GTP:BASE_TX").unwrap().name, "Base, transactions a day");
        assert!(series("GTP:ETH_PROFIT").is_none());
    }

    #[test]
    fn reads_the_rows_in_order_and_skips_the_rest() {
        let row = |network: &str, key: &str, date: &str, value: serde_json::Value| serde_json::json!({"origin_key": network, "metric_key": key, "date": date, "value": value});
        let v = serde_json::json!([
            row("base", "txcount", "2026-12-27", 8625075.0.into()),
            row("base", "txcount", "2026-12-26", 8000000.0.into()),
            row("base", "txcount", "2026-12-25", serde_json::Value::Null),
            row("base", "fees_paid_eth", "2026-12-27", 20.0.into()),
            row("mode", "txcount", "2026-12-27", 10.0.into()),
        ]);
        let got = parse(&v);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.id, "GTP:BASE_TX");
        let dates: Vec<&str> = got[0].1.iter().map(|o| o.date.as_str()).collect();
        assert_eq!(dates, ["2026-12-26", "2026-12-27"]);
        assert!(parse(&serde_json::json!({"error": "not found"})).is_empty());
    }
}
