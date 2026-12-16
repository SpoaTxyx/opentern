//! The historical / economic-cycle database: its own SQLite file
//! (`history.db` in the data folder), separate from settings and from
//! the bar cache, so it can be backed up, exported or one day lifted
//! out of the app without touching anything else. It accumulates: each
//! update adds the observations that are new and keeps the vintage
//! (when a value was published) the source reports.
//!
//! Tables: `series` (the catalogue: source, licence, frequency, units),
//! `observations` (one row per series/period/vintage) and `events`
//! (historical events, kept apart from series and market data).
//! Updates run on a background thread when the app opens, at most
//! twice a day, spaced out; the UI never waits for them.

use crate::fred::{self, Observation};
use crate::provider::{Error, Result};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};

/// How stale the catalogue may get before an automatic update.
const STALE_MS: i64 = 12 * 3_600_000;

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
                ON observations (series_id, date);",
        )
        .map_err(|e| Error::Bad(e.to_string()))?;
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

    /// Registers the FRED catalogue (idempotent; keeps `updated_at`).
    pub fn register_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        for s in fred::CATALOG {
            tx.execute(
                "INSERT INTO series (id, name, source, licence, frequency, units, adjusted)
                 VALUES (?1, ?2, 'FRED', 'FRED terms; cite FRED as source', ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET name=?2, frequency=?3, units=?4, adjusted=?5",
                params![s.id, s.name, s.frequency, s.units, s.adjusted as i64],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)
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

    /// When a series was last updated (ms), 0 if never.
    pub fn updated_at(&self, series_id: &str) -> i64 {
        self.conn
            .query_row("SELECT updated_at FROM series WHERE id = ?1", params![series_id], |r| {
                r.get(0)
            })
            .unwrap_or(0)
    }

    /// The whole database as CSV text (series, date, value, published),
    /// for export: the data is the user's, in a format anything reads.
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

/// Updates the FRED catalogue if it is stale: one spaced request per
/// series, incremental from the newest stored period (minus a year of
/// overlap, so revisions land as new vintages). Runs on the caller's
/// thread — call it from a background one. Returns series updated.
pub fn update_fred(key: &str) -> Result<usize> {
    let mut h = History::open()?;
    h.register_catalog()?;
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
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(date: &str, value: f64, published: Option<&str>) -> Observation {
        Observation {
            date: date.into(),
            value,
            published: published.map(str::to_string),
        }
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
}
