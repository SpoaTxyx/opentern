//! What a board of series shows for each one, read from `history.db`
//! and nothing else: the latest value in the reading people actually
//! follow (a price index as its yearly change, payrolls as the monthly
//! one), how it moved since the previous reading and since a year ago,
//! where it stands in its last ten years, and a small line of the last
//! five. Nothing is fetched and nothing is stored.
//!
//! Gaps stay gaps: with no reading close to a year ago there is no
//! yearly change, and with fewer than 24 readings no percentile.

use crate::fred::Observation;
use crate::history::History;
use crate::transform::{self, Transform, days, parse_date, shift_months};

/// How a series is read on the board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// As published.
    #[default]
    Level,
    /// Percent change over a year (`.YOY`).
    Yoy,
    /// The change since the previous reading, in its own units.
    Step,
}

/// One series on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub date: String,
    pub value: f64,
    /// The latest value as published, whatever the view shows.
    pub raw: f64,
    /// Since the previous reading.
    pub change: Option<f64>,
    /// Since the reading a year earlier.
    pub year: Option<f64>,
    /// How much it moves from one reading to the next, either way: the
    /// middle of the last five years' changes.
    pub usual: Option<f64>,
    /// The share of the last ten years' readings below this one, those
    /// equal to it counting half (0-100): a rate that hardly ever leaves
    /// zero stands in the middle there, not at the top.
    pub percentile: Option<f64>,
    /// The lowest and highest of those ten years.
    pub range: Option<(f64, f64)>,
    /// The first reading's date those ten years really start at.
    pub since: String,
    /// The last five years, at most `SPARK` points, oldest first.
    pub spark: Vec<f32>,
    /// The newest reading is older than its frequency explains.
    pub late: bool,
    /// The series has a reading every day.
    pub daily: bool,
}

const SPARK: usize = 64;
/// Changes needed before their middle says anything.
const USUAL: usize = 8;
/// Readings a percentile needs (as `Transform::Pctl10y`).
const ENOUGH: usize = 24;

/// Where a chart symbol's readings are stored: FRED under its bare id,
/// everything else under the full symbol.
pub fn key(symbol: &str) -> &str {
    symbol.strip_prefix("FRED:").unwrap_or(symbol)
}

/// The same figures from the office that publishes them, for a FRED
/// series: what a board shows while there is no FRED key.
pub fn stand_in(symbol: &str) -> Option<&'static str> {
    Some(match symbol.strip_prefix("FRED:")? {
        "CPIAUCSL" => "BLS:CPI",
        "CPILFESL" => "BLS:CPI_CORE",
        "CUSR0000SAH1" => "BLS:CPI_SHELTER",
        "PPIFID" => "BLS:PPI",
        "IR" => "BLS:IMPORT_PRICES",
        "UNRATE" => "BLS:UNEMPLOYMENT",
        "U6RATE" => "BLS:U6",
        "CIVPART" => "BLS:PARTICIPATION",
        "EMRATIO" => "BLS:EMPLOYMENT_RATIO",
        "UEMPMEAN" => "BLS:WEEKS_UNEMPLOYED",
        "PAYEMS" => "BLS:PAYROLLS",
        "MANEMP" => "BLS:PAYROLLS_FACTORY",
        "TEMPHELPS" => "BLS:PAYROLLS_TEMP",
        "CES0500000003" => "BLS:EARNINGS",
        "AWHAETP" => "BLS:HOURS",
        "JTSJOL" => "BLS:OPENINGS",
        "JTSQUR" => "BLS:QUITS",
        "JTSLDR" => "BLS:LAYOFFS",
        "DGS3MO" => "UST:3M",
        "DGS2" => "UST:2Y",
        "DGS5" => "UST:5Y",
        "DGS10" => "UST:10Y",
        "DGS30" => "UST:30Y",
        "DFII5" => "UST:TIPS5Y",
        "DFII10" => "UST:TIPS10Y",
        "DFII30" => "UST:TIPS30Y",
        "T10Y2Y" => "UST:2S10S",
        "T10Y3M" => "UST:3M10Y",
        "T5YIE" => "UST:BE5Y",
        "T10YIE" => "UST:BE10Y",
        _ => return None,
    })
}

/// The chart symbol that draws what the board shows.
pub fn chart_symbol(symbol: &str, view: View) -> String {
    match view {
        View::Yoy => format!("{symbol}.{}", Transform::Yoy.suffix()),
        View::Level | View::Step => symbol.to_string(),
    }
}

/// Reads one series from the database, as of `today` (`YYYY-MM-DD`).
pub fn read(h: &History, symbol: &str, view: View, today: &str) -> Option<Reading> {
    let now = parse_date(today)?;
    // Ten years, and one more for the yearly change to start from.
    let (y, m, d) = shift_months(now, -12 * 11 - 2);
    let obs = h.observations_since(key(symbol), &format!("{y:04}-{m:02}-{d:02}"));
    reading(&obs, &h.frequency(key(symbol)), view, today)
}

/// `read` on observations already loaded (oldest first, one per period).
pub fn reading(obs: &[Observation], frequency: &str, view: View, today: &str) -> Option<Reading> {
    let shown: Vec<Observation> = match view {
        View::Level => obs.to_vec(),
        View::Yoy => transform::apply(obs, frequency, Transform::Yoy),
        View::Step => obs
            .windows(2)
            .map(|w| Observation {
                date: w[1].date.clone(),
                value: w[1].value - w[0].value,
                published: w[1].published.clone(),
            })
            .collect(),
    };
    let pts: Vec<(i64, f64, &str)> = shown
        .iter()
        .filter(|o| o.value.is_finite())
        .filter_map(|o| Some((days(parse_date(&o.date)?), o.value, o.date.as_str())))
        .collect();
    let &(day, value, date) = pts.last()?;
    let ymd = parse_date(date)?;
    let back = |months: i64| days(shift_months(ymd, -months));

    let ten = &pts[pts.partition_point(|p| p.0 <= back(120))..];
    // Half of the ties count below, so a flag that is nearly always zero
    // reads as the middle, not as a record.
    let percentile = (ten.len() >= ENOUGH).then(|| {
        let below = ten.iter().filter(|p| p.1 < value).count() as f64;
        let same = ten.iter().filter(|p| p.1 == value).count() as f64;
        100.0 * (below + same / 2.0) / ten.len() as f64
    });
    let range = percentile.is_some().then(|| {
        ten.iter()
            .fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)))
    });
    // The reading on or just before the same day last year.
    let year = pts[..pts.partition_point(|p| p.0 <= back(12))]
        .last()
        .filter(|p| p.0 >= back(12) - transform::tolerance_days(frequency))
        .map(|p| value - p.1);

    let five = &pts[pts.partition_point(|p| p.0 < back(60))..];
    let mut moves: Vec<f64> = five.windows(2).map(|w| (w[1].1 - w[0].1).abs()).collect();
    moves.sort_by(f64::total_cmp);
    let usual = (moves.len() >= USUAL).then(|| moves[moves.len() / 2]);
    let step = (five.len().saturating_sub(1)) as f64 / (SPARK - 1) as f64;
    let spark = if five.len() <= SPARK {
        five.iter().map(|p| p.1 as f32).collect()
    } else {
        (0..SPARK)
            .map(|i| five[(i as f64 * step).round() as usize].1 as f32)
            .collect()
    };
    let allowed = match frequency {
        "daily" => 10,
        "weekly" => 21,
        "monthly" => 100,
        "quarterly" => 230,
        // A year is dated on its first day and comes out the summer after.
        "annual" => 930,
        _ => 550,
    };
    Some(Reading {
        date: date.to_string(),
        value,
        raw: obs.last()?.value,
        change: pts.len().checked_sub(2).map(|i| value - pts[i].1),
        year,
        usual,
        percentile,
        range,
        since: ten.first().map(|p| p.2.to_string()).unwrap_or_default(),
        spark,
        late: parse_date(today).is_some_and(|t| days(t) - day > allowed),
        daily: frequency == "daily",
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_stand_in_is_the_same_kind_of_series() {
        // Same rhythm and both percents or both not: a board's row is
        // written the same whichever of the two it reads.
        let dir = tempfile::tempdir().unwrap();
        let mut h = crate::history::History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_catalog().unwrap();
        h.register_treasury_catalog().unwrap();
        h.register_bls_catalog().unwrap();
        let mut n = 0;
        for s in crate::fred::CATALOG {
            let Some(other) = super::stand_in(&format!("FRED:{}", s.id)) else {
                continue;
            };
            n += 1;
            assert!(!h.frequency(other).is_empty(), "{other} isn't a stored series");
            assert_eq!(h.frequency(s.id), h.frequency(other), "{} and {other}", s.id);
        }
        assert_eq!(n, 30);
    }

    use super::*;

    fn monthly(from: (i64, i64), values: impl IntoIterator<Item = f64>) -> Vec<Observation> {
        values
            .into_iter()
            .enumerate()
            .map(|(i, value)| {
                let n = from.0 * 12 + from.1 - 1 + i as i64;
                Observation {
                    date: format!("{:04}-{:02}-01", n / 12, n % 12 + 1),
                    value,
                    published: None,
                }
            })
            .collect()
    }

    #[test]
    fn a_rate_shows_its_level_its_moves_and_its_place_in_ten_years() {
        // 2014-01 to 2025-12, rising by 1 a month.
        let obs = monthly((2014, 1), (0..144).map(f64::from));
        let r = reading(&obs, "monthly", View::Level, "2026-01-15").unwrap();
        assert_eq!((r.date.as_str(), r.value), ("2025-12-01", 143.0));
        assert_eq!((r.change, r.year, r.usual), (Some(1.0), Some(12.0), Some(1.0)));
        assert!(r.percentile.unwrap() > 99.0);
        // Ten years ending at the reading, not the whole history.
        assert_eq!(r.since, "2016-01-01");
        assert_eq!(r.range, Some((24.0, 143.0)));
        assert_eq!(r.spark.len(), 61);
        assert_eq!(r.spark.last(), Some(&143.0));
        assert!(!r.late);
        assert!(reading(&obs, "monthly", View::Level, "2026-06-15").unwrap().late);
        // Nearly always zero, and zero now: the middle, not the top.
        let flag = monthly((2016, 1), (0..120).map(|i| f64::from(u8::from((50..54).contains(&i)))));
        let r = reading(&flag, "monthly", View::Level, "2026-01-15").unwrap();
        assert!((40.0..50.0).contains(&r.percentile.unwrap()), "{r:?}");
    }

    #[test]
    fn an_index_reads_as_its_yearly_change_and_payrolls_as_the_monthly_one() {
        let obs = monthly((2020, 1), (0..60).map(|i| 100.0 * 1.02f64.powf(f64::from(i) / 12.0)));
        let r = reading(&obs, "monthly", View::Yoy, "2025-01-10").unwrap();
        assert!((r.value - 2.0).abs() < 1e-9, "{r:?}");
        assert!(r.change.unwrap().abs() < 1e-9);
        assert_eq!(chart_symbol("FRED:CPIAUCSL", View::Yoy), "FRED:CPIAUCSL.YOY");

        let jobs = monthly((2025, 1), [1000.0, 1150.0, 1130.0]);
        let r = reading(&jobs, "monthly", View::Step, "2025-04-04").unwrap();
        assert_eq!((r.value, r.change), (-20.0, Some(-170.0)));
        assert_eq!(chart_symbol("FRED:PAYEMS", View::Step), "FRED:PAYEMS");
    }

    #[test]
    fn what_the_history_cannot_support_stays_empty() {
        let few = monthly((2025, 1), [1.0, 2.0, 3.0]);
        let r = reading(&few, "monthly", View::Level, "2025-04-01").unwrap();
        assert_eq!((r.year, r.percentile, r.range), (None, None, None));
        // A hole where last year's reading should be: no yearly change.
        let mut holed = monthly((2023, 1), (0..36).map(f64::from));
        holed.retain(|o| !o.date.starts_with("2024-1"));
        let r = reading(&holed, "monthly", View::Level, "2026-01-01").unwrap();
        assert_eq!(r.date, "2025-12-01");
        assert_eq!(r.year, None);
        assert!(reading(&[], "monthly", View::Level, "2025-01-01").is_none());
        assert!(reading(&few[..1], "monthly", View::Yoy, "2025-01-01").is_none());
    }

    #[test]
    fn long_daily_histories_draw_a_short_line_that_ends_today() {
        let obs: Vec<Observation> = (0..4000)
            .map(|i| {
                let n = 730_000 + i;
                // Any strictly rising valid dates do: 28 days a month.
                let (m, d) = (n / 28, n % 28 + 1);
                Observation {
                    date: format!("{:04}-{:02}-{d:02}", m / 12, m % 12 + 1),
                    value: i as f64,
                    published: None,
                }
            })
            .collect();
        let last = obs.last().unwrap().date.clone();
        let r = reading(&obs, "daily", View::Level, &last).unwrap();
        assert_eq!(r.spark.len(), SPARK);
        assert_eq!(r.spark.last(), Some(&3999.0));
        assert!(r.spark.is_sorted());
    }
}
