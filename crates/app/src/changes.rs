//! "What has changed" on Research's summary: prices that moved far more
//! than they usually do or set a year's record, series with a reading
//! that wasn't there before, and series at the edge of their last ten
//! years. Worked out from what the page already loaded; nothing is
//! fetched for it.

use crate::i18n::{tr, trf};
use crate::research::specs::{self, Row as Series, Unit};
use crate::research::{day, moved, written};
use opentern_core::Symbol;
use opentern_data::board::{Reading, View};
use opentern_data::overview::{Board, Period};
use opentern_data::world::{World, year_place};
use std::collections::{HashMap, HashSet};

/// A day this many times the usual one is out of the ordinary (the usual
/// one is a median, so about one day in twenty for a price that moves
/// evenly).
const UNUSUAL: f64 = 3.0;
/// Sessions the usual day is worked out from, and the fewest it needs.
const SESSIONS: usize = 120;
const FEWEST: usize = 40;
/// Shares of the last ten years' readings that count as the edge.
const LOW: f64 = 3.0;
const HIGH: f64 = 97.0;
/// How long a new reading stays news.
const NEWS_MS: i64 = 3 * 86_400_000;

/// What a line opens.
#[derive(Clone, Debug)]
pub enum Open {
    Symbol(Symbol),
    Series(&'static Series),
}

#[derive(Clone, Debug)]
pub struct Line {
    pub name: String,
    /// Where it belongs, for a series ("Spain"); may be empty.
    pub place: String,
    pub what: String,
    pub value: String,
    /// Its sign colours the value; NaN keeps it plain.
    pub sign: f64,
    pub open: Open,
}

#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub moves: Vec<Line>,
    pub data: Vec<Line>,
    pub extremes: Vec<Line>,
}

/// The size of a middling day, in percent, from daily closes. A median:
/// one crash, or a future's jump to its next contract, doesn't move it.
fn usual_day(history: &[(i64, f32)]) -> Option<f64> {
    let last = &history[history.len().saturating_sub(SESSIONS + 1)..];
    let mut v: Vec<f64> = last
        .windows(2)
        .filter(|w| w[0].1 > 0.0)
        .map(|w| (f64::from(w[1].1) / f64::from(w[0].1) - 1.0).abs() * 100.0)
        .filter(|x| x.is_finite())
        .collect();
    if v.len() < FEWEST {
        return None;
    }
    let mid = v.len() / 2;
    let (_, m, _) = v.select_nth_unstable_by(mid, f64::total_cmp);
    (*m > 0.0).then_some(*m)
}

/// How many usual days a change is; 0 when there's no telling.
fn times_usual(change: f64, history: &[(i64, f32)]) -> f64 {
    usual_day(history)
        .map(|u| change.abs() / u)
        .filter(|x| x.is_finite())
        .unwrap_or(0.0)
}

/// The prices out of their usual day or at a year's record, the most
/// unusual first; of the market's stocks, only the days (a good one sets
/// dozens of records).
pub fn moves(world: Option<&World>, board: Option<&Board>) -> Vec<Line> {
    let stocks = board.into_iter().flat_map(|b| &b.members).filter_map(|m| {
        let change = m.change(Period::Day);
        let times = times_usual(change, &m.history);
        (times >= UNUSUAL).then(|| {
            let line = Line {
                name: m.name.clone(),
                place: String::new(),
                what: trf!("{:.1} times its usual day", times),
                value: crate::analysis::pct(change),
                sign: change,
                open: Open::Symbol(m.symbol.clone()),
            };
            (times, line)
        })
    });
    let mut out: Vec<(f64, Line)> = world
        .into_iter()
        .flat_map(|w| &w.rows)
        .filter(|r| board.is_none_or(|b| b.members.iter().all(|m| m.symbol.id != r.symbol.id)))
        .filter_map(|r| {
            let change = r.change(Period::Day);
            let times = times_usual(change, &r.history);
            // Closes are kept in single precision: a hair off the top is
            // the top.
            let record = year_place(&r.history, r.last).and_then(|p| match p {
                p if p > 0.9999 => Some(tr("52-week high")),
                p if p < 0.0001 => Some(tr("52-week low")),
                _ => None,
            });
            let unusual = times >= UNUSUAL;
            if !unusual && record.is_none() {
                return None;
            }
            let mut what = Vec::new();
            if unusual {
                what.push(trf!("{:.1} times its usual day", times));
            }
            what.extend(record.map(str::to_string));
            Some((
                times.max(if record.is_some() { 1.0 } else { 0.0 }),
                Line {
                    name: tr(r.name).into(),
                    place: String::new(),
                    what: what.join(" · "),
                    value: crate::front::change_text(r, Period::Day),
                    sign: change,
                    open: Open::Symbol(r.symbol.clone()),
                },
            ))
        })
        .chain(stocks)
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|x| x.1).collect()
}

/// The newest reading seen of each series, and when a newer one than the
/// last came in (Unix ms; 0 for the one it was first seen with, which may
/// be old). Kept in the workspace.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen(HashMap<String, (String, i64)>);

impl Seen {
    pub const KEY: &'static str = "research_seen";

    pub fn from_json(s: Option<&str>) -> Seen {
        Seen(s.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default())
    }

    pub fn json(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_default()
    }

    /// Notes the readings just loaded; whether anything was new.
    pub fn note<'a>(&mut self, readings: impl Iterator<Item = (&'a str, &'a str)>, now: i64) -> bool {
        let mut any = false;
        for (id, date) in readings {
            match self.0.get_mut(id) {
                Some(x) if x.0.as_str() < date => *x = (date.to_string(), now),
                Some(_) => continue,
                None => {
                    self.0.insert(id.to_string(), (date.to_string(), 0));
                }
            }
            any = true;
        }
        any
    }

    fn at(&self, id: &str) -> i64 {
        self.0.get(id).map_or(0, |x| x.1)
    }
}

type Readings = HashMap<&'static str, Reading>;

/// Every series of the boards once, with where it belongs and its reading.
/// That's its area for three boards, which each have an "Unemployment
/// rate", and its group for the rest ("Natural gas" is a price in one and
/// a position in another).
fn listed(readings: &Readings) -> impl Iterator<Item = (&'static str, &'static Series, &Reading)> {
    let mut once = HashSet::new();
    specs::Board::ALL
        .into_iter()
        .flat_map(|b| b.groups().iter().map(move |g| (b, g)))
        .flat_map(|(b, g)| {
            let at = match b {
                specs::Board::Us | specs::Board::Euro | specs::Board::Spain => b.label(),
                specs::Board::World | specs::Board::Crypto => g.name,
            };
            g.rows.iter().map(move |r| (at, r))
        })
        .filter(move |(_, r)| once.insert(r.id))
        .filter_map(|(b, r)| Some((b, r, readings.get(r.id)?)))
        .filter(|(_, _, v)| !v.late)
}

/// Readings that came in lately, the newest first and, of those that came
/// together, the ones that moved most for what they are. Daily series have one
/// every day: that isn't news.
pub fn data(readings: &Readings, seen: &Seen, now: i64) -> Vec<Line> {
    let mut out: Vec<(i64, f64, Line)> = listed(readings)
        .filter(|(_, _, v)| !v.daily)
        .filter_map(|(b, r, v)| {
            let at = seen.at(r.id);
            (at > 0 && now - at < NEWS_MS).then(|| {
                let mut what = day(&v.date);
                if let Some(c) = v.change {
                    what = format!("{what} · {}", moved(r.unit, c));
                }
                let line = Line {
                    name: tr(r.name).into(),
                    place: tr(b).into(),
                    what,
                    value: written(r.unit, v.value),
                    sign: f64::NAN,
                    open: Open::Series(r),
                };
                let times = v.change.zip(v.usual.filter(|u| *u > 0.0));
                (at, times.map_or(0.0, |(c, u)| c.abs() / u), line)
            })
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
    out.into_iter().map(|x| x.2).collect()
}

/// Whether the edge of ten years says something: an amount or an index
/// that only ever grows is always at the top of them.
fn comes_and_goes(r: &Series) -> bool {
    r.view != View::Level || matches!(r.unit, Unit::Pct | Unit::Fine)
}

/// Series higher or lower than nearly all their last ten years, the
/// furthest out first.
pub fn extremes(readings: &Readings) -> Vec<Line> {
    let mut out: Vec<(f64, Line)> = listed(readings)
        .filter(|(_, r, _)| comes_and_goes(r))
        .filter_map(|(b, r, v)| {
            let p = v.percentile?;
            let what = if p >= HIGH {
                trf!("Above {:.0}% of its last ten years", p.floor())
            } else if p <= LOW {
                trf!("Below {:.0}% of its last ten years", (100.0 - p).floor())
            } else {
                return None;
            };
            let line = Line {
                name: tr(r.name).into(),
                place: tr(b).into(),
                what,
                value: written(r.unit, v.value),
                sign: f64::NAN,
                open: Open::Series(r),
            };
            Some(((p - 50.0).abs(), line))
        })
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|x| x.1).collect()
}

impl Changes {
    pub fn of(
        world: Option<&World>,
        board: Option<&Board>,
        readings: Option<&Readings>,
        seen: &Seen,
        now: i64,
    ) -> Changes {
        Changes {
            moves: moves(world, board),
            data: readings.map(|r| data(r, seen, now)).unwrap_or_default(),
            extremes: readings.map(extremes).unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(date: &str, value: f64, percentile: f64) -> Reading {
        Reading {
            date: date.into(),
            value,
            raw: value,
            usual: None,
            change: Some(0.1),
            year: None,
            percentile: Some(percentile),
            range: None,
            since: String::new(),
            spark: Vec::new(),
            late: false,
            daily: false,
        }
    }

    /// A series the edge means something for, and one it doesn't.
    fn two() -> (&'static Series, &'static Series) {
        let all = || {
            specs::Board::ALL
                .into_iter()
                .flat_map(|b| b.groups())
                .flat_map(|g| g.rows)
        };
        (
            all().find(|r| comes_and_goes(r)).unwrap(),
            all().find(|r| !comes_and_goes(r)).unwrap(),
        )
    }

    #[test]
    fn a_usual_day_shrugs_off_one_jump() {
        let mut h: Vec<(i64, f32)> = Vec::new();
        let mut v = 100.0f32;
        for i in 0..100 {
            v *= if i % 2 == 0 { 1.01 } else { 1.0 / 1.01 };
            if i == 50 {
                v *= 0.8;
            }
            h.push((i * 86_400, v));
        }
        assert!((usual_day(&h).unwrap() - 1.0).abs() < 0.02);
        assert_eq!(usual_day(&h[..20]), None, "too few days to say");
        assert_eq!(usual_day(&[]), None);
        let flat: Vec<(i64, f32)> = (0..100).map(|i| (i, 5.0)).collect();
        assert_eq!(usual_day(&flat), None);
    }

    #[test]
    fn only_a_day_out_of_the_ordinary_or_a_record_is_told() {
        let mut w = opentern_data::world::world(true).unwrap();
        w.rows.truncate(3);
        for (i, r) in w.rows.iter_mut().enumerate() {
            // A year swinging between 100 and 101, a percent a day.
            let h: Vec<(i64, f32)> = (0..260).map(|d| (d * 86_400 * 7 / 5, 100.0 + (d % 2) as f32)).collect();
            r.history = h.into();
            r.change[Period::Day.index()] = [0.5, -4.0, 1.5][i];
            r.last = [100.5, 100.4, 102.5][i];
        }
        let m = moves(Some(&w), None);
        assert_eq!(m.len(), 2, "{m:?}");
        assert_eq!(m[0].name, tr(w.rows[1].name));
        assert_eq!(m[0].what, "4.0 times its usual day");
        assert_eq!(m[1].what, "52-week high");
        // A stock's day counts, its record alone doesn't.
        let mut b =
            opentern_data::overview::board(opentern_data::overview::Market::Us, std::path::Path::new("."), true)
                .unwrap();
        b.members.truncate(2);
        for (i, x) in b.members.iter_mut().enumerate() {
            x.history = w.rows[0].history.clone();
            x.change[Period::Day.index()] = [8.0, 1.5][i];
            x.price = 102.5;
        }
        let m = moves(Some(&w), Some(&b));
        assert_eq!(m.len(), 3, "{m:?}");
        assert_eq!(m[0].name, b.members[0].name);
    }

    #[test]
    fn a_reading_is_news_when_a_newer_one_comes_in() {
        let (r, _) = two();
        let mut seen = Seen::default();
        let mut all = Readings::from([(r.id, reading("2026-10-01", 2.0, 50.0))]);
        let note = |s: &mut Seen, all: &Readings, now| s.note(all.iter().map(|(k, v)| (*k, v.date.as_str())), now);
        assert!(note(&mut seen, &all, 1_000));
        assert!(
            data(&all, &seen, 2_000).is_empty(),
            "the first one seen may be weeks old"
        );
        assert!(!note(&mut seen, &all, 2_000));
        all.insert(r.id, reading("2026-11-01", 2.1, 50.0));
        assert!(note(&mut seen, &all, 3_000));
        assert_eq!(data(&all, &seen, 4_000).len(), 1);
        let seen = Seen::from_json(Some(&seen.json()));
        assert_eq!(data(&all, &seen, 4_000).len(), 1, "remembered");
        assert!(data(&all, &seen, 3_000 + NEWS_MS).is_empty(), "old news");
        all.get_mut(r.id).unwrap().daily = true;
        assert!(data(&all, &seen, 4_000).is_empty(), "every day has one");
        assert_eq!(Seen::from_json(Some("nonsense")), Seen::default());
    }

    #[test]
    fn extremes_leave_out_what_always_grows() {
        let (r, grows) = two();
        let all = Readings::from([
            (r.id, reading("2026-11-01", 2.0, 99.6)),
            (grows.id, reading("2026-11-01", 2.0, 99.6)),
        ]);
        let x = extremes(&all);
        assert_eq!(x.len(), 1, "{x:?}");
        assert_eq!(x[0].what, "Above 99% of its last ten years");
        let all = Readings::from([(r.id, reading("2026-11-01", 2.0, 0.4))]);
        assert_eq!(extremes(&all)[0].what, "Below 99% of its last ten years");
        let all = Readings::from([(r.id, reading("2026-11-01", 2.0, 60.0))]);
        assert!(extremes(&all).is_empty());
    }
}
