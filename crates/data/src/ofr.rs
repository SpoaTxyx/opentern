//! What feeds the US markets with money, from the Office of Financial
//! Research's two monitors, no key (endpoints and figures checked
//! 2026-12-29).
//!
//! - `HFM:`: its Hedge Fund Monitor. What the large funds that report to
//!   the SEC own, owe and earn, each quarter since 2013, some three
//!   months late.
//! - `STFM:`: its Short-term Funding Monitor. Loans against bonds
//!   (repo) by day since 2014 or 2018, what money market funds hold by
//!   month, and the bonds dealers fail to deliver by week.
//!
//! One request per monitor brings its series whole, because the
//! preliminary figures get corrected.
//!
//! Terms: US government work, free to use citing the source.
//!
//! Privacy: the OFR sees the user's IP and the series asked for.
//! Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};

pub const SOURCE: &str = "Office of Financial Research";

/// One of the two monitors: one request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Monitor {
    HedgeFunds,
    Funding,
}

impl Monitor {
    pub const ALL: [Monitor; 2] = [Monitor::HedgeFunds, Monitor::Funding];

    fn base(self) -> &'static str {
        match self {
            Monitor::HedgeFunds => "https://data.financialresearch.gov/hf/v1",
            Monitor::Funding => "https://data.financialresearch.gov/v1",
        }
    }

    pub fn licence(self) -> &'static str {
        match self {
            Monitor::HedgeFunds => {
                "US government work, free to use citing the source. Source: Office of Financial Research, Hedge Fund Monitor."
            }
            Monitor::Funding => {
                "US government work, free to use citing the source. Source: Office of Financial Research, Short-term Funding Monitor."
            }
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            Monitor::HedgeFunds => "Markets · Hedge funds (OFR)",
            Monitor::Funding => "Markets · Short-term funding (OFR)",
        }
    }

    /// How old the stored figures may get before asking again.
    pub fn stale_ms(self) -> i64 {
        match self {
            Monitor::HedgeFunds => 72 * 3_600_000,
            Monitor::Funding => 24 * 3_600_000,
        }
    }
}

/// One catalogue series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`HFM:NET_ASSETS`).
    pub id: &'static str,
    pub monitor: Monitor,
    /// The OFR's code.
    pub code: &'static str,
    pub name: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
}

const USD: &str = "US dollars";
const PCT: &str = "percent";

const fn fund(id: &'static str, code: &'static str, name: &'static str, units: &'static str) -> Series {
    Series {
        id,
        monitor: Monitor::HedgeFunds,
        code,
        name,
        units,
        frequency: "quarterly",
    }
}

const fn repo(
    id: &'static str,
    code: &'static str,
    name: &'static str,
    units: &'static str,
    frequency: &'static str,
) -> Series {
    Series {
        id,
        monitor: Monitor::Funding,
        code,
        name,
        units,
        frequency,
    }
}

#[rustfmt::skip]
pub const CATALOG: &[Series] = &[
    fund("HFM:GROSS_ASSETS", "FPF-ALLQHF_GAV_SUM", "Large hedge funds, gross assets", USD),
    fund("HFM:NET_ASSETS", "FPF-ALLQHF_NAV_SUM", "Large hedge funds, net assets", USD),
    fund("HFM:EXPOSURE", "FPF-ALLQHF_GNE_SUM", "Large hedge funds, gross notional exposure", USD),
    fund("HFM:COUNT", "FPF-ALLQHF_COUNT", "Large hedge funds, how many", "funds"),
    fund("HFM:TOP10_LEVERAGE", "FPF-ALLQHF_GAVN10_LEVERAGERATIO_AVERAGE", "Ten largest hedge funds, assets per dollar of their own", "times"),
    fund("HFM:REPO_DEBT", "FPF-BORROW_REPO_SUM", "Large hedge funds, borrowed in repo", USD),
    fund("HFM:BROKER_DEBT", "FPF-BORROW_PRIMEBROKER_SUM", "Large hedge funds, borrowed from their brokers", USD),
    fund("HFM:TREASURY_LONG", "FPF-ASSETCLASS_LTREASURY_SUM", "Large hedge funds, Treasuries bought", USD),
    fund("HFM:TREASURY_SHORT", "FPF-ASSETCLASS_STREASURY_SUM", "Large hedge funds, Treasuries sold short", USD),
    fund("HFM:EQUITY_RETURN", "FPF-STRATEGY_EQUITY_NETRETURN_NAVWMEAN", "Equity hedge funds, net return of the quarter", PCT),
    fund("HFM:MACRO_RETURN", "FPF-STRATEGY_MACRO_NETRETURN_NAVWMEAN", "Macro hedge funds, net return of the quarter", PCT),
    fund("HFM:VALUE_RETURN", "FPF-STRATEGY_RV_NETRETURN_NAVWMEAN", "Relative value hedge funds, net return of the quarter", PCT),
    fund("HFM:CREDIT_RETURN", "FPF-STRATEGY_CREDIT_NETRETURN_NAVWMEAN", "Credit hedge funds, net return of the quarter", PCT),
    fund("HFM:MULTI_RETURN", "FPF-STRATEGY_MULTI_NETRETURN_NAVWMEAN", "Multi-strategy hedge funds, net return of the quarter", PCT),
    repo("STFM:DVP_VOLUME", "REPO-DVP_TV_TOT-P", "US repo cleared one to one (DVP), volume", USD, "daily"),
    repo("STFM:GCF_VOLUME", "REPO-GCF_TV_TOT-P", "US repo between dealers (GCF), volume", USD, "daily"),
    repo("STFM:TRIPARTY_VOLUME", "REPO-TRIV1_TV_TOT-P", "US tri-party repo without the Fed, volume", USD, "daily"),
    repo("STFM:DVP_RATE", "REPO-DVP_AR_OO-P", "US repo cleared one to one (DVP), overnight rate", PCT, "daily"),
    repo("STFM:GCF_RATE", "REPO-GCF_AR_TOT-P", "US repo between dealers (GCF), rate", PCT, "daily"),
    repo("STFM:TRIPARTY_RATE", "REPO-TRIV1_AR_OO-P", "US tri-party repo without the Fed, overnight rate", PCT, "daily"),
    repo("STFM:FAILS", "NYPD-PD_AFtD_TOT-A", "Bonds US dealers failed to deliver", USD, "weekly"),
    repo("STFM:FAILS_TREASURY", "NYPD-PD_AFtD_T-A", "Treasuries US dealers failed to deliver", USD, "weekly"),
    repo("STFM:MMF_ASSETS", "MMF-MMF_TOT-M", "US money market funds, what they hold", USD, "monthly"),
    repo("STFM:MMF_TREASURY", "MMF-MMF_T_TOT-M", "US money market funds, in Treasuries", USD, "monthly"),
    repo("STFM:MMF_REPO", "MMF-MMF_RP_TOT-M", "US money market funds, lent in repo", USD, "monthly"),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

pub fn batch(monitor: Monitor) -> impl Iterator<Item = &'static Series> {
    CATALOG.iter().filter(move |s| s.monitor == monitor)
}

pub type Found = Vec<(&'static Series, Vec<Observation>)>;

/// The address that asks for one monitor's series, whole.
pub fn url(monitor: Monitor) -> String {
    let codes: Vec<&str> = batch(monitor).map(|s| s.code).collect();
    format!("{}/series/multifull?mnemonics={}", monitor.base(), codes.join(","))
}

pub fn fetch(monitor: Monitor) -> Result<Found> {
    let found = parse(monitor, &provider::get_json(&Shared, &url(monitor))?);
    if found.is_empty() {
        return Err(Error::Bad(
            "The Office of Financial Research answered without any figures".into(),
        ));
    }
    Ok(found)
}

/// Reads an answer: per series, its pairs of date and value. Days that
/// it can't disclose come as null.
pub fn parse(monitor: Monitor, v: &serde_json::Value) -> Found {
    batch(monitor)
        .filter_map(|s| {
            let pairs = v[s.code]["timeseries"]["aggregation"].as_array()?;
            let obs: Vec<Observation> = pairs
                .iter()
                .filter_map(|p| {
                    let date = p[0].as_str()?;
                    date.parse::<jiff::civil::Date>().ok()?;
                    Some(Observation {
                        date: date.to_string(),
                        value: p[1].as_f64()?,
                        published: None,
                    })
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
    fn every_series_is_unique_and_asked_for_once() {
        let mut seen = std::collections::HashSet::new();
        for s in CATALOG {
            assert!(seen.insert(s.id) && seen.insert(s.code), "{} twice", s.id);
            let prefix = match s.monitor {
                Monitor::HedgeFunds => "HFM:",
                Monitor::Funding => "STFM:",
            };
            assert!(s.id.starts_with(prefix), "{}", s.id);
            assert_eq!(url(s.monitor).matches(s.code).count(), 1, "{}", s.id);
        }
    }

    #[test]
    fn reads_the_pairs_and_skips_what_isnt_disclosed() {
        let v = serde_json::json!({
            "REPO-DVP_AR_OO-P": {"timeseries": {"aggregation": [["2018-05-07", null], ["2026-12-23", 4.21], ["2026-12-24", 4.23]], "disclosure_edits": []}},
            "FPF-ALLQHF_COUNT": {"timeseries": {"aggregation": [["2026-09-30", 2347.0]]}},
        });
        let got = parse(Monitor::Funding, &v);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.id, "STFM:DVP_RATE");
        assert_eq!(got[0].1.len(), 2);
        assert_eq!(got[0].1[1].value, 4.23);
        assert_eq!(parse(Monitor::HedgeFunds, &v)[0].0.id, "HFM:COUNT");
        assert!(parse(Monitor::Funding, &serde_json::json!({"message": "not found"})).is_empty());
    }
}
