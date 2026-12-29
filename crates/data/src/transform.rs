//! Local transformations of stored history series: year-on-year
//! percent, 3-month annualised percent, and a trailing 10-year
//! z-score / percentile, computed on this computer from the
//! observations already in `history.db`. Nothing is fetched,
//! nothing is stored and nothing is exported: a transformed
//! series exists only while it is charted, so it inherits the
//! origin series' terms exactly — a `personal_only` origin
//! (FRED, BGeometrics, …) stays personal-only and never reaches
//! the CSV export, which only reads stored rows.
//!
//! Syntax: a suffix on any history symbol, e.g.
//! `FRED:CPIAUCSL.YOY` (US CPI inflation), `FRED:PCEPILFE.3MANN`
//! (core PCE, 3-month annualised), `UST:2S10S.Z10Y`,
//! `FRED:BAMLH0A0HYM2.PCTL10Y`. The same suffix works as a
//! formula/ratio leg. Search lists the variants that make sense
//! for each catalogue series' frequency (see
//! `registry::transform_catalog`); typing a suffix by hand is
//! always allowed and simply yields no points when the stored
//! history cannot support it.
//!
//! Honest gaps, no silent interpolation:
//!
//! - `.YOY` / `.3MANN` compare against the latest stored
//!   observation on or before the date 12 / 3 calendar months
//!   earlier, and only when that observation is within the
//!   tolerance for the series' frequency (daily/weekly 10 days,
//!   monthly 20, quarterly 45, annual 60). A missing period
//!   therefore leaves a gap instead of quietly comparing
//!   against an older period. Both values must be usable as a
//!   level (previous > 0, current >= 0); a percent change of a
//!   spread or a rate that crosses zero is not invented.
//! - `.Z10Y` / `.PCTL10Y` use the trailing window of up to 10
//!   calendar years ending at each point (the window is shorter
//!   while the stored history is), need at least 24 observations
//!   in it, and the z-score needs a non-zero standard deviation
//!   (population). The percentile is the share of window
//!   observations at or below the current value, in percent.
//! - Revisions: transformations read each period at its latest
//!   stored vintage, exactly like charting the origin series.
//!   They are not real-time (as-first-published) transforms.

use crate::fred::Observation;

/// One local transformation of a stored series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transform {
    /// Percent change vs 12 months earlier.
    Yoy,
    /// Percent change vs 3 months earlier, annualised (×4 power).
    Ann3m,
    /// Z-score over the trailing up-to-10-year window.
    Z10y,
    /// Percentile (0–100) over the trailing up-to-10-year window.
    Pctl10y,
}

impl Transform {
    pub const ALL: [Transform; 4] = [Transform::Yoy, Transform::Ann3m, Transform::Z10y, Transform::Pctl10y];

    /// The symbol suffix, without the dot (`FRED:CPIAUCSL.YOY`).
    pub fn suffix(self) -> &'static str {
        match self {
            Transform::Yoy => "YOY",
            Transform::Ann3m => "3MANN",
            Transform::Z10y => "Z10Y",
            Transform::Pctl10y => "PCTL10Y",
        }
    }

    /// Short bilingual label for search results and provenance:
    /// Spanish first (the owner's default), English beside it.
    pub fn label(self) -> &'static str {
        match self {
            Transform::Yoy => "variación interanual % / YoY %",
            Transform::Ann3m => "variación 3 meses anualizada % / 3-month annualised %",
            Transform::Z10y => "z-score 10 años / 10-year z-score",
            Transform::Pctl10y => "percentil 10 años / 10-year percentile",
        }
    }

    /// The formula and window, as shown in the chart provenance.
    pub fn formula(self) -> &'static str {
        match self {
            Transform::Yoy => {
                "100 × (x / x 12 months earlier − 1); the earlier value is the \
                 latest stored observation on or before that date, within the \
                 frequency tolerance, never interpolated"
            }
            Transform::Ann3m => {
                "100 × ((x / x 3 months earlier)^4 − 1); the earlier value is the \
                 latest stored observation on or before that date, within the \
                 frequency tolerance, never interpolated"
            }
            Transform::Z10y => {
                "(x − mean) / standard deviation over the trailing window of up \
                 to 10 calendar years ending at each point (minimum 24 \
                 observations; shorter while the stored history is)"
            }
            Transform::Pctl10y => {
                "share of observations at or below x, in percent, over the \
                 trailing window of up to 10 calendar years ending at each \
                 point (minimum 24 observations; shorter while the stored \
                 history is)"
            }
        }
    }

    pub fn units(self) -> &'static str {
        match self {
            Transform::Yoy | Transform::Ann3m => "percent",
            Transform::Z10y => "z-score (standard deviations)",
            Transform::Pctl10y => "percentile (0-100)",
        }
    }

    /// The variants search offers for a series of this frequency.
    /// Percent changes are offered where a level makes them the
    /// usual reading (monthly/quarterly/weekly); daily series
    /// (yields, spreads, fixings) get the window statistics,
    /// whose reading does not depend on the level's sign. Typing
    /// any suffix by hand still works on any stored series.
    pub fn for_frequency(frequency: &str) -> &'static [Transform] {
        match frequency {
            "monthly" | "quarterly" | "weekly" => &Transform::ALL,
            _ => &[Transform::Z10y, Transform::Pctl10y],
        }
    }
}

/// Splits `FRED:CPIAUCSL.YOY` into (`FRED:CPIAUCSL`, Yoy). Only
/// the four known suffixes split, so tickers that legitimately
/// contain a dot (`EOD:SAN.MC`, a perpetual's `.P`) are untouched.
pub fn parse_symbol(id: &str) -> Option<(String, Transform)> {
    let (base, suffix) = id.rsplit_once('.')?;
    if base.is_empty() || !base.contains(':') {
        return None;
    }
    let t = Transform::ALL.into_iter().find(|t| t.suffix() == suffix)?;
    Some((base.to_string(), t))
}

/// Days of slack allowed between the target date (12 / 3 months
/// earlier) and the observation actually compared against, by
/// frequency: enough for weekends and month-end dating, always
/// less than one period, so a missing period is a gap.
pub(crate) fn tolerance_days(frequency: &str) -> i64 {
    match frequency {
        "daily" | "weekly" => 10,
        "quarterly" => 45,
        "annual" => 60,
        _ => 20,
    }
}

/// Applies a transformation to stored observations (oldest first,
/// one per period, as `History::observations` returns them).
/// Points the stored history cannot support are omitted, never
/// filled in.
pub fn apply(obs: &[Observation], frequency: &str, t: Transform) -> Vec<Observation> {
    let pts: Vec<Point> = obs
        .iter()
        .filter_map(|o| {
            let ymd = parse_date(&o.date)?;
            o.value.is_finite().then_some((days(ymd), ymd, o.value, o))
        })
        .collect();
    match t {
        Transform::Yoy => change(&pts, frequency, 12, 1.0),
        Transform::Ann3m => change(&pts, frequency, 3, 4.0),
        Transform::Z10y | Transform::Pctl10y => window(&pts, t),
    }
}

/// One usable stored point: day number, calendar date, value, origin row.
type Point<'a> = (i64, (i64, i64, i64), f64, &'a Observation);

fn change(pts: &[Point], frequency: &str, months: i64, power: f64) -> Vec<Observation> {
    let tol = tolerance_days(frequency);
    let mut out = Vec::new();
    for &(day, ymd, value, o) in pts {
        if value < 0.0 {
            continue;
        }
        let target = days(shift_months(ymd, -months));
        // Latest observation on or before the target date.
        let idx = pts.partition_point(|p| p.0 <= target);
        if idx == 0 {
            continue;
        }
        let (prev_day, _, prev, _) = pts[idx - 1];
        if prev_day < target - tol || prev_day >= day || prev <= 0.0 {
            continue;
        }
        let v = 100.0 * ((value / prev).powf(power) - 1.0);
        if v.is_finite() {
            out.push(Observation {
                date: o.date.clone(),
                value: v,
                published: o.published.clone(),
            });
        }
    }
    out
}

fn window(pts: &[Point], t: Transform) -> Vec<Observation> {
    // Each window is read directly: a daily 10-year window is
    // ~2,600 points, so even a 60-year daily series stays a few
    // tens of millions of steps, once per chart load. (Running
    // sums would carry the rounding of older, larger values.)
    let mut out = Vec::new();
    let mut start = 0usize;
    // Where the value last changed: a window starting there or
    // later never moved, so it has no z-score.
    let mut changed = 0usize;
    for (i, &(_, ymd, value, o)) in pts.iter().enumerate() {
        if i > 0 && pts[i - 1].2 != value {
            changed = i;
        }
        let from = days(shift_months(ymd, -120));
        while start <= i && pts[start].0 <= from {
            start += 1;
        }
        let n = i + 1 - start;
        if n < 24 {
            continue;
        }
        let v = match t {
            Transform::Z10y => {
                if changed <= start {
                    continue;
                }
                let w = &pts[start..=i];
                let mean = w.iter().map(|p| p.2).sum::<f64>() / n as f64;
                let var = w.iter().map(|p| (p.2 - mean).powi(2)).sum::<f64>() / n as f64;
                (value - mean) / var.sqrt()
            }
            _ => {
                let at_or_below = pts[start..=i].iter().filter(|p| p.2 <= value).count();
                100.0 * at_or_below as f64 / n as f64
            }
        };
        if v.is_finite() {
            out.push(Observation {
                date: o.date.clone(),
                value: v,
                published: o.published.clone(),
            });
        }
    }
    out
}

pub(crate) fn parse_date(date: &str) -> Option<(i64, i64, i64)> {
    let mut it = date.split('-');
    let ymd = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    (it.next().is_none() && (1..=12).contains(&ymd.1) && (1..=31).contains(&ymd.2)).then_some(ymd)
}

/// Days from civil (Howard Hinnant's algorithm), as in history.rs.
pub(crate) fn days((y, m, d): (i64, i64, i64)) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The same calendar date `months` earlier/later, clamping the
/// day to the target month (31 Mar − 1 month = 28/29 Feb).
pub(crate) fn shift_months((y, m, d): (i64, i64, i64), months: i64) -> (i64, i64, i64) {
    let total = y * 12 + (m - 1) + months;
    let (ny, nm) = (total.div_euclid(12), total.rem_euclid(12) + 1);
    let leap = ny % 4 == 0 && (ny % 100 != 0 || ny % 400 == 0);
    let last = match nm {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (ny, nm, d.min(last))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(rows: &[(&str, f64)]) -> Vec<Observation> {
        rows.iter()
            .map(|(date, value)| Observation {
                date: date.to_string(),
                value: *value,
                published: None,
            })
            .collect()
    }

    fn monthly(start: (i64, i64), values: &[f64]) -> Vec<Observation> {
        values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let total = start.0 * 12 + (start.1 - 1) + i as i64;
                Observation {
                    date: format!("{:04}-{:02}-01", total / 12, total % 12 + 1),
                    value: *v,
                    published: None,
                }
            })
            .collect()
    }

    #[test]
    fn a_flat_window_has_no_z_score() {
        // A rate held still for years after moving: every window that
        // only sees the flat stretch must stay empty, not show noise.
        let mut values: Vec<f64> = (0..60).map(|i| 3.1 + 0.37 * i as f64).collect();
        values.extend(std::iter::repeat_n(0.1, 200));
        let z = apply(&monthly((1990, 1), &values), "monthly", Transform::Z10y);
        assert!(!z.is_empty());
        assert!(z.iter().all(|o| o.date.as_str() < "2005-01-01"), "{:?}", z.last());
    }

    #[test]
    fn suffixes_split_only_when_known() {
        assert_eq!(
            parse_symbol("FRED:CPIAUCSL.YOY"),
            Some(("FRED:CPIAUCSL".into(), Transform::Yoy))
        );
        assert_eq!(
            parse_symbol("UST:2S10S.Z10Y"),
            Some(("UST:2S10S".into(), Transform::Z10y))
        );
        assert_eq!(parse_symbol("EOD:SAN.MC"), None);
        assert_eq!(parse_symbol("BINANCE:BTCUSDT.P"), None);
        assert_eq!(parse_symbol("FRED:CPIAUCSL"), None);
        assert_eq!(parse_symbol("CPIAUCSL.YOY"), None);
    }

    #[test]
    fn yoy_and_annualised_3m_on_monthly_levels() {
        // 16 months of a level growing exactly 1% a month from 100.
        let values: Vec<f64> = (0..16).map(|i| 100.0 * 1.01f64.powi(i)).collect();
        let o = monthly((2024, 1), &values);
        let yoy = apply(&o, "monthly", Transform::Yoy);
        assert_eq!(yoy.len(), 4);
        assert_eq!(yoy[0].date, "2025-01-01");
        assert!((yoy[0].value - 100.0 * (1.01f64.powi(12) - 1.0)).abs() < 1e-9);
        let ann = apply(&o, "monthly", Transform::Ann3m);
        assert_eq!(ann.len(), 13);
        assert!((ann[0].value - 100.0 * (1.01f64.powi(12) - 1.0)).abs() < 1e-9);
    }

    #[test]
    fn missing_period_is_a_gap_not_an_older_comparison() {
        // Jan-2024 present, Jan-2025 present, but the year-ago
        // month for Feb-2025 (Feb-2024) is missing: no Feb point.
        let mut o = monthly((2024, 1), &[100.0]);
        o.extend(monthly((2024, 3), &[100.0; 10]));
        o.extend(monthly((2025, 1), &[110.0, 110.0]));
        let yoy = apply(&o, "monthly", Transform::Yoy);
        assert_eq!(yoy.len(), 1);
        assert_eq!(yoy[0].date, "2025-01-01");
        assert!((yoy[0].value - 10.0).abs() < 1e-9);
    }

    #[test]
    fn percent_change_needs_a_positive_level() {
        // A spread crossing zero: no invented percent changes.
        let o = monthly((2024, 1), &[-0.5; 12]);
        let mut o2 = o.clone();
        o2.extend(monthly((2025, 1), &[0.5]));
        assert!(apply(&o2, "monthly", Transform::Yoy).is_empty());
    }

    #[test]
    fn z_and_percentile_need_24_points_and_use_the_window() {
        // 24 months at 10, then one at 20: at the last point the
        // window is all 25, percentile 100, z = (20-mean)/sd.
        let mut values = vec![10.0; 24];
        values.push(20.0);
        let o = monthly((2023, 1), &values);
        let z = apply(&o, "monthly", Transform::Z10y);
        // The flat 24 have sd 0 (omitted); only the jump scores.
        assert_eq!(z.len(), 1);
        let mean: f64 = (24.0 * 10.0 + 20.0) / 25.0;
        let var: f64 = (24.0 * 100.0 + 400.0) / 25.0 - mean * mean;
        assert!((z[0].value - (20.0 - mean) / var.sqrt()).abs() < 1e-9);
        let p = apply(&o, "monthly", Transform::Pctl10y);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].value, 100.0);
        // Constant series: percentile is defined, z is not (sd 0)
        // and is omitted rather than shown as 0/NaN.
        let flat = monthly((2023, 1), &[5.0; 30]);
        assert!(apply(&flat, "monthly", Transform::Z10y).is_empty());
        assert_eq!(apply(&flat, "monthly", Transform::Pctl10y).len(), 7);
    }

    #[test]
    fn window_drops_points_older_than_ten_years() {
        // One huge value 11 years before a flat run: by the time
        // the run has 24 points the outlier is out of the window,
        // so the percentile is 100 and not dragged by it.
        let mut o = obs(&[("2010-01-01", 1_000.0)]);
        o.extend(monthly((2021, 2), &[10.0; 24]));
        let p = apply(&o, "monthly", Transform::Pctl10y);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].value, 100.0);
    }

    #[test]
    fn daily_yoy_uses_the_last_stored_day_within_tolerance() {
        // 2024 is a leap year: 2025-03-03 compares to 2024-03-03
        // (a Sunday, absent), so 2024-03-01 (Friday) is used.
        let o = obs(&[("2024-03-01", 100.0), ("2025-03-03", 105.0)]);
        let yoy = apply(&o, "daily", Transform::Yoy);
        assert_eq!(yoy.len(), 1);
        assert!((yoy[0].value - 5.0).abs() < 1e-9);
        // A year-ago value 30 days stale is a gap, not a YoY.
        let o = obs(&[("2024-02-01", 100.0), ("2025-03-03", 105.0)]);
        assert!(apply(&o, "daily", Transform::Yoy).is_empty());
    }
}
