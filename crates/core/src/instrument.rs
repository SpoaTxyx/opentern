//! The instrument registry's types: a stable identity for everything the
//! terminal can show (a traded asset, a macro series, a custom index, a
//! formula, a fundamental, a historical event) and where its numbers
//! come from. Provenance travels with the instrument so the chart legend
//! and Research can always say the source, the delay and the licence —
//! free data is only honest when it is labelled.

use serde::{Deserialize, Serialize};

/// What an instrument is. Traded assets are today's `Symbol`s; macro
/// series, custom indices and formulas are instruments too, so they can
/// be searched, listed and charted like any symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InstrumentKind {
    Asset,
    CustomIndex,
    Formula,
    MacroSeries,
    Fundamental,
    Event,
}

/// How far behind reality a source's numbers run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Delay {
    /// Live as it happens (a crypto exchange's own stream).
    RealTime,
    /// Behind by a known number of minutes (free futures feeds).
    Minutes(u32),
    /// Published on a schedule (macro releases, daily fixings): the
    /// number is the latest official one, not a live price.
    Scheduled,
    /// The source doesn't say; never present it as real-time.
    Unknown,
}

impl Delay {
    /// The short label shown next to the source ("real-time",
    /// "delayed ~10 min", "official releases").
    pub fn label(self) -> String {
        match self {
            Delay::RealTime => "real-time".into(),
            Delay::Minutes(m) => format!("delayed ~{m} min"),
            Delay::Scheduled => "official releases".into(),
            Delay::Unknown => "delay unknown".into(),
        }
    }
}

/// Where an instrument's numbers come from, and under what terms.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    /// The provider's display name ("Binance", "FRED", "Yahoo Finance").
    pub provider: String,
    /// The endpoint or dataset, when it matters ("api.binance.com",
    /// "FRED series DGS10").
    pub endpoint: String,
    pub delay: Delay,
    /// Currency or units of the values ("USD", "percent", "index").
    pub units: String,
    /// Trading calendar or publication frequency ("24/7", "US market",
    /// "monthly").
    pub calendar: String,
    /// Price adjustments applied ("unadjusted", "split-adjusted",
    /// "seasonally adjusted").
    pub adjustments: String,
    /// Licence / attribution the source asks for.
    pub attribution: String,
    /// When the app last fetched from this source (ms since the epoch);
    /// 0 when it hasn't yet this run.
    pub fetched_at: i64,
}

impl Provenance {
    /// "Binance · real-time" — the chip in the chart legend and Research.
    pub fn label(&self) -> String {
        format!("{} · {}", self.provider, self.delay.label())
    }

    /// The full story, for tooltips and the instrument's card.
    pub fn detail(&self) -> String {
        let mut s = format!(
            "Source: {} ({})\nDelay: {}\nUnits: {}\nCalendar: {}\nAdjustments: {}\n{}",
            self.provider,
            self.endpoint,
            self.delay.label(),
            self.units,
            self.calendar,
            self.adjustments,
            self.attribution,
        );
        if self.fetched_at > 0 {
            s.push_str(&format!("\nFetched at {} (UTC ms)", self.fetched_at));
        }
        s
    }
}

/// One registered instrument: stable id (`BINANCE:BTCUSDT`, `FRED:DGS10`,
/// `SEC:AAPL`), what it is, and its provenance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instrument {
    pub id: String,
    pub name: String,
    pub kind: InstrumentKind,
    pub provenance: Provenance,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_say_source_and_delay() {
        let p = Provenance {
            provider: "Binance".into(),
            endpoint: "api.binance.com".into(),
            delay: Delay::RealTime,
            units: "USDT".into(),
            calendar: "24/7".into(),
            adjustments: "unadjusted".into(),
            attribution: "Prices are Binance's own, not a consolidated feed.".into(),
            fetched_at: 0,
        };
        assert_eq!(p.label(), "Binance · real-time");
        assert!(p.detail().contains("not a consolidated feed"));
        assert_eq!(Delay::Minutes(10).label(), "delayed ~10 min");
        assert_eq!(Delay::Scheduled.label(), "official releases");
    }

    #[test]
    fn instrument_round_trips() {
        let i = Instrument {
            id: "FRED:DGS10".into(),
            name: "US 10-year Treasury yield".into(),
            kind: InstrumentKind::MacroSeries,
            provenance: Provenance {
                provider: "FRED".into(),
                endpoint: "FRED series DGS10".into(),
                delay: Delay::Scheduled,
                units: "percent".into(),
                calendar: "daily".into(),
                adjustments: "not seasonally adjusted".into(),
                attribution: "Source: FRED, Federal Reserve Bank of St. Louis.".into(),
                fetched_at: 1,
            },
        };
        let s = serde_json::to_string(&i).unwrap();
        assert_eq!(serde_json::from_str::<Instrument>(&s).unwrap(), i);
    }
}
