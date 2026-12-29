//! The last yearly accounts of every company that files with the SEC, for
//! comparing them: `frames` answers one figure for all of them at once,
//! so some thirty requests bring the whole market.
//!
//! - A frame is a calendar year; the SEC puts each fiscal year in the one
//!   it overlaps most. Each company's newest year is taken, whole: income
//!   and cash flows are never mixed between years.
//! - Balances are of the newest quarter most have filed.
//! - US GAAP figures in dollars only, so foreign filers under IFRS
//!   aren't here (their own page has them).
//! - The lines are read from the same tags as a company's own page
//!   (`company.rs`), in the same order.
//!
//! Kept as one file in the data folder and asked for again after a week.
//! The SEC receives the IP and the contact the user chose to give.

use crate::company::Item;
use crate::provider::{Error, Result};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// The flows asked for, and how many of their tags are worth a request.
const FLOWS: [(Item, usize); 7] = [
    (Item::Revenue, 3),
    (Item::GrossProfit, 1),
    (Item::OperatingIncome, 1),
    (Item::NetIncome, 3),
    (Item::OperatingCash, 1),
    (Item::Capex, 2),
    (Item::Dividends, 2),
];
const BALANCES: [(Item, usize); 3] = [(Item::Equity, 2), (Item::LongDebt, 2), (Item::Assets, 1)];

/// A company's newest year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Year {
    pub cik: u64,
    /// The year's last day (`YYYY-MM-DD`).
    pub end: String,
    pub values: BTreeMap<Item, f64>,
    /// The revenue of the year before.
    pub before: Option<f64>,
}

impl Year {
    pub fn get(&self, i: Item) -> Option<f64> {
        self.values.get(&i).copied()
    }
}

/// Everyone's, and when they were asked for (ms).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct All {
    pub years: Vec<Year>,
    pub at: i64,
}

/// `cik → (value, period's end)` of one frame.
type Frame = HashMap<u64, (f64, String)>;

fn parse(v: &Value) -> Frame {
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let end = r["end"].as_str().unwrap_or_default().to_string();
            Some((r["cik"].as_u64()?, (r["val"].as_f64()?, end)))
        })
        .collect()
}

fn url(tag: &str, period: &str) -> String {
    format!("https://data.sec.gov/api/xbrl/frames/us-gaap/{tag}/USD/{period}.json")
}

/// The newest quarter end most companies have filed: they have 45 days
/// at most, and up to 75 for the year. As `(year, quarter)`.
fn newest_quarter(today: &str) -> Option<(i32, i32)> {
    let d: jiff::civil::Date = today.parse().ok()?;
    let d = d.checked_sub(jiff::Span::new().days(75)).ok()?;
    let q = (i32::from(d.month()) - 1) / 3;
    // The quarter `d` is in hasn't closed by then: the one before.
    Some(if q == 0 {
        (i32::from(d.year()) - 1, 4)
    } else {
        (i32::from(d.year()), q)
    })
}

/// Puts the frames together. `get` answers one tag of one period.
fn build(today: &str, mut get: impl FnMut(&str, &str) -> Result<Frame>) -> Result<Vec<Year>> {
    let this: i32 = today.get(..4).and_then(|y| y.parse().ok()).unwrap_or(1970);
    // The first tag that has the company's figure wins, as on its page.
    let mut line = |item: Item, tags: usize, period: &str| -> Result<Frame> {
        let mut out = Frame::new();
        for tag in item.tags(false).iter().take(tags) {
            for (cik, v) in get(tag, period)? {
                out.entry(cik).or_insert(v);
            }
        }
        Ok(out)
    };
    let mut out: BTreeMap<u64, Year> = BTreeMap::new();
    for y in [this, this - 1] {
        let period = format!("CY{y}");
        let mut lines = Vec::new();
        for (item, tags) in FLOWS {
            lines.push((item, line(item, tags, &period)?));
        }
        let profit = lines.iter().find(|(i, _)| *i == Item::NetIncome);
        // A company is in when its year has a profit or a loss.
        let new: Vec<(u64, String)> = profit
            .into_iter()
            .flat_map(|(_, f)| f)
            .filter(|(cik, _)| !out.contains_key(cik))
            .map(|(cik, (_, end))| (*cik, end.clone()))
            .collect();
        let before = line(Item::Revenue, FLOWS[0].1, &format!("CY{}", y - 1))?;
        for (cik, end) in new {
            let values = lines.iter().filter_map(|(i, f)| Some((*i, f.get(&cik)?.0))).collect();
            let before = before.get(&cik).map(|v| v.0);
            out.insert(
                cik,
                Year {
                    cik,
                    end,
                    values,
                    before,
                },
            );
        }
    }
    if let Some((y, q)) = newest_quarter(today) {
        for (item, tags) in BALANCES {
            // Those late, or between quarters, have the one before.
            let earlier = if q == 1 { (y - 1, 4) } else { (y, q - 1) };
            for (y, q) in [(y, q), earlier] {
                for (cik, (v, _)) in line(item, tags, &format!("CY{y}Q{q}I"))? {
                    if let Some(c) = out.get_mut(&cik) {
                        c.values.entry(item).or_insert(v);
                    }
                }
            }
        }
    }
    Ok(out.into_values().collect())
}

fn to_json(a: &All) -> String {
    let rows: Vec<Value> = a
        .years
        .iter()
        .map(|y| {
            let v: serde_json::Map<String, Value> =
                y.values.iter().map(|(i, v)| (i.key().to_string(), json!(v))).collect();
            json!([y.cik, y.end, v, y.before])
        })
        .collect();
    json!({ "at": a.at, "years": rows }).to_string()
}

fn from_json(s: &str) -> Option<All> {
    let v: Value = serde_json::from_str(s).ok()?;
    let years: Vec<Year> = v["years"]
        .as_array()?
        .iter()
        .filter_map(|r| {
            Some(Year {
                cik: r[0].as_u64()?,
                end: r[1].as_str()?.to_string(),
                values: r[2]
                    .as_object()?
                    .iter()
                    .filter_map(|(k, v)| Some((Item::from_key(k)?, v.as_f64()?)))
                    .collect(),
                before: r[3].as_f64(),
            })
        })
        .collect();
    (!years.is_empty()).then_some(All {
        years,
        at: v["at"].as_i64()?,
    })
}

const WEEK_MS: i64 = 7 * 86_400_000;

/// Everyone's accounts: the kept copy when it's under a week old, else
/// downloaded, else the kept one whatever its age.
pub fn load(dir: &Path, contact: Option<&str>, offline: bool) -> Result<All> {
    let path = dir.join("all.json");
    let kept = std::fs::read_to_string(&path).ok().and_then(|s| from_json(&s));
    let now = crate::provider_now_ms();
    if let Some(a) = &kept
        && (offline || now - a.at < WEEK_MS)
    {
        return Ok(a.clone());
    }
    if offline {
        return Err(Error::Offline);
    }
    let got = build(&crate::history::today_utc(now), |tag, period| {
        match crate::sec::get(&url(tag, period), contact) {
            Ok(v) => Ok(parse(&v)),
            // Nobody has filed it for that period.
            Err(Error::Bad(m)) if m.contains("(404)") => Ok(Frame::new()),
            Err(e) => Err(e),
        }
    });
    match got {
        Ok(years) if !years.is_empty() => {
            let a = All { years, at: now };
            crate::company::write(&path, &to_json(&a));
            Ok(a)
        }
        Ok(_) => kept.ok_or_else(|| Error::Down("The SEC answered with no accounts.".into())),
        Err(e) => kept.ok_or(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quarter_most_have_filed() {
        assert_eq!(newest_quarter("2026-12-29"), Some((2026, 3)));
        assert_eq!(newest_quarter("2026-11-20"), Some((2026, 2)));
        assert_eq!(newest_quarter("2027-02-10"), Some((2026, 3)));
        assert_eq!(newest_quarter("2027-03-20"), Some((2026, 4)));
    }

    #[test]
    fn a_companys_newest_year_is_taken_whole() {
        let frame =
            |rows: &[(u64, f64)]| -> Frame { rows.iter().map(|(c, v)| (*c, (*v, "2025-12-31".to_string()))).collect() };
        let mut asked = Vec::new();
        let years = build("2026-12-29", |tag, period| {
            asked.push(format!("{tag}/{period}"));
            Ok(match (tag, period) {
                // Company 1 closed its 2026 in September; 2 hasn't.
                ("NetIncomeLoss", "CY2026") => frame(&[(1, 12.0)]),
                ("NetIncomeLoss", "CY2025") => frame(&[(1, 10.0), (2, 5.0)]),
                ("RevenueFromContractWithCustomerExcludingAssessedTax", "CY2025") => frame(&[(1, 90.0), (2, 40.0)]),
                ("Revenues", "CY2025") => frame(&[(2, 41.0)]),
                ("Revenues", "CY2024") => frame(&[(2, 32.0)]),
                ("GrossProfit", "CY2025") => frame(&[(1, 50.0)]),
                ("StockholdersEquity", "CY2026Q3I") => frame(&[(1, 60.0), (9, 1.0)]),
                ("StockholdersEquity", "CY2026Q2I") => frame(&[(1, 55.0), (2, 20.0)]),
                _ => Frame::new(),
            })
        })
        .unwrap();
        assert_eq!(years.len(), 2);
        let (a, b) = (&years[0], &years[1]);
        assert_eq!((a.get(Item::NetIncome), a.before), (Some(12.0), Some(90.0)));
        // Not filed for 2026: empty, never the year before's.
        assert_eq!((a.get(Item::Revenue), a.get(Item::GrossProfit)), (None, None));
        assert_eq!((b.get(Item::Revenue), b.before), (Some(40.0), Some(32.0)));
        assert_eq!((a.get(Item::Equity), b.get(Item::Equity)), (Some(60.0), Some(20.0)));
        assert!(asked.len() <= 50, "{}", asked.len());
        let all = All { years, at: 5 };
        assert_eq!(from_json(&to_json(&all)), Some(all));
    }

    #[test]
    fn reads_a_frame() {
        let v = json!({"ccp": "CY2025", "data": [
            {"accn": "x", "cik": 320193, "entityName": "Apple Inc.", "loc": "US-CA",
             "start": "2024-09-29", "end": "2025-09-27", "val": 5}]});
        assert_eq!(parse(&v)[&320193], (5.0, "2025-09-27".to_string()));
        assert_eq!(
            url("Assets", "CY2026Q3I"),
            "https://data.sec.gov/api/xbrl/frames/us-gaap/Assets/USD/CY2026Q3I.json"
        );
    }
}
