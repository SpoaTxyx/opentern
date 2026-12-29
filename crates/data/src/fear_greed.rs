//! Alternative.me's Crypto Fear & Greed Index, no key (endpoint, terms
//! and figures checked 2026-12-29): one number a day since February
//! 2018, from 0 (extreme fear) to 100 (extreme greed), made from
//! Bitcoin's volatility, volume, trends and share of the market.
//!
//! The terms ask to name the source right next to the figure, so its
//! name goes in the series' and in the board's row.
//!
//! Privacy: Alternative.me sees the user's IP. Nothing else leaves the
//! computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};

pub const ID: &str = "FNG:CRYPTO";
pub const NAME: &str = "Crypto Fear & Greed Index (Alternative.me)";
pub const SOURCE: &str = "Alternative.me";
pub const LICENCE: &str =
    "Free to use naming Alternative.me right next to the figure. Source: Alternative.me, Crypto Fear & Greed Index.";
pub const CATEGORY: &str = "Crypto · Sentiment";
pub const UNITS: &str = "index, 0 = extreme fear, 100 = extreme greed";

/// The newest `days` of the index, or all of it with 0.
pub fn fetch(days: u32) -> Result<Vec<Observation>> {
    let url = format!("https://api.alternative.me/fng/?limit={days}");
    let obs = parse(&provider::get_json(&Shared, &url)?);
    if obs.is_empty() {
        return Err(Error::Bad("Alternative.me answered without any figures".into()));
    }
    Ok(obs)
}

/// Reads the reply, oldest first. Numbers come as text; the time is
/// the start of the day in UTC.
pub fn parse(v: &serde_json::Value) -> Vec<Observation> {
    let days = v["data"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut obs: Vec<Observation> = days
        .iter()
        .filter_map(|d| {
            let value: f64 = d["value"].as_str()?.parse().ok()?;
            let at: i64 = d["timestamp"].as_str()?.parse().ok()?;
            let day = jiff::Timestamp::from_second(at).ok()?;
            (0.0..=100.0).contains(&value).then(|| Observation {
                date: day.to_zoned(jiff::tz::TimeZone::UTC).date().to_string(),
                value,
                published: None,
            })
        })
        .collect();
    obs.sort_by(|a, b| a.date.cmp(&b.date));
    obs.dedup_by(|a, b| a.date == b.date);
    obs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_days_oldest_first_and_skips_what_isnt_a_figure() {
        let v = serde_json::json!({"data": [
            {"value": "12", "timestamp": "1798502400", "time_until_update": "72122"},
            {"value": "13", "timestamp": "1798416000"},
            {"value": "", "timestamp": "1798329600"},
            {"value": "130", "timestamp": "1798243200"},
        ]});
        let got: Vec<_> = parse(&v).into_iter().map(|o| (o.date, o.value)).collect();
        assert_eq!(got, [("2026-12-28".into(), 13.0), ("2026-12-29".into(), 12.0)]);
        assert!(parse(&serde_json::json!({"metadata": {"error": "x"}})).is_empty());
    }
}
