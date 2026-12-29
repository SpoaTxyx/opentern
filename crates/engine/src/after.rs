//! What a market did after something happened: the days on which a series
//! fell, rose or crossed a level, and how the market went in the weeks
//! and months that followed, against how it usually goes.
//!
//! - A day counts when the condition starts to hold, and at least a month
//!   after the last one: a crash is one event, not twenty.
//! - A monthly figure is dated on the first of its month and comes out
//!   weeks after it ends. Counting from its date would be knowing it
//!   early, so slow series count from about when they're published.
//! - To tell what's more than luck, the same days are moved together all
//!   along the history: that keeps how they bunch up, which picking days
//!   at random wouldn't.

use std::collections::BTreeMap;

/// Values by day since 1970.
pub type Days = BTreeMap<i64, f64>;

/// Calendar days looked at after each event.
pub const TERMS: [i64; 5] = [7, 30, 91, 182, 365];
/// Days before the event on the path.
pub const BEFORE: i64 = 30;
/// Events closer than this are one.
const APART: i64 = 30;
/// A gap in the prices longer than this has no price.
const STALE: i64 = 10;
/// Fewer events than this say nothing.
pub const LEAST: usize = 5;
/// How many places the events are moved to.
const MOVES: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Falls, or rises, at least so much over a number of days.
    Falls,
    Rises,
    /// Crosses a level, from below or from above.
    Above,
    Below,
}

/// The value on a day, or the last one before it if it's recent.
fn at(s: &Days, day: i64, stale: i64) -> Option<f64> {
    s.range(day - stale..=day).next_back().map(|x| *x.1)
}

/// How much later than its date a series is known, by how often it comes
/// out: half as much again as its own spacing for monthly and slower
/// ones, a week for weekly ones.
pub fn delay(s: &Days) -> i64 {
    match spacing(s) {
        0..=4 => 0,
        5..=20 => 7,
        n => n * 3 / 2,
    }
}

/// The usual days between one value and the next.
fn spacing(s: &Days) -> i64 {
    let k: Vec<i64> = s.keys().copied().collect();
    let mut d: Vec<i64> = k.windows(2).map(|w| w[1] - w[0]).collect();
    d.sort_unstable();
    d.get(d.len() / 2).copied().unwrap_or(1)
}

/// The days it happened, as they could be known.
pub fn events(s: &Days, when: When, amount: f64, over: i64, share: bool) -> Vec<i64> {
    let (late, stale) = (delay(s), STALE.max(spacing(s) * 2));
    let mut held = true;
    let mut out: Vec<i64> = Vec::new();
    for (day, v) in s {
        let change = || {
            let before = at(s, day - over, stale)?;
            Some(if share { v / before - 1.0 } else { v - before })
        };
        let holds = match when {
            When::Falls => change().map(|c| c <= -amount),
            When::Rises => change().map(|c| c >= amount),
            When::Above => Some(*v > amount),
            When::Below => Some(*v < amount),
        };
        let Some(holds) = holds else { continue };
        if holds && !held && out.last().is_none_or(|l| day + late - l >= APART) {
            out.push(day + late);
        }
        held = holds;
    }
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Term {
    pub days: i64,
    /// Events with that long after them.
    pub times: usize,
    /// Share of them that ended higher.
    pub up: f64,
    pub median: f64,
    pub best: f64,
    pub worst: f64,
    /// What any day would have given: the median and the share higher.
    pub usual: f64,
    pub usual_up: f64,
    /// How often the same days moved elsewhere give a median as far from
    /// the usual.
    pub luck: f64,
}

impl Term {
    pub fn clear(&self) -> bool {
        self.times >= LEAST && self.luck < 0.05
    }
}

/// One day of the path, as change from the event's: the middle one, the
/// lower and upper quarters, and the usual one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub day: i64,
    pub low: f64,
    pub mid: f64,
    pub high: f64,
    pub usual: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    pub day: i64,
    /// Change over each of `TERMS`.
    pub after: [Option<f64>; 5],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Study {
    /// Newest first.
    pub events: Vec<Event>,
    pub terms: Vec<Term>,
    pub path: Vec<Step>,
}

/// The value at a share of the way through sorted values.
fn part(sorted: &[f64], q: f64) -> f64 {
    let x = q * (sorted.len() - 1) as f64;
    let (i, f) = (x.floor() as usize, x.fract());
    let next = sorted.get(i + 1).copied().unwrap_or(sorted[i]);
    sorted[i] + (next - sorted[i]) * f
}

fn sorted(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v
}

/// How `market` went after each of `days`. `share`: changes as a share of
/// its price, else plain differences.
pub fn study(market: &Days, days: &[i64], share: bool) -> Study {
    let (Some((first, _)), Some((last, _))) = (market.first_key_value(), market.last_key_value()) else {
        return Study::default();
    };
    let stale = STALE.max(spacing(market) * 2);
    let moved = |from: i64, by: i64| -> Option<f64> {
        if from + by > *last {
            return None;
        }
        let (a, b) = (at(market, from, stale)?, at(market, from + by, stale)?);
        Some(if share { b / a - 1.0 } else { b - a })
    };
    let days: Vec<i64> = days.iter().copied().filter(|d| (first..=last).contains(&d)).collect();
    if days.is_empty() {
        return Study::default();
    }
    let all: Vec<i64> = market.keys().copied().collect();
    let events: Vec<Event> = days
        .iter()
        .rev()
        .map(|d| Event {
            day: *d,
            after: TERMS.map(|t| moved(*d, t)),
        })
        .collect();
    let terms = TERMS
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let got = sorted(events.iter().filter_map(|e| e.after[i]).collect());
            // Every day of the history that has that long after it.
            let any: Vec<f64> = all.iter().filter_map(|d| moved(*d, *t)).collect();
            if got.is_empty() || any.is_empty() {
                return Term {
                    days: *t,
                    luck: 1.0,
                    ..Default::default()
                };
            }
            let usual = part(&sorted(any.clone()), 0.5);
            let median = part(&got, 0.5);
            // Where the events fall among those days.
            let places: Vec<usize> = days
                .iter()
                .filter(|d| moved(**d, *t).is_some())
                .map(|d| all.partition_point(|x| x < d).min(any.len() - 1))
                .collect();
            let far = (median - usual).abs();
            let tries = MOVES.min(any.len());
            let hits = (0..tries)
                .filter(|k| {
                    let by = k * any.len() / tries;
                    let v = places.iter().map(|p| any[(p + by) % any.len()]).collect();
                    (part(&sorted(v), 0.5) - usual).abs() >= far - 1e-12
                })
                .count();
            Term {
                days: *t,
                times: got.len(),
                up: got.iter().filter(|v| **v > 0.0).count() as f64 / got.len() as f64,
                median,
                best: got[got.len() - 1],
                worst: got[0],
                usual,
                usual_up: any.iter().filter(|v| **v > 0.0).count() as f64 / any.len() as f64,
                luck: hits as f64 / tries as f64,
            }
        })
        .collect();
    // Only events with the whole year after them, so the line doesn't
    // jump where one drops out; all of them when none has.
    let far = TERMS[4];
    let whole: Vec<i64> = days.iter().copied().filter(|d| moved(*d, far).is_some()).collect();
    let on = if whole.is_empty() { &days } else { &whole };
    let sample: Vec<i64> = all.iter().copied().step_by((all.len() / 1500).max(1)).collect();
    let path = (-BEFORE..=far)
        .step_by(3)
        .filter_map(|by| {
            let v = sorted(on.iter().filter_map(|d| moved(*d, by)).collect());
            let u = sorted(sample.iter().filter_map(|d| moved(*d, by)).collect());
            (!v.is_empty() && !u.is_empty()).then(|| Step {
                day: by,
                low: part(&v, 0.25),
                mid: part(&v, 0.5),
                high: part(&v, 0.75),
                usual: part(&u, 0.5),
            })
        })
        .collect();
    Study { events, terms, path }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(f: impl Fn(i64) -> f64, n: i64) -> Days {
        (0..n).map(|d| (d, f(d))).collect()
    }

    #[test]
    fn a_fall_is_one_event_when_it_starts() {
        // Down 10 % in a day on day 100, flat after.
        let s = series(|d| if d < 100 { 100.0 } else { 90.0 }, 300);
        assert_eq!(events(&s, When::Falls, 0.05, 7, true), [100]);
        assert!(events(&s, When::Falls, 0.11, 7, true).is_empty());
        assert_eq!(events(&s, When::Below, 95.0, 7, true), [100]);
        assert!(events(&s, When::Above, 95.0, 7, true).is_empty(), "it began above");
        // In points.
        assert_eq!(events(&s, When::Falls, 10.0, 7, false), [100]);
        // In and out within a month is the same event.
        let s = series(|d| if d % 10 < 5 { 100.0 } else { 90.0 }, 60);
        assert_eq!(events(&s, When::Below, 95.0, 7, true), [5, 35]);
    }

    #[test]
    fn monthly_figures_count_from_when_they_are_known() {
        let s: Days = (0..24).map(|m| (m * 30, if m < 12 { 4.0 } else { 6.0 })).collect();
        assert_eq!(delay(&s), 45);
        assert_eq!(events(&s, When::Above, 5.0, 30, false), [12 * 30 + 45]);
        assert_eq!(delay(&series(|_| 1.0, 30)), 0);
    }

    #[test]
    fn what_followed_is_set_against_the_usual() {
        // Up 1 a day for the thirty days after every hundredth, flat the
        // rest: after those days it always rises.
        let rises = |d: i64| (d.div_euclid(100) * 30 + d.rem_euclid(100).min(30)) as f64;
        let m = series(|d| 1000.0 + rises(d), 4000);
        let days: Vec<i64> = (1..39).map(|k| k * 100).collect();
        let s = study(&m, &days, false);
        let month = s.terms[1];
        assert_eq!((month.times, month.median, month.up), (38, 30.0, 1.0));
        assert!(month.usual < 15.0 && month.clear(), "{month:?}");
        // A year holds the same rises wherever it starts.
        assert!(!s.terms[4].clear(), "{:?}", s.terms[4]);
        assert_eq!(s.events[0].day, 3800);
        assert_eq!(s.events[0].after[4], None, "less than a year ago");
        let day = s.path.iter().find(|p| p.day == 0).unwrap();
        assert_eq!((day.mid, day.usual), (0.0, 0.0));
        assert_eq!(study(&m, &[], false), Study::default());
    }

    #[test]
    fn days_picked_for_no_reason_are_seldom_called_clear() {
        let mut x = 88_172_645_463_325_252u64;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut wrong = 0;
        for _ in 0..40 {
            let mut v = 100.0;
            let m: Days = (0..3000)
                .map(|d| {
                    v *= 1.0 + ((next() % 1000) as f64 / 1000.0 - 0.5) / 50.0;
                    (d, v)
                })
                .collect();
            let mut days: Vec<i64> = (0..20).map(|_| (next() % 2600) as i64).collect();
            days.sort_unstable();
            wrong += usize::from(study(&m, &days, true).terms[1].clear());
        }
        assert!(wrong <= 6, "{wrong} of 40");
    }
}
