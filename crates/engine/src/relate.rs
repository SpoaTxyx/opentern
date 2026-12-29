//! Two series against each other: how alike they move, and whether one
//! moves before the other. Everything works on months or weeks numbered
//! in a row, so series published on different days line up.
//!
//! - What's compared is how each has changed, not where it stands: two
//!   levels that both grow look related whether they are or not.
//! - Yearly changes share eleven of their twelve months with the next, so
//!   forty years of them aren't 480 separate facts. The margin of chance
//!   widens with how much each series repeats itself (Bartlett's formula)
//!   and, as the best of many lags is picked, it's the 5 % margin for all
//!   of them together.

use std::collections::BTreeMap;

/// Values by month or week number.
pub type Steps = BTreeMap<i64, f64>;

/// Fewer pairs than this say nothing.
pub const LEAST: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Every {
    Month,
    Week,
}

impl Every {
    /// Steps in a year.
    pub fn year(self) -> i64 {
        match self {
            Every::Month => 12,
            Every::Week => 52,
        }
    }

    /// The number of the step a time (ms) falls in. Weeks start on Monday.
    pub fn of(self, ms: i64) -> i64 {
        let day = ms.div_euclid(86_400_000);
        match self {
            Every::Week => (day + 3).div_euclid(7),
            Every::Month => {
                let (y, m) = month(day);
                y * 12 + m - 1
            }
        }
    }

    /// The first day of a step, in days since 1970.
    pub fn day(self, step: i64) -> i64 {
        match self {
            Every::Week => step * 7 - 3,
            Every::Month => first_day(step.div_euclid(12), step.rem_euclid(12) + 1),
        }
    }
}

/// Year and month of a day (Hinnant's `civil_from_days`).
fn month(day: i64) -> (i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m)
}

fn first_day(y: i64, m: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// The last value of each step.
pub fn steps(points: impl Iterator<Item = (i64, f64)>, every: Every) -> Steps {
    points
        .filter(|p| p.1.is_finite())
        .map(|(ms, v)| (every.of(ms), v))
        .collect()
}

/// How each value has changed over `back` steps: as a share of what it
/// was, or the plain difference (for rates, and what can be under 0).
pub fn changes(s: &Steps, back: i64, share: bool) -> Steps {
    s.iter()
        .filter_map(|(k, v)| {
            let before = *s.get(&(k - back))?;
            Some((*k, if share { v / before - 1.0 } else { v - before }))
        })
        .collect()
}

/// `a` with `b` as it was `lag` steps later.
pub fn pairs(a: &Steps, b: &Steps, lag: i64) -> Vec<(i64, f64, f64)> {
    a.iter()
        .filter_map(|(k, x)| Some((*k, *x, *b.get(&(k + lag))?)))
        .collect()
}

/// Pearson's correlation.
pub fn correlation(p: &[(i64, f64, f64)]) -> Option<f64> {
    let n = p.len() as f64;
    if p.len() < 3 {
        return None;
    }
    let (ma, mb) = (
        p.iter().map(|x| x.1).sum::<f64>() / n,
        p.iter().map(|x| x.2).sum::<f64>() / n,
    );
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (_, a, b) in p {
        ab += (a - ma) * (b - mb);
        aa += (a - ma).powi(2);
        bb += (b - mb).powi(2);
    }
    // Rounding leaves crumbs of a flat series: that's no movement.
    let flat = |v: f64, m: f64| v <= 1e-18 * n * m.powi(2).max(1e-12);
    (!flat(aa, ma) && !flat(bb, mb)).then(|| (ab / (aa * bb).sqrt()).clamp(-1.0, 1.0))
}

/// How much `b` moves for each 1 of `a`, and where the line crosses 0.
pub fn line(p: &[(i64, f64, f64)]) -> Option<(f64, f64)> {
    let n = p.len() as f64;
    let (ma, mb) = (
        p.iter().map(|x| x.1).sum::<f64>() / n,
        p.iter().map(|x| x.2).sum::<f64>() / n,
    );
    let aa: f64 = p.iter().map(|x| (x.1 - ma).powi(2)).sum();
    let ab: f64 = p.iter().map(|x| (x.1 - ma) * (x.2 - mb)).sum();
    (aa > 0.0).then(|| (ab / aa, mb - ab / aa * ma))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lag {
    /// Steps by which the first series goes ahead of the second; below 0,
    /// the second goes ahead.
    pub lag: i64,
    pub r: f64,
    pub pairs: usize,
    /// Chance alone stays under this.
    pub chance: f64,
}

impl Lag {
    pub fn clear(&self) -> bool {
        self.r.abs() > self.chance
    }
}

/// How like itself a series is `k` steps later, for the first `most`.
fn echo(s: &Steps, most: i64) -> Vec<f64> {
    (1..=most)
        .map(|k| {
            let p = pairs(s, s, k);
            if p.len() < LEAST / 2 {
                0.0
            } else {
                correlation(&p).unwrap_or(0.0)
            }
        })
        .collect()
}

/// The correlation at every lag up to `most` either way; those with too
/// few pairs are left out.
pub fn scan(a: &Steps, b: &Steps, most: i64) -> Vec<Lag> {
    let n0 = pairs(a, b, 0).len() as i64;
    let far = (n0 / 4).clamp(0, 60);
    let (ea, eb) = (echo(a, far), echo(b, far));
    // Two-sided 5 % for all the lags together (Bonferroni).
    let z = normal_quantile(1.0 - 0.025 / (2 * most + 1) as f64);
    (-most..=most)
        .filter_map(|lag| {
            let p = pairs(a, b, lag);
            let n = p.len();
            if n < LEAST {
                return None;
            }
            let repeats: f64 = ea
                .iter()
                .zip(&eb)
                .enumerate()
                .map(|(k, (x, y))| x * y * (1.0 - (k + 1) as f64 / n as f64).max(0.0))
                .sum();
            let spread = ((1.0 + 2.0 * repeats).max(1.0) / n as f64).sqrt();
            Some(Lag {
                lag,
                r: correlation(&p)?,
                pairs: n,
                chance: (z * spread).min(1.0),
            })
        })
        .collect()
}

/// The strongest lag.
pub fn best(all: &[Lag]) -> Option<Lag> {
    all.iter()
        .copied()
        .max_by(|x, y| x.r.abs().total_cmp(&y.r.abs()).then(y.lag.abs().cmp(&x.lag.abs())))
}

/// The correlation in the older and in the newer half of the pairs: a
/// relation worth trusting is in both.
pub fn halves(p: &[(i64, f64, f64)]) -> Option<(f64, f64)> {
    let (old, new) = p.split_at(p.len() / 2);
    Some((correlation(old)?, correlation(new)?))
}

/// The normal distribution's quantile, by bisection.
fn normal_quantile(q: f64) -> f64 {
    let below = |x: f64| {
        // Abramowitz and Stegun 26.2.17, for x ≥ 0.
        let t = 1.0 / (1.0 + 0.231_641_9 * x);
        let poly =
            t * (0.319_381_530 + t * (-0.356_563_782 + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
        1.0 - (-x * x / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt() * poly
    };
    let (mut lo, mut hi) = (0.0, 8.0);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if below(mid) < q { lo = mid } else { hi = mid }
    }
    lo
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up noise, the same every run.
    fn noise(seed: u64, n: i64) -> Vec<f64> {
        let mut x = seed;
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x % 10_000) as f64 / 10_000.0 - 0.5
            })
            .collect()
    }

    fn series(v: &[f64]) -> Steps {
        v.iter().enumerate().map(|(i, v)| (i as i64, *v)).collect()
    }

    #[test]
    fn months_and_weeks_are_numbered() {
        let day = 86_400_000;
        // 29 February 2024 was a Thursday.
        let ms = 19_782 * day;
        assert_eq!(Every::Month.of(ms), 2024 * 12 + 1);
        assert_eq!(Every::Month.day(2024 * 12 + 1), 19_754);
        let week = Every::Week.of(ms);
        assert_eq!(Every::Week.day(week), 19_779, "Monday the 26th");
        assert_eq!(Every::Month.of(-day), 1969 * 12 + 11);
        let s = steps(
            [(ms, 1.0), (ms + day, 2.0), (ms + 2 * day, 3.0)].into_iter(),
            Every::Month,
        );
        assert_eq!(s.into_iter().collect::<Vec<_>>(), [(24_289, 1.0), (24_290, 3.0)]);
    }

    #[test]
    fn changes_are_shares_or_differences() {
        let s = series(&[100.0, 110.0, 99.0]);
        let c = changes(&s, 1, true);
        assert!((c[&1] - 0.1).abs() < 1e-12 && (c[&2] + 0.1).abs() < 1e-12);
        assert_eq!(changes(&series(&[-1.0, 2.0]), 1, false)[&1], 3.0);
        assert!(changes(&s, 12, true).is_empty());
    }

    #[test]
    fn one_that_goes_ahead_is_found() {
        let (x, e) = (noise(7, 200), noise(99, 200));
        let a = series(&x[..195]);
        // The second does what the first did five steps before, and a bit
        // of its own.
        let b: Steps = (5..200).map(|i| (i, x[i as usize - 5] + 0.5 * e[i as usize])).collect();
        let all = scan(&a, &b, 24);
        let top = best(&all).unwrap();
        assert_eq!(top.lag, 5);
        assert!(top.r > 0.8 && top.clear(), "{top:?}");
        let (old, new) = halves(&pairs(&a, &b, 5)).unwrap();
        assert!(old > 0.7 && new > 0.7);
        assert_eq!(best(&scan(&b, &a, 24)).unwrap().lag, -5);
        let (slope, _) = line(&pairs(&a, &b, 5)).unwrap();
        assert!((slope - 1.0).abs() < 0.15, "{slope}");
    }

    #[test]
    fn unrelated_wandering_series_are_not_called_related() {
        // Yearly changes of random walks look alike by chance; the margin
        // has to know it.
        let mut wrong = 0;
        for seed in 1..=60u64 {
            let walk = |s: u64| {
                let mut sum = 100.0;
                let v: Vec<f64> = noise(s * 7_919 + 13, 240)
                    .iter()
                    .map(|e| {
                        sum += e;
                        sum
                    })
                    .collect();
                changes(&series(&v), 12, true)
            };
            let all = scan(&walk(seed), &walk(seed + 1000), 24);
            wrong += usize::from(best(&all).unwrap().clear());
        }
        assert!(wrong <= 6, "{wrong} of 60 called related");
    }

    #[test]
    fn too_little_says_nothing() {
        let s = series(&noise(3, 20));
        assert!(scan(&s, &s, 24).is_empty());
        assert_eq!(
            correlation(&pairs(&series(&[1.0; 30]), &series(&noise(3, 30)), 0)),
            None
        );
        assert!((normal_quantile(0.975) - 1.96).abs() < 0.001);
    }
}
