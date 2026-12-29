//! Yield curves over time, from the series already in `history.db`: the
//! US Treasury's nominal and real (TIPS) par curves and the euro area's
//! AAA curve. A curve on a date is each tenor's reading on that day or
//! the last business day before it; a tenor that had no reading within a
//! week is left out, never joined over or estimated.

use crate::history::History;
use crate::transform::{days, parse_date};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    #[default]
    Us,
    UsReal,
    Euro,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Us, Kind::UsReal, Kind::Euro];

    /// (series, label, years to maturity), shortest first.
    pub fn tenors(self) -> &'static [(&'static str, &'static str, f32)] {
        match self {
            Kind::Us => &[
                ("UST:1M", "1M", 1.0 / 12.0),
                ("UST:2M", "2M", 2.0 / 12.0),
                ("UST:3M", "3M", 0.25),
                ("UST:4M", "4M", 4.0 / 12.0),
                ("UST:6M", "6M", 0.5),
                ("UST:1Y", "1Y", 1.0),
                ("UST:2Y", "2Y", 2.0),
                ("UST:3Y", "3Y", 3.0),
                ("UST:5Y", "5Y", 5.0),
                ("UST:7Y", "7Y", 7.0),
                ("UST:10Y", "10Y", 10.0),
                ("UST:20Y", "20Y", 20.0),
                ("UST:30Y", "30Y", 30.0),
            ],
            Kind::UsReal => &[
                ("UST:TIPS5Y", "5Y", 5.0),
                ("UST:TIPS7Y", "7Y", 7.0),
                ("UST:TIPS10Y", "10Y", 10.0),
                ("UST:TIPS20Y", "20Y", 20.0),
                ("UST:TIPS30Y", "30Y", 30.0),
            ],
            Kind::Euro => &[
                ("ECB:AAA2Y", "2Y", 2.0),
                ("ECB:AAA10Y", "10Y", 10.0),
                ("ECB:AAA30Y", "30Y", 30.0),
            ],
        }
    }
}

/// Days a tenor may lag the date asked for: a long weekend.
const LAG: i64 = 7;

/// One curve's whole history, a line per tenor.
#[derive(Clone, Debug, Default)]
pub struct Curve {
    pub tenors: Vec<Tenor>,
}

#[derive(Clone, Debug)]
pub struct Tenor {
    pub id: &'static str,
    pub label: &'static str,
    pub years: f32,
    /// (days since 1970, percent), oldest first.
    pub points: Vec<(i64, f64)>,
}

/// A tenor on one date.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub label: &'static str,
    pub years: f32,
    pub value: f64,
}

pub fn read(h: &History, kind: Kind) -> Curve {
    Curve {
        tenors: kind
            .tenors()
            .iter()
            .map(|&(id, label, years)| Tenor {
                id,
                label,
                years,
                points: h
                    .observations(id)
                    .iter()
                    .filter(|o| o.value.is_finite())
                    .filter_map(|o| Some((days(parse_date(&o.date)?), o.value)))
                    .collect(),
            })
            .filter(|t| !t.points.is_empty())
            .collect(),
    }
}

/// The day number of a `YYYY-MM-DD` date.
pub fn day_of(date: &str) -> Option<i64> {
    parse_date(date).map(days)
}

fn at(points: &[(i64, f64)], day: i64) -> Option<f64> {
    let i = points.partition_point(|p| p.0 <= day);
    let p = points.get(i.checked_sub(1)?)?;
    (p.0 >= day - LAG).then_some(p.1)
}

impl Curve {
    /// The newest day any tenor has.
    pub fn last_day(&self) -> Option<i64> {
        self.tenors.iter().filter_map(|t| t.points.last()).map(|p| p.0).max()
    }

    pub fn first_day(&self) -> Option<i64> {
        self.tenors.iter().filter_map(|t| t.points.first()).map(|p| p.0).min()
    }

    /// The curve on `day`, shortest tenor first.
    pub fn on(&self, day: i64) -> Vec<Point> {
        self.tenors
            .iter()
            .filter_map(|t| {
                Some(Point {
                    label: t.label,
                    years: t.years,
                    value: at(&t.points, day)?,
                })
            })
            .collect()
    }

    /// `long` minus `short` on every day both have a reading.
    pub fn spread(&self, short: &str, long: &str) -> Vec<(i64, f64)> {
        let line = |label: &str| self.tenors.iter().find(|t| t.label == label).map(|t| &t.points);
        let (Some(a), Some(b)) = (line(short), line(long)) else {
            return Vec::new();
        };
        let mut i = 0;
        b.iter()
            .filter_map(|&(day, v)| {
                while i < a.len() && a[i].0 < day {
                    i += 1;
                }
                a.get(i).filter(|p| p.0 == day).map(|p| (day, v - p.1))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve() -> Curve {
        let line = |label, years, points: &[(i64, f64)]| Tenor {
            id: "X",
            label,
            years,
            points: points.to_vec(),
        };
        Curve {
            tenors: vec![
                line("2Y", 2.0, &[(100, 4.0), (101, 4.1), (110, 4.5)]),
                line("10Y", 10.0, &[(100, 5.0), (110, 4.4)]),
                // Started later: no invented reading before.
                line("30Y", 30.0, &[(110, 4.6)]),
            ],
        }
    }

    #[test]
    fn a_curve_takes_the_last_reading_within_a_week() {
        let c = curve();
        let values = |day| c.on(day).iter().map(|p| (p.label, p.value)).collect::<Vec<_>>();
        assert_eq!(values(100), [("2Y", 4.0), ("10Y", 5.0)]);
        assert_eq!(values(103), [("2Y", 4.1), ("10Y", 5.0)]);
        assert_eq!(values(108), [("2Y", 4.1)], "the 10-year is eight days old");
        assert_eq!(values(110), [("2Y", 4.5), ("10Y", 4.4), ("30Y", 4.6)]);
        assert!(values(99).is_empty());
        assert_eq!((c.first_day(), c.last_day()), (Some(100), Some(110)));
    }

    #[test]
    fn a_spread_only_uses_days_both_have() {
        let s = curve().spread("2Y", "10Y");
        assert_eq!(s.len(), 2);
        assert_eq!(s[0], (100, 1.0));
        assert!((s[1].1 + 0.1).abs() < 1e-9, "inverted");
        assert!(curve().spread("3M", "10Y").is_empty());
    }

    #[test]
    fn day_numbers_count_from_1970() {
        assert_eq!(day_of("1970-01-02"), Some(1));
        assert_eq!(day_of("2000-01-01"), Some(10_957));
    }
}
