//! The historical / economic-cycle database: its own SQLite file
//! (`history.db` in the data folder), separate from settings and from
//! the bar cache, so it can be backed up, exported or one day lifted
//! out of the app without touching anything else. It accumulates: each
//! update adds the observations that are new and keeps the vintage
//! (when a value was published) the source reports.
//!
//! Tables: `series` (the catalogue: category, original source,
//! licence, frequency, units, note), `observations` (one row per
//! series/period/vintage) and `events` (historical events, kept apart
//! from series and market data). Updates run on a background thread
//! when the app opens, at most twice a day, spaced out; the UI never
//! waits for them.
//!
//! Personal and local: the database is the owner's own, on their
//! computer, for their own analysis. It is not shared, published or
//! redistributed; the CSV export is for the owner's own use.

use crate::europe;
use crate::fred::{self, Observation};
use crate::provider::{Error, Live, Provider, Result};
use opentern_core::{Bar, Symbol, Timeframe};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};

/// How stale the catalogue may get before an automatic update.
const STALE_MS: i64 = 12 * 3_600_000;

/// One point of the Treasury curve: tenor label, years to maturity,
/// yield in percent and the release date it was read from.
#[derive(Clone, Debug, PartialEq)]
pub struct CurvePoint {
    pub label: &'static str,
    pub years: f32,
    pub value: f64,
    pub date: String,
}

/// The tenors the curve is drawn from, shortest first. All five are
/// catalogue series, so the curve fills in with the automatic update.
pub const CURVE_TENORS: &[(&str, &str, f32)] = &[
    ("DGS3MO", "3M", 0.25),
    ("DGS2", "2Y", 2.0),
    ("DGS5", "5Y", 5.0),
    ("DGS10", "10Y", 10.0),
    ("DGS30", "30Y", 30.0),
];

/// Whether a curve is inverted where it matters: the 10-year below
/// the 2-year or below the 3-month bill.
pub fn curve_inverted(points: &[CurvePoint]) -> bool {
    let at = |label: &str| points.iter().find(|p| p.label == label).map(|p| p.value);
    match at("10Y") {
        Some(long) => [at("2Y"), at("3M")].into_iter().flatten().any(|s| long < s),
        None => false,
    }
}

pub struct History {
    conn: Connection,
    path: PathBuf,
}

/// The history database's file: beside the workspace, never inside it.
pub fn path() -> PathBuf {
    opentern_core::data_dir().join("history.db")
}

impl History {
    pub fn open_at(path: &Path) -> Result<History> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::Bad(e.to_string()))?;
        }
        let conn = Connection::open(path).map_err(|e| Error::Bad(e.to_string()))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS series (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                source TEXT NOT NULL,
                licence TEXT NOT NULL,
                frequency TEXT NOT NULL,
                units TEXT NOT NULL,
                adjusted INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS observations (
                series_id TEXT NOT NULL REFERENCES series(id),
                date TEXT NOT NULL,
                value REAL NOT NULL,
                published TEXT,
                fetched_at INTEGER NOT NULL,
                PRIMARY KEY (series_id, date, published)
            );
            CREATE TABLE IF NOT EXISTS events (
                id INTEGER PRIMARY KEY,
                date TEXT NOT NULL,
                title TEXT NOT NULL,
                kind TEXT NOT NULL,
                source TEXT NOT NULL,
                note TEXT NOT NULL DEFAULT ''
            );
            CREATE INDEX IF NOT EXISTS observations_series_date
                ON observations (series_id, date);
            CREATE TABLE IF NOT EXISTS sync_log (
                source TEXT PRIMARY KEY,
                last_try_ms INTEGER NOT NULL DEFAULT 0,
                last_ok_ms INTEGER NOT NULL DEFAULT 0,
                last_error TEXT
            );
            CREATE TABLE IF NOT EXISTS releases (
                date TEXT NOT NULL,
                name TEXT NOT NULL,
                source TEXT NOT NULL,
                PRIMARY KEY (date, name, source)
            );",
        )
        .map_err(|e| Error::Bad(e.to_string()))?;
        // Additive migration: databases from the 16-series catalogue
        // gain the category/note columns in place. Nothing is dropped:
        // series that leave the catalogue keep their rows and every
        // observation already stored; they simply stop updating.
        for (column, ddl) in [
            (
                "category",
                "ALTER TABLE series ADD COLUMN category TEXT NOT NULL DEFAULT ''",
            ),
            ("note", "ALTER TABLE series ADD COLUMN note TEXT NOT NULL DEFAULT ''"),
        ] {
            let has: bool = conn
                .query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('series') WHERE name = ?1",
                    params![column],
                    |r| r.get::<_, i64>(0),
                )
                .map(|n| n > 0)
                .unwrap_or(false);
            if !has {
                conn.execute_batch(ddl).map_err(|e| Error::Bad(e.to_string()))?;
            }
        }
        Ok(History {
            conn,
            path: path.to_path_buf(),
        })
    }

    pub fn open() -> Result<History> {
        History::open_at(&path())
    }

    pub fn file(&self) -> &Path {
        &self.path
    }

    /// Registers the FRED catalogue (idempotent; refreshes metadata,
    /// keeps `updated_at` and every stored observation). Series no
    /// longer in the catalogue are left exactly as they are.
    pub fn register_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        for s in fred::CATALOG {
            tx.execute(
                "INSERT INTO series (id, name, source, licence, frequency, units, adjusted, category, note)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET name=?2, source=?3, licence=?4,
                     frequency=?5, units=?6, adjusted=?7, category=?8, note=?9",
                params![
                    s.id,
                    s.name,
                    s.source,
                    s.licence,
                    s.frequency,
                    s.units,
                    s.adjusted as i64,
                    s.category,
                    s.note
                ],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)
    }

    /// Registers the Europe catalogue (ECB + Eurostat) the same way.
    pub fn register_europe_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        for s in europe::CATALOG {
            tx.execute(
                "INSERT INTO series (id, name, source, licence, frequency, units, adjusted, category, note)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET name=?2, source=?3, licence=?4,
                     frequency=?5, units=?6, adjusted=?7, category=?8, note=?9",
                params![
                    s.id,
                    s.name,
                    s.source,
                    s.licence,
                    s.frequency,
                    s.units,
                    s.adjusted as i64,
                    s.category,
                    s.note
                ],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)
    }

    /// Records a sync attempt for a source (`fred`, `ecb`, …): the
    /// catalogue in Settings derives "connected / error" and the
    /// last-sync date from this, never from a manual mark.
    pub fn record_sync(&mut self, source: &str, ok: bool, error: Option<&str>) {
        let now = crate::provider::now_ms();
        let _ = self.conn.execute(
            "INSERT INTO sync_log (source, last_try_ms, last_ok_ms, last_error)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(source) DO UPDATE SET last_try_ms=?2,
                 last_ok_ms=CASE WHEN ?3 > 0 THEN ?3 ELSE last_ok_ms END,
                 last_error=?4",
            params![source, now, if ok { now } else { 0 }, error],
        );
    }

    /// (last successful sync ms, last error) for a source.
    pub fn sync_status(&self, source: &str) -> (i64, Option<String>) {
        self.conn
            .query_row(
                "SELECT last_ok_ms, last_error FROM sync_log WHERE source = ?1",
                params![source],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or((0, None))
    }

    /// Replaces a source's upcoming-release rows with fresh ones.
    pub fn store_releases(&mut self, source: &str, releases: &[fred::Release]) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        tx.execute("DELETE FROM releases WHERE source = ?1", params![source])
            .map_err(db_err)?;
        for r in releases {
            tx.execute(
                "INSERT OR IGNORE INTO releases (date, name, source) VALUES (?1, ?2, ?3)",
                params![r.date, r.name, source],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)
    }

    /// Upcoming releases from `from` (`YYYY-MM-DD`) on, soonest first.
    pub fn upcoming_releases(&self, from: &str, limit: usize) -> Vec<fred::Release> {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT date, name FROM releases WHERE date >= ?1 ORDER BY date, name LIMIT ?2")
        else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![from, limit as i64], |r| {
            Ok(fred::Release {
                date: r.get(0)?,
                name: r.get(1)?,
            })
        });
        rows.map(|rows| rows.flatten().collect()).unwrap_or_default()
    }

    /// How many series the catalogue table holds (the current
    /// catalogue plus any retired series kept from before).
    pub fn series_count(&self) -> usize {
        self.conn
            .query_row("SELECT COUNT(*) FROM series", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize
    }

    /// Stores observations, keeping every vintage; returns how many
    /// rows were new.
    pub fn store(&mut self, series_id: &str, obs: &[Observation], fetched_at: i64) -> Result<usize> {
        let tx = self.conn.transaction().map_err(db_err)?;
        let mut new = 0;
        for o in obs {
            new += tx
                .execute(
                    "INSERT OR IGNORE INTO observations (series_id, date, value, published, fetched_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![series_id, o.date, o.value, o.published, fetched_at],
                )
                .map_err(db_err)?;
        }
        tx.execute(
            "UPDATE series SET updated_at = ?2 WHERE id = ?1",
            params![series_id, fetched_at],
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(new)
    }

    /// The newest observation of a series (latest period, latest
    /// vintage of it).
    pub fn latest(&self, series_id: &str) -> Option<Observation> {
        self.conn
            .query_row(
                "SELECT date, value, published FROM observations
                 WHERE series_id = ?1 ORDER BY date DESC, published DESC LIMIT 1",
                params![series_id],
                |r| {
                    Ok(Observation {
                        date: r.get(0)?,
                        value: r.get(1)?,
                        published: r.get(2)?,
                    })
                },
            )
            .ok()
    }

    /// The newest observation of the period before the latest one
    /// (its latest vintage), for "change vs previous reading".
    pub fn previous(&self, series_id: &str) -> Option<Observation> {
        let latest = self.latest(series_id)?;
        self.conn
            .query_row(
                "SELECT date, value, published FROM observations
                 WHERE series_id = ?1 AND date < ?2
                 ORDER BY date DESC, published DESC LIMIT 1",
                params![series_id, latest.date],
                |r| {
                    Ok(Observation {
                        date: r.get(0)?,
                        value: r.get(1)?,
                        published: r.get(2)?,
                    })
                },
            )
            .ok()
    }

    /// The US Treasury yield curve from the stored catalogue series:
    /// one point per tenor that has data, shortest first. Official
    /// daily releases (H.15 via FRED), not a live feed.
    pub fn yield_curve(&self) -> Vec<CurvePoint> {
        CURVE_TENORS
            .iter()
            .filter_map(|(id, label, years)| {
                self.latest(id).map(|o| CurvePoint {
                    label,
                    years: *years,
                    value: o.value,
                    date: o.date,
                })
            })
            .collect()
    }

    /// Every period of a series, oldest first, each at its latest
    /// vintage (the value as last published).
    pub fn observations(&self, series_id: &str) -> Vec<Observation> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT date, value, published FROM observations
             WHERE series_id = ?1 ORDER BY date, published",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![series_id], |r| {
            Ok(Observation {
                date: r.get(0)?,
                value: r.get(1)?,
                published: r.get(2)?,
            })
        });
        let mut out: Vec<Observation> = Vec::new();
        if let Ok(rows) = rows {
            for o in rows.flatten() {
                // Ordered by vintage within a date: the last row of a
                // date replaces the earlier ones.
                if out.last().is_some_and(|l: &Observation| l.date == o.date) {
                    *out.last_mut().expect("checked") = o;
                } else {
                    out.push(o);
                }
            }
        }
        out
    }

    /// When a series was last updated (ms), 0 if never.
    pub fn updated_at(&self, series_id: &str) -> i64 {
        self.conn
            .query_row("SELECT updated_at FROM series WHERE id = ?1", params![series_id], |r| {
                r.get(0)
            })
            .unwrap_or(0)
    }

    /// The whole database as CSV text (series, date, value, published),
    /// for the owner's own export and analysis on their computer.
    pub fn export_csv(&self) -> Result<String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT series_id, date, value, COALESCE(published, '')
                 FROM observations ORDER BY series_id, date, published",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(format!(
                    "{},{},{},{}",
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, f64>(2)?,
                    r.get::<_, String>(3)?
                ))
            })
            .map_err(db_err)?;
        let mut out = String::from("series,date,value,published\n");
        for row in rows {
            out.push_str(&row.map_err(db_err)?);
            out.push('\n');
        }
        Ok(out)
    }
}

fn db_err(e: rusqlite::Error) -> Error {
    Error::Bad(format!("history database: {e}"))
}

/// A FRED series as chart bars, from the local historical database:
/// one bar per published period (open = high = low = close = value),
/// so a macro series charts on its own and can be a ratio's leg
/// (`NASDAQ:AAPL/FRED:DGS10`). No network here: the background update
/// keeps `history.db` fresh, and without a FRED key there is simply
/// nothing stored yet, which the error says plainly.
pub struct FredSeries;

fn date_ms(date: &str) -> Option<i64> {
    // "YYYY-MM-DD" at UTC midnight, by civil arithmetic (no timezone:
    // a macro period is a date, not a moment).
    let mut it = date.split('-');
    let (y, m, d): (i64, i64, i64) = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    if it.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400_000)
}

fn obs_bars(obs: &[Observation]) -> Vec<Bar> {
    obs.iter()
        .filter_map(|o| {
            Some(Bar {
                time: date_ms(&o.date)?,
                open: o.value,
                high: o.value,
                low: o.value,
                close: o.value,
                quote_volume: None,
                volume: 0.0,
            })
        })
        .collect()
}

impl FredSeries {
    fn all(&self, sym: &Symbol) -> Result<Vec<Bar>> {
        // FRED series store under their bare id; Europe series under
        // their full symbol (`ECB:DFR`, `ESTAT:HICP_EA`).
        let (key, shown) = if sym.exchange() == "FRED" {
            (sym.ticker().to_string(), sym.id.clone())
        } else {
            (sym.id.clone(), sym.id.clone())
        };
        let h = History::open()?;
        let bars = obs_bars(&h.observations(&key));
        if bars.is_empty() {
            return Err(Error::Bad(format!(
                "{shown} has no stored data yet. The app downloads it by itself \
                 (FRED needs your free key in Settings → Data providers; \
                 ECB and Eurostat need none)."
            )));
        }
        Ok(bars)
    }
}

impl Provider for FredSeries {
    fn natives(&self) -> Vec<Timeframe> {
        ["1D", "1W", "1M"].iter().filter_map(|t| Timeframe::parse(t)).collect()
    }

    fn latest(&self, sym: &Symbol, _tf: Timeframe, n: usize) -> Result<Vec<Bar>> {
        let all = self.all(sym)?;
        Ok(all[all.len().saturating_sub(n)..].to_vec())
    }

    fn since(&self, sym: &Symbol, _tf: Timeframe, start: i64) -> Result<Vec<Bar>> {
        Ok(self.all(sym)?.into_iter().filter(|b| b.time >= start).collect())
    }

    fn before(&self, sym: &Symbol, _tf: Timeframe, end: i64, n: usize) -> Result<Vec<Bar>> {
        let all: Vec<Bar> = self.all(sym)?.into_iter().filter(|b| b.time < end).collect();
        Ok(all[all.len().saturating_sub(n)..].to_vec())
    }

    fn stream(&self, sym: &Symbol, tf: Timeframe, sink: &mut dyn FnMut(Live) -> bool) -> Result<()> {
        // Official releases, not a live feed: show the latest stored
        // value and re-check now and then (the background update may
        // land a new release while the chart is open).
        loop {
            if let Some(b) = self.latest(sym, tf, 1)?.pop()
                && !sink(Live::Bar(b))
            {
                return Ok(());
            }
            for _ in 0..240 {
                std::thread::sleep(std::time::Duration::from_millis(500));
                if !sink(Live::Idle) {
                    return Ok(());
                }
            }
        }
    }
}

/// Updates the FRED catalogue if it is stale: one spaced request per
/// series, incremental from the newest stored period (minus a year of
/// overlap, so revisions land as new vintages). Runs on the caller's
/// thread — call it from a background one. Returns series updated.
pub fn update_fred(key: &str) -> Result<usize> {
    let mut h = History::open()?;
    h.register_catalog()?;
    match update_fred_inner(&mut h, key) {
        Ok(done) => {
            h.record_sync("fred", true, None);
            Ok(done)
        }
        Err(e) => {
            h.record_sync("fred", false, Some(&e.to_string()));
            Err(e)
        }
    }
}

fn update_fred_inner(h: &mut History, key: &str) -> Result<usize> {
    let now = crate::provider::now_ms();
    let mut done = 0;
    for s in fred::CATALOG {
        if now - h.updated_at(s.id) < STALE_MS {
            continue;
        }
        let from = h
            .latest(s.id)
            .map(|o| {
                // A year of overlap catches revisions of recent values.
                let year: i64 = o.date[..4].parse().unwrap_or(1900);
                format!("{}-01-01", year - 1)
            })
            .unwrap_or_default();
        let obs = fred::fetch(key, s.id, &from)?;
        h.store(s.id, &obs, now)?;
        done += 1;
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
    // The release calendar for the next two months, same key. A
    // calendar failure does not fail the data update.
    let today = today_utc(now);
    if let Ok(releases) = fred::fetch_releases(key, &today, &add_days(&today, 60)) {
        let _ = h.store_releases("fred", &releases);
        h.record_sync("fred-calendar", true, None);
    }
    Ok(done)
}

/// Today in UTC as `YYYY-MM-DD`, from epoch milliseconds.
pub fn today_utc(now_ms: i64) -> String {
    // Civil from days (Howard Hinnant's algorithm, inverse of date_ms).
    let days = now_ms.div_euclid(86_400_000);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

fn add_days(date: &str, days: i64) -> String {
    date_ms(date).map_or_else(|| date.to_string(), |ms| today_utc(ms + days * 86_400_000))
}

/// Updates the Europe catalogue (ECB + Eurostat, no key) if stale:
/// one spaced request per series, whole history each time (the
/// replies are small and revisions then simply overwrite). Runs on
/// the caller's thread — call it from a background one. Each source
/// records its own sync result; one failing does not stop the other.
pub fn update_europe() -> Result<usize> {
    let mut h = History::open()?;
    h.register_europe_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    for source in ["ecb", "eurostat"] {
        let mut error: Option<String> = None;
        for s in europe::CATALOG
            .iter()
            .filter(|s| s.id.to_lowercase().starts_with(source) || (source == "eurostat" && s.id.starts_with("ESTAT:")))
        {
            if now - h.updated_at(s.id) < STALE_MS {
                continue;
            }
            match europe::fetch(s) {
                Ok(obs) if !obs.is_empty() => {
                    h.store(s.id, &obs, now)?;
                    done += 1;
                }
                Ok(_) => error = Some(format!("{} returned no observations", s.id)),
                Err(e) => error = Some(e.to_string()),
            }
            std::thread::sleep(std::time::Duration::from_millis(600));
        }
        h.record_sync(source, error.is_none(), error.as_deref());
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    #[test]
    fn fred_observations_become_bars_at_latest_vintage() {
        let dir = std::env::temp_dir().join(format!("opendesk-hist-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut h = History::open_at(&dir.join("history.db")).unwrap();
        h.register_catalog().unwrap();
        let obs = vec![
            Observation {
                date: "2026-01-01".into(),
                value: 4.0,
                published: Some("2026-01-02".into()),
            },
            Observation {
                date: "2026-01-01".into(),
                value: 4.5,
                published: Some("2026-02-01".into()),
            },
            Observation {
                date: "2026-02-01".into(),
                value: 5.0,
                published: Some("2026-02-02".into()),
            },
        ];
        h.store("DGS10", &obs, 1).unwrap();
        let got = h.observations("DGS10");
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].value, 4.5, "latest vintage wins");
        let bars = obs_bars(&got);
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0].close, 4.5);
        assert_eq!(bars[1].time - bars[0].time, 31 * 86_400_000);
        assert_eq!(date_ms("1970-01-01"), Some(0));
        assert_eq!(date_ms("2026-13-01"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    fn obs(date: &str, value: f64, published: Option<&str>) -> Observation {
        Observation {
            date: date.into(),
            value,
            published: published.map(str::to_string),
        }
    }

    #[test]
    fn migrates_from_the_16_series_catalogue_without_losing_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        // A database as the 16-series catalogue left it: no
        // category/note columns, one since-retired series (FEDFUNDS)
        // with observations, one current series already updated.
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE series (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, source TEXT NOT NULL,
                    licence TEXT NOT NULL, frequency TEXT NOT NULL,
                    units TEXT NOT NULL, adjusted INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL DEFAULT 0);
                 CREATE TABLE observations (
                    series_id TEXT NOT NULL REFERENCES series(id), date TEXT NOT NULL,
                    value REAL NOT NULL, published TEXT, fetched_at INTEGER NOT NULL,
                    PRIMARY KEY (series_id, date, published));
                 INSERT INTO series VALUES ('FEDFUNDS', 'Fed funds effective rate',
                    'FRED', 'FRED terms; cite FRED as source', 'monthly', 'percent', 0, 42);
                 INSERT INTO series VALUES ('DGS10', 'US Treasury 10-year yield',
                    'FRED', 'FRED terms; cite FRED as source', 'daily', 'percent', 0, 43);
                 INSERT INTO observations VALUES ('FEDFUNDS', '2026-11-01', 4.1, '2026-12-01', 42);
                 INSERT INTO observations VALUES ('DGS10', '2026-12-01', 4.2, '2026-12-02', 43);",
            )
            .unwrap();
        }
        let mut h = History::open_at(&path).unwrap();
        h.register_catalog().unwrap();
        // 36 current series plus the retired one, kept untouched.
        assert_eq!(h.series_count(), 37);
        assert_eq!(h.latest("FEDFUNDS").unwrap().value, 4.1);
        assert_eq!(h.updated_at("FEDFUNDS"), 42);
        // Current series keep their data and update stamp, and gain
        // the new metadata.
        assert_eq!(h.latest("DGS10").unwrap().value, 4.2);
        assert_eq!(h.updated_at("DGS10"), 43);
        let (category, source): (String, String) = h
            .conn
            .query_row("SELECT category, source FROM series WHERE id = 'BAA10Y'", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(category, "Credit and stress");
        assert!(source.contains("Moody"));
        // Registering again changes nothing.
        h.register_catalog().unwrap();
        assert_eq!(h.series_count(), 37);
    }

    #[test]
    fn stores_vintages_and_exports() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_catalog().unwrap();
        let n = h
            .store("DGS10", &[obs("2026-12-01", 4.1, Some("2026-12-02"))], 100)
            .unwrap();
        assert_eq!(n, 1);
        // Same vintage again: nothing new. A revision: a new row, and
        // the latest reading is the revised one.
        assert_eq!(
            h.store("DGS10", &[obs("2026-12-01", 4.1, Some("2026-12-02"))], 200)
                .unwrap(),
            0
        );
        h.store("DGS10", &[obs("2026-12-01", 4.2, Some("2026-12-15"))], 300)
            .unwrap();
        assert_eq!(h.latest("DGS10").unwrap().value, 4.2);
        assert_eq!(h.updated_at("DGS10"), 300);
        let csv = h.export_csv().unwrap();
        assert!(csv.starts_with("series,date,value,published\n"));
        assert!(csv.contains("DGS10,2026-12-01,4.2,2026-12-15"));
        // The file is its own, separate from settings/cache.
        assert!(h.file().ends_with("history.db"));
    }

    #[test]
    fn sync_log_and_releases_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        assert_eq!(h.sync_status("ecb"), (0, None));
        h.record_sync("ecb", false, Some("503"));
        let (ok, err) = h.sync_status("ecb");
        assert_eq!(ok, 0);
        assert_eq!(err.as_deref(), Some("503"));
        h.record_sync("ecb", true, None);
        let (ok, err) = h.sync_status("ecb");
        assert!(ok > 0 && err.is_none());
        // A later failure keeps the last success date.
        h.record_sync("ecb", false, Some("offline"));
        let (ok2, err) = h.sync_status("ecb");
        assert_eq!(ok2, ok);
        assert_eq!(err.as_deref(), Some("offline"));
        h.store_releases(
            "fred",
            &[
                fred::Release {
                    name: "CPI".into(),
                    date: "2027-01-13".into(),
                },
                fred::Release {
                    name: "Jobs".into(),
                    date: "2027-01-08".into(),
                },
            ],
        )
        .unwrap();
        let up = h.upcoming_releases("2027-01-01", 10);
        assert_eq!(up.len(), 2);
        assert_eq!(up[0].name, "Jobs");
        assert_eq!(today_utc(0), "1970-01-01");
        assert_eq!(add_days("2026-12-17", 60), "2027-02-15");
        // Europe catalogue registers beside FRED's.
        h.register_catalog().unwrap();
        h.register_europe_catalog().unwrap();
        assert_eq!(h.series_count(), 36 + europe::CATALOG.len());
    }

    #[test]
    fn previous_and_yield_curve_read_the_stored_series() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_catalog().unwrap();
        let obs = |date: &str, value: f64| Observation {
            date: date.into(),
            value,
            published: None,
        };
        // DGS10 revised: previous must skip the same period's vintage.
        h.store("DGS10", &[obs("2026-12-15", 4.10), obs("2026-12-16", 4.20)], 1)
            .unwrap();
        h.store(
            "DGS10",
            &[Observation {
                date: "2026-12-16".into(),
                value: 4.25,
                published: Some("2026-12-17".into()),
            }],
            2,
        )
        .unwrap();
        assert_eq!(h.latest("DGS10").unwrap().value, 4.25);
        assert_eq!(h.previous("DGS10").unwrap().value, 4.10);
        assert_eq!(h.previous("DGS2"), None);
        for (id, v) in [("DGS3MO", 4.30), ("DGS2", 4.40), ("DGS5", 4.15), ("DGS30", 4.60)] {
            h.store(id, &[obs("2026-12-16", v)], 1).unwrap();
        }
        let curve = h.yield_curve();
        assert_eq!(curve.len(), 5);
        assert_eq!(curve[0].label, "3M");
        assert_eq!(curve[3].value, 4.25);
        // 10Y under both 2Y and 3M: inverted.
        assert!(curve_inverted(&curve));
        assert!(!curve_inverted(&[]));
    }
}
