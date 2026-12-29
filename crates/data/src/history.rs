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

use crate::bis;
use crate::bls;
use crate::central_banks;
use crate::cot;
use crate::cryptoquant;
use crate::defi;
use crate::deribit;
use crate::eia;
use crate::europe;
use crate::factors;
use crate::fear_greed;
use crate::fiscaldata;
use crate::fred::{self, Observation};
use crate::growthepie;
use crate::housing;
use crate::imf;
use crate::japan;
use crate::nyfed;
use crate::oecd;
use crate::ofr;
use crate::onchain;
use crate::provider::{Error, Live, Provider, Result};
use crate::psd;
use crate::risk;
use crate::treasury;
use crate::world_bank;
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
    migration_error: Option<String>,
}

/// The additive `od_*` v1.1 schema (31 tables + 7 views beside the
/// legacy ones; catalogue backfill included). Applied in one
/// transaction; legacy observations are then copied into
/// `od_observation` by `backfill_od_observations`.
const OD_V1_1_SQL: &str = include_str!("history_od_v1_1.sql");

/// The history database's file: beside the workspace, never inside it.
pub fn path() -> PathBuf {
    opentern_core::data_dir().join("history.db")
}

impl History {
    pub fn open_at(path: &Path) -> Result<History> {
        // Every source updates on its own thread at launch: one at a
        // time creates or migrates the file, the rest find it done.
        static OPENING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _opening = OPENING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::Bad(e.to_string()))?;
        }
        let existed = std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false);
        let mut conn = Connection::open(path).map_err(|e| Error::Bad(e.to_string()))?;
        conn.busy_timeout(std::time::Duration::from_secs(30))
            .map_err(|e| Error::Bad(e.to_string()))?;
        // A transaction that reads first and writes later fails at once,
        // without waiting, if another thread wrote in between: take the
        // write turn from the start, so sources queue instead.
        conn.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let _ = conn.pragma_update(None, "foreign_keys", "ON");
        // Additive od_* v1.1 migration, pending until od_schema_meta
        // says 1.1, then the one-time backfill of legacy observations
        // into od_observation, pending until its marker is set. A
        // pre-existing database is copied first (dated VACUUM INTO
        // beside it, earlier copies kept); if the copy, the migration
        // or the backfill fails, the app still opens on the legacy
        // tables untouched and the error is recorded, never a
        // half-migrated database (each step is one transaction, and
        // a failed backfill is retried on the next open).
        let od_pending = od_schema_version(&conn).as_deref() != Some("1.1");
        let backfill_pending = !od_pending && !od_backfill_done(&conn);
        let mut migration_error: Option<String> = None;
        if (od_pending || backfill_pending)
            && existed
            && let Err(e) = backup_before_migration(&conn, path)
        {
            migration_error = Some(format!("history backup before migration: {e}"));
        }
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
            CREATE TABLE IF NOT EXISTS manual_observations (
                series_id TEXT NOT NULL,
                date TEXT NOT NULL,
                value REAL NOT NULL,
                note TEXT NOT NULL DEFAULT '',
                entered_at INTEGER NOT NULL,
                PRIMARY KEY (series_id, date)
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
        if od_pending
            && migration_error.is_none()
            && let Err(e) = migrate_od_v1_1(&mut conn)
        {
            migration_error = Some(e);
        }
        // One-time copy of the legacy observations into
        // od_observation (Europe duplicates deduplicated, FRED
        // vintages all kept); afterwards `store` keeps the two in
        // step, so this never runs again once its marker is set.
        if migration_error.is_none()
            && od_schema_version(&conn).as_deref() == Some("1.1")
            && !od_backfill_done(&conn)
            && let Err(e) = backfill_od_on_open(&mut conn)
        {
            migration_error = Some(format!("od_observation backfill: {e}"));
        }
        let mut history = History {
            conn,
            path: path.to_path_buf(),
            migration_error,
        };
        if od_pending || history.migration_error.is_some() {
            let error = history.migration_error.clone();
            history.record_sync("history-migration", error.is_none(), error.as_deref());
        }
        Ok(history)
    }

    pub fn open() -> Result<History> {
        History::open_at(&path())
    }

    pub fn file(&self) -> &Path {
        &self.path
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// Why the od_* v1.1 migration or the od_observation backfill
    /// did not apply on open, if either failed; the legacy database
    /// stays fully usable meanwhile.
    pub fn migration_error(&self) -> Option<&str> {
        self.migration_error.as_deref()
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
        sync_od_catalog(&tx, fred::CATALOG.iter().map(|s| s.id).collect(), &["fred"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the Europe catalogue (ECB, Eurostat, INE and
    /// Banco de España) the same way, seeding the INE/BdE source
    /// rows first like the on-chain ones.
    pub fn register_europe_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_spain_sources(&tx)?;
        insert_housing_rows(&tx, |s| s.feed.source_id() == "ine")?;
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
        sync_od_catalog(
            &tx,
            europe::CATALOG.iter().map(|s| s.id).chain(housing_ids("ine")).collect(),
            &["ecb", "eurostat", "ine", "bde"],
        )?;
        tx.commit().map_err(db_err)
    }

    /// Registers the on-chain catalogues (Coin Metrics +
    /// BGeometrics) the same way, seeding their `od_source` and
    /// terms rows first: the v1.1 SQL seed ran once, before
    /// these sources existed, so they are sown here idempotently
    /// on every registration.
    pub fn register_onchain_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_onchain_sources(&tx)?;
        for s in onchain::CM_CATALOG.iter().chain(onchain::BGEO_CATALOG) {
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
        sync_od_catalog(
            &tx,
            onchain::CM_CATALOG.iter().map(|s| s.id).collect(),
            &["coinmetrics"],
        )?;
        sync_od_catalog(
            &tx,
            onchain::BGEO_CATALOG.iter().map(|s| s.id).collect(),
            &["bgeometrics"],
        )?;
        tx.commit().map_err(db_err)
    }

    /// Registers the DeFiLlama catalogue the same way, seeding
    /// its `od_source` and terms rows (and DexScreener's, which
    /// has no series: live only, nothing stored) first.
    pub fn register_defi_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_defi_sources(&tx)?;
        for s in defi::LLAMA_CATALOG {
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
        sync_od_catalog(&tx, defi::LLAMA_CATALOG.iter().map(|s| s.id).collect(), &["defillama"])?;
        tx.commit().map_err(db_err)
    }

    /// Stores manually recorded `BW:…` rows (transcribed by
    /// the owner or imported from their own CSV): the series
    /// row, the `manual_observations` audit row and the
    /// observation itself, personal only and never exported.
    /// Re-entering a (series, date) replaces it. Returns how
    /// many rows were written.
    pub fn store_manual(&mut self, rows: &[defi::ManualRow]) -> Result<usize> {
        let now = crate::provider::now_ms();
        {
            let tx = self.conn.transaction().map_err(db_err)?;
            seed_defi_sources(&tx)?;
            for row in rows {
                tx.execute(
                    "INSERT INTO series (id, name, source, licence, frequency, units, adjusted, category, note)
                     VALUES (?1, ?2, 'Manual record', ?3, 'daily', 'value', 0, 'Crypto DeFi', ?4)
                     ON CONFLICT(id) DO UPDATE SET note = ?4",
                    params![
                        row.series_id,
                        format!("{} (manual record)", row.series_id),
                        "Manual record by the owner, personal use only; local storage only, no export or redistribution. Blockworks values keep Source: Blockworks.",
                        row.note
                    ],
                )
                .map_err(db_err)?;
                tx.execute(
                    "INSERT INTO manual_observations (series_id, date, value, note, entered_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(series_id, date) DO UPDATE SET
                         value = ?3, note = ?4, entered_at = ?5",
                    params![row.series_id, row.date, row.value, row.note, now],
                )
                .map_err(db_err)?;
            }
            // Keep every manual series already registered:
            // sync_od_catalog retires what it is not given.
            let mut stmt = tx
                .prepare("SELECT id FROM series WHERE id LIKE 'BW:%'")
                .map_err(db_err)?;
            let mut owned: Vec<String> = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(db_err)?
                .flatten()
                .collect();
            drop(stmt);
            owned.extend(rows.iter().map(|r| r.series_id.clone()));
            owned.sort_unstable();
            owned.dedup();
            sync_od_catalog(&tx, owned.iter().map(String::as_str).collect(), &["manual"])?;
            tx.commit().map_err(db_err)?;
        }
        for row in rows {
            self.store(
                &row.series_id,
                &[Observation {
                    date: row.date.clone(),
                    value: row.value,
                    published: None,
                }],
                now,
            )?;
        }
        Ok(rows.len())
    }

    /// The manually recorded series (`BW:…`) with their names,
    /// for search and charts.
    pub fn manual_series(&self) -> Vec<(String, String)> {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT id, name FROM series WHERE id LIKE 'BW:%' ORDER BY id")
        else {
            return Vec::new();
        };
        stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// Registers the EIA energy catalogue the same way,
    /// seeding its `od_source` and terms rows first.
    pub fn register_eia_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_eia_sources(&tx)?;
        for s in eia::CATALOG {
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
        sync_od_catalog(&tx, eia::CATALOG.iter().map(|s| s.id).collect(), &["eia"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the Treasury bonds catalogue the same way,
    /// seeding its `od_source` and terms rows first.
    pub fn register_treasury_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_treasury_sources(&tx)?;
        for s in treasury::CATALOG {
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
        sync_od_catalog(&tx, treasury::CATALOG.iter().map(|s| s.id).collect(), &["us-treasury"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the Fiscal Data catalogue the same way,
    /// seeding its `od_source` and terms rows first.
    pub fn register_fiscaldata_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_fiscaldata_sources(&tx)?;
        for s in fiscaldata::CATALOG {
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
        sync_od_catalog(&tx, fiscaldata::CATALOG.iter().map(|s| s.id).collect(), &["fiscaldata"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the IMF PCPS metals/agriculture catalogue
    /// the same way, seeding its `od_source` and terms rows
    /// first.
    pub fn register_imf_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_imf_sources(&tx)?;
        for s in imf::CATALOG {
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
        sync_od_catalog(&tx, imf::CATALOG.iter().map(|s| s.id).collect(), &["imf"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the CryptoQuant Basic catalogue the same
    /// way, seeding its `od_source` and terms rows first.
    pub fn register_cryptoquant_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_cq_sources(&tx)?;
        for s in cryptoquant::CATALOG {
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
        sync_od_catalog(
            &tx,
            cryptoquant::CATALOG.iter().map(|s| s.id).collect(),
            &["cryptoquant"],
        )?;
        tx.commit().map_err(db_err)
    }

    /// Registers the New York Fed catalogue the same way,
    /// seeding its `od_source` and terms rows first. Only the
    /// locally derived recession probability is stored; EFFR
    /// stays live and stored nowhere.
    pub fn register_nyfed_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_nyfed_sources(&tx)?;
        for s in nyfed::CATALOG {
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
        sync_od_catalog(&tx, nyfed::CATALOG.iter().map(|s| s.id).collect(), &["nyfed"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the CFTC COT catalogue the same way,
    /// seeding its `od_source` and terms rows first.
    pub fn register_cot_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_cot_sources(&tx)?;
        for s in cot::CATALOG {
            insert_series_row(
                &tx,
                s.id,
                s.name,
                s.source,
                s.licence,
                s.frequency,
                s.units,
                s.adjusted,
                s.category,
                s.note,
            )?;
        }
        sync_od_catalog(&tx, cot::CATALOG.iter().map(|s| s.id).collect(), &["cftc-cot"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the BIS catalogue the same way.
    pub fn register_bis_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_bis_sources(&tx)?;
        for s in bis::CATALOG {
            insert_series_row(
                &tx,
                s.id,
                s.name,
                s.source,
                s.licence,
                s.frequency,
                s.units,
                s.adjusted,
                s.category,
                s.note,
            )?;
        }
        sync_od_catalog(&tx, bis::CATALOG.iter().map(|s| s.id).collect(), &["bis"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the housing series by place. The INE's belong
    /// to the Europe catalogue's sources, so they go with it.
    pub fn register_housing_catalog(&mut self) -> Result<()> {
        self.register_europe_catalog()?;
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_housing_sources(&tx)?;
        insert_housing_rows(&tx, |s| s.feed.source_id() != "ine")?;
        for source in ["fhfa", "mivau"] {
            sync_od_catalog(&tx, housing_ids(source).collect(), &[source])?;
        }
        tx.commit().map_err(db_err)
    }

    /// Registers the Deribit DVOL catalogue the same way.
    pub fn register_deribit_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_deribit_sources(&tx)?;
        for s in deribit::CATALOG {
            insert_series_row(
                &tx,
                s.id,
                s.name,
                s.source,
                s.licence,
                s.frequency,
                s.units,
                s.adjusted,
                s.category,
                s.note,
            )?;
        }
        sync_od_catalog(&tx, deribit::CATALOG.iter().map(|s| s.id).collect(), &["deribit"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers what hedge funds hold and how US markets are funded.
    pub fn register_ofr_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_ofr_monitors_source(&tx)?;
        for s in ofr::CATALOG {
            insert_series_row(
                &tx,
                s.id,
                s.name,
                ofr::SOURCE,
                s.monitor.licence(),
                s.frequency,
                s.units,
                false,
                s.monitor.category(),
                "",
            )?;
        }
        sync_od_catalog(&tx, ofr::CATALOG.iter().map(|s| s.id).collect(), &["ofr-monitors"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the world's harvests.
    pub fn register_psd_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_psd_source(&tx)?;
        for s in psd::CATALOG.iter() {
            insert_series_row(
                &tx,
                &s.id,
                &s.name,
                psd::SOURCE,
                psd::LICENCE,
                psd::FREQUENCY,
                s.units,
                false,
                psd::CATEGORY,
                psd::NOTE,
            )?;
        }
        sync_od_catalog(&tx, psd::CATALOG.iter().map(|s| s.id.as_str()).collect(), &["usda-psd"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the Bank of Japan's series and the yields of Japan's
    /// government bonds.
    pub fn register_japan_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_japan_sources(&tx)?;
        for s in japan::CATALOG {
            insert_series_row(
                &tx,
                s.id,
                s.name,
                japan::BOJ_SOURCE,
                japan::BOJ_LICENCE,
                s.table.frequency,
                s.units,
                false,
                japan::CATEGORY,
                "",
            )?;
        }
        for b in japan::BONDS {
            insert_series_row(
                &tx,
                b.id,
                b.name,
                japan::JGB_SOURCE,
                japan::JGB_LICENCE,
                "daily",
                "percent",
                false,
                japan::CATEGORY,
                "",
            )?;
        }
        sync_od_catalog(&tx, japan::CATALOG.iter().map(|s| s.id).collect(), &["boj"])?;
        sync_od_catalog(&tx, japan::BONDS.iter().map(|b| b.id).collect(), &["mof-japan"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the daily activity of Ethereum and its layer 2s.
    pub fn register_growthepie_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_growthepie_source(&tx)?;
        for s in growthepie::CATALOG.iter() {
            insert_series_row(
                &tx,
                &s.id,
                &s.name,
                growthepie::SOURCE,
                growthepie::LICENCE,
                growthepie::FREQUENCY,
                s.metric.units,
                false,
                growthepie::CATEGORY,
                "",
            )?;
        }
        let ids = growthepie::CATALOG.iter().map(|s| s.id.as_str()).collect();
        sync_od_catalog(&tx, ids, &["growthepie"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the stock-market factors.
    pub fn register_factors_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_factors_source(&tx)?;
        for s in factors::CATALOG {
            insert_series_row(
                &tx,
                s.id,
                s.name,
                factors::SOURCE,
                factors::LICENCE,
                factors::FREQUENCY,
                factors::UNITS,
                false,
                factors::CATEGORY,
                factors::NOTE,
            )?;
        }
        let ids = factors::CATALOG.iter().map(|s| s.id).collect();
        sync_od_catalog(&tx, ids, &["fama-french"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the crypto fear and greed index.
    pub fn register_fear_greed_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_fear_greed_source(&tx)?;
        insert_series_row(
            &tx,
            fear_greed::ID,
            fear_greed::NAME,
            fear_greed::SOURCE,
            fear_greed::LICENCE,
            "daily",
            fear_greed::UNITS,
            false,
            fear_greed::CATEGORY,
            "",
        )?;
        sync_od_catalog(&tx, vec![fear_greed::ID], &["fear-greed"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the World Bank's yearly figures.
    pub fn register_world_bank_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_world_bank_source(&tx)?;
        for s in world_bank::CATALOG.iter() {
            insert_series_row(
                &tx,
                &s.id,
                &s.name,
                world_bank::SOURCE,
                world_bank::LICENCE,
                world_bank::FREQUENCY,
                s.indicator.units,
                false,
                world_bank::CATEGORY,
                "",
            )?;
        }
        let ids = world_bank::CATALOG.iter().map(|s| s.id.as_str()).collect();
        sync_od_catalog(&tx, ids, &["world-bank"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the OECD's cycle gauges.
    pub fn register_oecd_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_oecd_source(&tx)?;
        for s in oecd::CATALOG {
            insert_series_row(
                &tx,
                s.id,
                s.name,
                oecd::SOURCE,
                oecd::LICENCE,
                oecd::FREQUENCY,
                oecd::UNITS,
                true,
                oecd::CATEGORY,
                "",
            )?;
        }
        sync_od_catalog(&tx, oecd::CATALOG.iter().map(|s| s.id).collect(), &["oecd-cli"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the US jobs and prices series.
    pub fn register_bls_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_bls_source(&tx)?;
        for s in bls::CATALOG {
            insert_series_row(
                &tx,
                s.id,
                s.name,
                bls::SOURCE,
                bls::LICENCE,
                s.frequency,
                s.units,
                s.adjusted,
                bls::CATEGORY,
                "",
            )?;
        }
        sync_od_catalog(&tx, bls::CATALOG.iter().map(|s| s.id).collect(), &["bls"])?;
        tx.commit().map_err(db_err)
    }

    /// Registers the Bank of England's and Bank of Canada's series.
    pub fn register_central_banks_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_central_bank_sources(&tx)?;
        for s in central_banks::CATALOG {
            insert_series_row(
                &tx,
                s.id,
                s.name,
                s.bank.source(),
                s.bank.licence(),
                s.every.label(),
                s.units,
                s.adjusted,
                s.bank.category(),
                "",
            )?;
        }
        for bank in central_banks::Bank::ALL {
            let source = bank.source_id();
            sync_od_catalog(&tx, central_banks::ids(source).collect(), &[source])?;
        }
        tx.commit().map_err(db_err)
    }

    /// Registers the stress and risk gauges the same way.
    pub fn register_risk_catalog(&mut self) -> Result<()> {
        let tx = self.conn.transaction().map_err(db_err)?;
        seed_risk_sources(&tx)?;
        for s in risk::CATALOG {
            insert_series_row(
                &tx,
                s.id,
                s.name,
                s.file.source(),
                s.file.licence(),
                s.file.frequency(),
                s.units(),
                false,
                s.file.category(),
                s.file.note(),
            )?;
        }
        for source in ["ofr", "gpr", "epu"] {
            sync_od_catalog(&tx, risk::ids(source).collect(), &[source])?;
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

    /// Small persistent key/value store in history.db (credit
    /// ledgers and the like). Created on demand so older databases
    /// need no migration for it.
    pub fn meta_get(&self, key: &str) -> Option<String> {
        let _ = self.conn.execute(
            "CREATE TABLE IF NOT EXISTS app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            [],
        );
        self.conn
            .query_row("SELECT value FROM app_meta WHERE key = ?1", params![key], |r| r.get(0))
            .ok()
    }

    pub fn meta_set(&mut self, key: &str, value: &str) {
        let _ = self.conn.execute(
            "CREATE TABLE IF NOT EXISTS app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            [],
        );
        let _ = self.conn.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, value],
        );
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

    /// Every series in the catalogue table and its units.
    pub fn series_ids(&self) -> Vec<(String, String)> {
        let Ok(mut stmt) = self.conn.prepare("SELECT id, units FROM series ORDER BY id") else {
            return Vec::new();
        };
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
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
            match &o.published {
                // No source vintage (ECB/Eurostat): NULL never collides
                // in the legacy primary key, so re-downloading the
                // whole history used to insert duplicates every cycle.
                // Upsert by (series, period) instead, keeping the
                // newest fetch; duplicates already accumulated keep
                // their rows (never deleted) and converge to the same
                // value, and reads deduplicate by fetched_at.
                None => {
                    let updated = tx
                        .execute(
                            "UPDATE observations SET value = ?3, fetched_at = ?4
                             WHERE series_id = ?1 AND date = ?2 AND published IS NULL
                               AND fetched_at < ?4",
                            params![series_id, o.date, o.value, fetched_at],
                        )
                        .map_err(db_err)?;
                    let exists: bool = tx
                        .query_row(
                            "SELECT COUNT(*) FROM observations
                             WHERE series_id = ?1 AND date = ?2 AND published IS NULL",
                            params![series_id, o.date],
                            |r| r.get::<_, i64>(0),
                        )
                        .map(|n| n > 0)
                        .unwrap_or(false);
                    if updated == 0 && !exists {
                        new += tx
                            .execute(
                                "INSERT INTO observations (series_id, date, value, published, fetched_at)
                                 VALUES (?1, ?2, ?3, NULL, ?4)",
                                params![series_id, o.date, o.value, fetched_at],
                            )
                            .map_err(db_err)?;
                    }
                }
                Some(published) => {
                    // Same vintage, different value (two revisions the
                    // same day): keep the stored row, but record the
                    // anomaly instead of ignoring it in silence.
                    let stored: Option<f64> = tx
                        .query_row(
                            "SELECT value FROM observations
                             WHERE series_id = ?1 AND date = ?2 AND published = ?3",
                            params![series_id, o.date, published],
                            |r| r.get(0),
                        )
                        .ok();
                    if let Some(old) = stored {
                        if old != o.value {
                            let note = format!(
                                "{series_id} {} vintage {published}: stored {old}, \
                                 incoming {} ignored",
                                o.date, o.value
                            );
                            let _ = tx.execute(
                                "INSERT INTO sync_log (source, last_try_ms, last_ok_ms, last_error)
                                 VALUES ('fred-vintage', ?1, 0, ?2)
                                 ON CONFLICT(source) DO UPDATE SET last_try_ms = ?1, last_error = ?2",
                                params![fetched_at, note],
                            );
                        }
                    } else {
                        new += tx
                            .execute(
                                "INSERT OR IGNORE INTO observations \
                                 (series_id, date, value, published, fetched_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5)",
                                params![series_id, o.date, o.value, published, fetched_at],
                            )
                            .map_err(db_err)?;
                    }
                }
            }
        }
        tx.execute(
            "UPDATE series SET updated_at = ?2 WHERE id = ?1",
            params![series_id, fetched_at],
        )
        .map_err(db_err)?;
        // Keep od_observation in step with the legacy rows just
        // written, in the same transaction. A failure here must not
        // lose the legacy update: it is recorded and the next open
        // (or store) retries the copy, which is idempotent.
        if let Err(e) = backfill_od_observations(&tx, Some(series_id)) {
            let _ = tx.execute(
                "INSERT INTO sync_log (source, last_try_ms, last_ok_ms, last_error)
                 VALUES ('od-backfill', ?1, 0, ?2)
                 ON CONFLICT(source) DO UPDATE SET last_try_ms = ?1, last_error = ?2",
                params![fetched_at, e.to_string()],
            );
        }
        tx.commit().map_err(db_err)?;
        Ok(new)
    }

    /// The newest observation of a series (latest period, latest
    /// vintage of it).
    pub fn latest(&self, series_id: &str) -> Option<Observation> {
        self.conn
            .query_row(
                "SELECT date, value, published FROM observations
                 WHERE series_id = ?1 ORDER BY date DESC, (published IS NULL), published DESC, fetched_at DESC LIMIT 1",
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
                 ORDER BY date DESC, (published IS NULL), published DESC, fetched_at DESC LIMIT 1",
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
        self.observations_since(series_id, "")
    }

    /// `observations` from a date (`YYYY-MM-DD`) on, for screens that
    /// read many series at once and only show their recent years.
    pub fn observations_since(&self, series_id: &str, from: &str) -> Vec<Observation> {
        let Ok(mut stmt) = self.conn.prepare_cached(
            "SELECT date, value, published FROM observations
             WHERE series_id = ?1 AND date >= ?2 ORDER BY date, published, fetched_at",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![series_id, from], |r| {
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

    /// A stored series' catalogue frequency ("monthly", "daily",
    /// …), empty when the series is not registered.
    pub fn frequency(&self, series_id: &str) -> String {
        self.conn
            .query_row("SELECT frequency FROM series WHERE id = ?1", params![series_id], |r| {
                r.get(0)
            })
            .unwrap_or_default()
    }

    /// A local transformation of a stored series (`.YOY`,
    /// `.3MANN`, `.Z10Y`, `.PCTL10Y`; see `crate::transform`),
    /// computed from the stored observations and never stored
    /// back: the export only reads stored rows, so a transformed
    /// `personal_only` series cannot leak into it.
    pub fn transformed(&self, series_id: &str, t: crate::transform::Transform) -> Vec<Observation> {
        crate::transform::apply(&self.observations(series_id), &self.frequency(series_id), t)
    }

    /// Changes whenever a sync touches any series: cheap to ask, so an
    /// open screen only reads again when there is something new.
    pub fn stamp(&self) -> (i64, i64) {
        self.conn
            .query_row(
                "SELECT COALESCE(MAX(updated_at), 0), COUNT(*) FROM series WHERE updated_at > 0",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or_default()
    }

    /// When a series was last updated (ms), 0 if never.
    pub fn updated_at(&self, series_id: &str) -> i64 {
        self.conn
            .query_row("SELECT updated_at FROM series WHERE id = ?1", params![series_id], |r| {
                r.get(0)
            })
            .unwrap_or(0)
    }

    /// Exportable observations as CSV text (series, date, value,
    /// published, attribution), for the owner's own analysis. Only
    /// series the licence allows out (`od_v_exportable_series`):
    /// FRED is personal-only and never exports; ECB/Eurostat export
    /// with their attribution. One row per period (latest fetch), so
    /// accumulated Europe duplicates do not leak into the file. Not
    /// connected to the UI yet.
    pub fn export_csv(&self) -> Result<String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT o.legacy_series_id, o.period_date, o.value,
                        COALESCE(o.published_date, ''), COALESCE(e.attribution_text, '')
                 FROM od_v_legacy_observation_latest o
                 JOIN od_v_exportable_series e ON e.legacy_series_id = o.legacy_series_id
                 ORDER BY o.legacy_series_id, o.period_date",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(format!(
                    "{},{},{},{},{}",
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, f64>(2)?,
                    r.get::<_, String>(3)?,
                    csv_field(&r.get::<_, String>(4)?)
                ))
            })
            .map_err(db_err)?;
        let mut out = String::from("series,date,value,published,attribution\n");
        for row in rows {
            out.push_str(&row.map_err(db_err)?);
            out.push('\n');
        }
        Ok(out)
    }
}

fn od_schema_version(conn: &Connection) -> Option<String> {
    conn.query_row(
        "SELECT value FROM od_schema_meta WHERE key = 'schema_version'",
        [],
        |r| r.get(0),
    )
    .ok()
}

/// Dated copy of the database beside itself (`history-backup-….db`),
/// never overwriting an earlier copy.
fn backup_before_migration(conn: &Connection, path: &Path) -> Result<PathBuf> {
    let now = crate::provider::now_ms();
    let secs = now.div_euclid(1000).rem_euclid(86_400);
    let stamp = format!(
        "{}-{:02}{:02}{:02}",
        today_utc(now).replace('-', ""),
        secs / 3600,
        (secs / 60) % 60,
        secs % 60
    );
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut dest = dir.join(format!("history-backup-{stamp}.db"));
    let mut n = 2;
    while dest.exists() {
        dest = dir.join(format!("history-backup-{stamp}-{n}.db"));
        n += 1;
    }
    let quoted = dest.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{quoted}'")).map_err(db_err)?;
    Ok(dest)
}

/// Applies the od_* v1.1 schema + catalogue backfill in one
/// transaction and verifies integrity before committing; any failure
/// rolls the whole thing back.
fn migrate_od_v1_1(conn: &mut Connection) -> std::result::Result<(), String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute_batch(OD_V1_1_SQL).map_err(|e| e.to_string())?;
    let integrity: String = tx
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if integrity != "ok" {
        return Err(format!("integrity_check after migration: {integrity}"));
    }
    let fk_violations: i64 = tx
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if fk_violations > 0 {
        return Err(format!("foreign_key_check after migration: {fk_violations} rows"));
    }
    tx.commit().map_err(|e| e.to_string())
}

fn od_backfill_done(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT value FROM od_schema_meta WHERE key = 'legacy_observation_backfill'",
        [],
        |r| r.get::<_, String>(0),
    )
    .map(|v| v == "1")
    .unwrap_or(false)
}

/// The one-time legacy -> od_observation copy on open, in one
/// transaction with its marker; any failure rolls both back, so the
/// next open retries from the same state.
fn backfill_od_on_open(conn: &mut Connection) -> std::result::Result<(), String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    backfill_od_observations(&tx, None).map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO od_schema_meta (key, value, updated_at)
         VALUES ('legacy_observation_backfill', '1',
                 strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
         ON CONFLICT(key) DO UPDATE SET value = '1',
             updated_at = excluded.updated_at",
        [],
    )
    .map_err(|e| e.to_string())?;
    let fk_violations: i64 = tx
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if fk_violations > 0 {
        return Err(format!("foreign_key_check after backfill: {fk_violations} rows"));
    }
    tx.commit().map_err(|e| e.to_string())
}

/// Copies legacy observations into `od_observation` (all series, or
/// one), idempotently and without touching the legacy tables:
///
/// - Rows with a source vintage (FRED) keep every vintage: one
///   od_observation per (series, period, published), inserted once.
/// - Rows without one (ECB/Eurostat, `published IS NULL`) keep one
///   od_observation per period, from the newest fetch; duplicates
///   already accumulated in legacy collapse into it, and a later
///   revision updates that row in place instead of piling up a new
///   vintage per re-download.
///
/// No-op until the od_* v1.1 migration has applied, and for series
/// with no `od_series` row yet (registering the catalogue creates
/// it and backfills then). Returns rows inserted or updated.
fn backfill_od_observations(tx: &rusqlite::Transaction, only_series: Option<&str>) -> Result<usize> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(0);
    }
    // Legacy rows mapped to od_* semantics, as in the bridge view
    // od_v_legacy_observations_mapped, plus what the copy needs.
    // One series is asked for by name, so its index finds its rows: with
    // `?1 IS NULL OR …` every store would read the whole database.
    let (of_legacy, of_od) = match only_series {
        Some(_) => ("o.series_id = ?1", "legacy_series_id = ?1"),
        None => ("?1 IS NULL", "?1 IS NULL"),
    };
    let mapped = format!(
        "SELECT os.id AS od_series_id, o.series_id AS legacy_id,
            o.date AS period_date, o.rowid AS legacy_rowid,
            o.date || 'T00:00:00Z' AS period_start,
            CASE ls.frequency
                WHEN 'daily' THEN date(o.date, '+1 day')
                WHEN 'weekly' THEN date(o.date, '+7 days')
                WHEN 'monthly' THEN date(o.date, '+1 month')
                WHEN 'quarterly' THEN date(o.date, '+3 months')
                WHEN 'annual' THEN date(o.date, '+1 year')
                ELSE date(o.date, '+1 day') END || 'T00:00:00Z' AS period_end,
            o.value, o.published,
            COALESCE(o.published || 'T00:00:00Z',
                     strftime('%Y-%m-%dT%H:%M:%SZ', o.fetched_at / 1000, 'unixepoch'))
                AS vintage_at,
            strftime('%Y-%m-%dT%H:%M:%SZ', o.fetched_at / 1000, 'unixepoch')
                AS retrieved_at,
            o.fetched_at, os.unit, os.currency, os.adjustment_default
         FROM observations o
         JOIN series ls ON ls.id = o.series_id
         JOIN od_series os ON os.legacy_series_id = o.series_id
         WHERE {of_legacy}"
    );
    const COLUMNS: &str = "(series_id, period_start, period_end, published_at,
            vintage_at, retrieved_at, value, unit, currency, adjustment_code,
            quality, is_final, legacy_ref, legacy_fetched_at_ms)";
    const VALUES: &str = "od_series_id, period_start, period_end,
            published || 'T00:00:00Z', vintage_at, retrieved_at, value, unit,
            currency, adjustment_default, 'official', 1,
            'legacy-obs:' || legacy_id || '|' || period_date || '|' ||
                COALESCE(published, '-') || '|' || fetched_at,
            fetched_at";
    let mut changed = 0;
    // Every FRED vintage, once.
    changed += tx
        .execute(
            &format!(
                "INSERT INTO od_observation {COLUMNS}
                 SELECT {VALUES} FROM ({mapped}) m
                 WHERE m.published IS NOT NULL
                   AND NOT EXISTS (SELECT 1 FROM od_observation x
                                   WHERE x.legacy_ref =
                                       'legacy-obs:' || m.legacy_id || '|' ||
                                       m.period_date || '|' || m.published ||
                                       '|' || m.fetched_at)
                 ON CONFLICT(series_id, period_start, period_end, vintage_at,
                             adjustment_code) DO NOTHING"
            ),
            params![only_series],
        )
        .map_err(db_err)?;
    // Europe: drop any extra no-vintage copies an earlier partial
    // state may have left, keeping the newest fetch (od_* rows only;
    // legacy duplicates stay exactly as they are).
    changed += tx
        .execute(
            &format!(
                "DELETE FROM od_observation
             WHERE published_at IS NULL AND legacy_ref LIKE 'legacy-obs:%'
               AND series_id IN (SELECT id FROM od_series
                                 WHERE {of_od})
               AND EXISTS (SELECT 1 FROM od_observation x
                           WHERE x.series_id = od_observation.series_id
                             AND x.period_start = od_observation.period_start
                             AND x.published_at IS NULL
                             AND x.legacy_ref LIKE 'legacy-obs:%'
                             AND (COALESCE(x.legacy_fetched_at_ms, -1) >
                                      COALESCE(od_observation.legacy_fetched_at_ms, -1)
                                  OR (COALESCE(x.legacy_fetched_at_ms, -1) =
                                          COALESCE(od_observation.legacy_fetched_at_ms, -1)
                                      AND x.id > od_observation.id)))"
            ),
            params![only_series],
        )
        .map_err(db_err)?;
    // The deduplicated Europe source: per period, the newest fetch
    // (rowid breaks a same-millisecond tie deterministically).
    let deduped = format!(
        "SELECT * FROM ({mapped}) m
         WHERE m.published IS NULL
           AND NOT EXISTS (SELECT 1 FROM observations o2
                           WHERE o2.series_id = m.legacy_id
                             AND o2.date = m.period_date
                             AND o2.published IS NULL
                             AND (o2.fetched_at > m.fetched_at
                                  OR (o2.fetched_at = m.fetched_at
                                      AND o2.rowid > m.legacy_rowid)))"
    );
    // A newer fetch revises the period's one od_observation in place.
    // The date test repeats what period_start already says, in a form
    // both tables' indexes can use, and the `+` keeps the planner off the
    // legacy_ref index: without them SQLite paired every stored row of
    // every series with every row of this one, minutes per daily series.
    changed += tx
        .execute(
            &format!(
                "UPDATE od_observation SET
                    period_end = d.period_end, vintage_at = d.vintage_at,
                    retrieved_at = d.retrieved_at, value = d.value,
                    unit = d.unit, currency = d.currency,
                    adjustment_code = d.adjustment_default,
                    legacy_ref = 'legacy-obs:' || d.legacy_id || '|' ||
                        d.period_date || '|-|' || d.fetched_at,
                    legacy_fetched_at_ms = d.fetched_at
                 FROM ({deduped}) d
                 WHERE od_observation.series_id = d.od_series_id
                   AND od_observation.series_id IN (SELECT id FROM od_series WHERE {of_od})
                   AND od_observation.period_start = d.period_start
                   AND d.period_date = substr(od_observation.period_start, 1, 10)
                   AND od_observation.published_at IS NULL
                   AND +od_observation.legacy_ref LIKE 'legacy-obs:%'
                   AND COALESCE(od_observation.legacy_fetched_at_ms, -1) < d.fetched_at"
            ),
            params![only_series],
        )
        .map_err(db_err)?;
    changed += tx
        .execute(
            &format!(
                "INSERT INTO od_observation {COLUMNS}
                 SELECT {VALUES} FROM ({deduped}) d
                 WHERE NOT EXISTS (SELECT 1 FROM od_observation x
                                   WHERE x.series_id = d.od_series_id
                                     AND x.period_start = d.period_start
                                     AND x.published_at IS NULL)"
            ),
            params![only_series],
        )
        .map_err(db_err)?;
    Ok(changed)
}

/// Sows the INE and Banco de España `od_source`/`od_source_terms`
/// rows (INSERT OR IGNORE, like the on-chain ones): Spanish
/// official statistics, free reuse with attribution, local storage
/// and personal export allowed.
fn seed_spain_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('ine', 'INE (Spain)', 'Instituto Nacional de Estadística', 'api_free_key',
             'https://www.ine.es', 'public_no_key', 0, 'free', 'active',
             NULL, 'ine', 'ine',
             '5 series de España en history.db legacy; id legacy = simbolo (INE:HPI); Tempus3 sin clave.',
             '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z'),
            ('bde', 'Banco de España', 'Banco de España', 'api_free_key',
             'https://www.bde.es', 'public_no_key', 0, 'free', 'active',
             NULL, 'bde', 'bde',
             'Ratio de dudosos del Boletin Estadistico en history.db legacy; id legacy = simbolo (BDE:NPL); API sin clave.',
             '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Reutilizacion INE con atribucion (comprobado 2026-12-22)',
                'https://www.ine.es', NULL, '2026-12-22T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: INE (Instituto Nacional de Estadística).',
                'almacenamiento_local_sin_plazo',
                'Tempus3 JSON sin clave ni limite publicado; peticiones espaciadas y como mucho dos veces al dia por serie.'
         FROM od_source WHERE code = 'ine';
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Reutilizacion Banco de España con atribucion (comprobado 2026-12-22)',
                'https://www.bde.es', NULL, '2026-12-22T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Banco de España, Boletín Estadístico.',
                'almacenamiento_local_sin_plazo',
                'API JSON de Estadisticas sin clave; una serie, historico completo, como mucho dos veces al dia.'
         FROM od_source WHERE code = 'bde';",
    )
    .map_err(db_err)
}

/// Sows the on-chain `od_source`/`od_source_terms` rows
/// (INSERT OR IGNORE: re-registering never duplicates or
/// overwrites a terms check). No-op before the od_* migration.
/// Both sources are conservative: personal only, local storage
/// allowed, no export, no redistribution. The BGeometrics key
/// itself never lands here; it lives in the OS keychain.
fn seed_onchain_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('coinmetrics', 'Coin Metrics Community', 'Coin Metrics', 'api_free_key',
             'https://community-api.coinmetrics.io', 'public_no_key', 0, 'free', 'active',
             NULL, 'coinmetrics', 'coinmetrics',
             '21 series diarias BTC/ETH en history.db legacy; id legacy = simbolo (CM:BTC_MVRV); precio realizado y NUPL derivados en local.',
             '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z'),
            ('bgeometrics', 'BGeometrics', 'BGeometrics', 'api_free_key',
             'https://api.bgeometrics.com', 'api_key_personal', 1, 'free', 'active',
             NULL, 'bgeometrics', 'bgeometrics',
             '12 indicadores BTC de ciclo en history.db legacy; id legacy = simbolo (BGEO:BTC_MVRV); clave gratuita solo en el llavero.',
             '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Community CC BY-NC 4.0 (comprobado 2026-12-22)',
                'https://community-api.coinmetrics.io', NULL, '2026-12-22T00:00:00Z',
                'personal_noncommercial', 1, 1, 1, 1, 0, 0, NULL, NULL,
                'Coin Metrics Community data, CC BY-NC 4.0.',
                'solo_base_local_personal',
                'Sin clave, diario, 10 peticiones/6 s por IP. CapRealUSD y SOPR no estan en Community (403) y no se piden; precio realizado y NUPL se derivan en local y se etiquetan como derivados.'
         FROM od_source WHERE code = 'coinmetrics';
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Terminos BGeometrics 2026-12-01, plan gratuito (comprobado 2026-12-22)',
                'https://api.bgeometrics.com', '2026-12-01T00:00:00Z', '2026-12-22T00:00:00Z',
                'personal_only', 1, 1, 1, 1, 0, 0, NULL, NULL,
                'BGeometrics (bitcoin-data.com).',
                'almacenamiento_local_sin_plazo',
                'Clave gratuita personal: 10 peticiones/hora y 15/dia, ultimos 4 anos, la mayoria sin los 7 dias recientes en free. Recopilar dentro de limites y guardar en local sin limite de tiempo; no compartir ni vender datos ni clave.'
         FROM od_source WHERE code = 'bgeometrics';",
    )
    .map_err(db_err)
}

/// Sows the DeFi `od_source`/`od_source_terms` rows (INSERT OR
/// IGNORE, like the on-chain ones). DeFiLlama: personal
/// non-commercial use with attribution, stored only in this
/// local database, no export or redistribution; its terms do
/// not expressly grant archiving, so `store_allowed` stays
/// NULL (not express) and the retention note says local only.
/// DexScreener: no series at all, live display only, so
/// `store_allowed` is 0 by our own policy.
fn seed_defi_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('defillama', 'DeFiLlama', 'DeFiLlama', 'api_free_key',
             'https://defillama.com', 'public_no_key', 0, 'free', 'active',
             NULL, 'defillama', 'defillama',
             'Series diarias DeFi (TVL, stablecoins, fees/revenue/holders) en history.db legacy; id legacy = simbolo (LLAMA:TVL); sin clave.',
             '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z'),
            ('dexscreener', 'DexScreener', 'DexScreener', 'api_free_key',
             'https://dexscreener.com', 'public_no_key', 0, 'free', 'active',
             NULL, 'dexscreener', 'dexscreener',
             'Busqueda de pares DEX en vivo en Ajustes; sin series, nada se guarda.',
             '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z'),
            ('manual', 'Manual record (BW:)', 'Owner', 'manual',
             'https://app.blockworks.com/', 'manual', 0, 'free', 'active',
             NULL, 'blockworks', 'manual',
             'Valores transcritos o CSV propio del dueno (BW:...); solo local, personal, sin exportar. Enlaces Blockworks sin descargar ni guardar datos suyos.',
             '2026-12-28T00:00:00Z', '2026-12-28T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Terminos DeFiLlama 2025-06-24, API publica gratuita (comprobado 2026-12-22)',
                'https://defillama.com/terms', '2025-06-24T00:00:00Z', '2026-12-22T00:00:00Z',
                'personal_noncommercial', 1, NULL, 1, 1, 0, 0, NULL, NULL,
                'DeFiLlama.',
                'solo_base_local_personal',
                'API publica oficial gratuita sin clave; citar DeFiLlama como fuente. Uso personal no comercial; no revender, republicar ni explotar comercial o competitivamente. Archivo no expreso: solo base local personal, sin exportar ni redistribuir.'
         FROM od_source WHERE code = 'defillama';
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'API Terms DexScreener 2023-08-18 (comprobado 2026-12-22)',
                'https://docs.dexscreener.com/api/api-terms-and-conditions',
                '2023-08-18T00:00:00Z', '2026-12-22T00:00:00Z',
                'no_persistent_storage', 1, 0, 1, 0, 0, 0, NULL, NULL,
                'DexScreener.',
                'sin_almacenamiento_solo_en_vivo',
                'Sin clave, busqueda de pares 300 peticiones/minuto. Uso personal permitido; no revender ni dar acceso a terceros ni producto competidor directo. Archivo no concedido expresamente: solo en vivo, nada se guarda.'
         FROM od_source WHERE code = 'dexscreener';
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Registro manual del dueno (comprobado 2026-12-28)',
                'https://blockworks.com/terms', '2026-12-02T00:00:00Z', '2026-12-28T00:00:00Z',
                'personal_only', 1, 1, 1, 1, 0, 0, NULL, NULL,
                'Manual record; Blockworks values transcribed by the owner keep Source: Blockworks.',
                'solo_base_local_personal',
                'Blockworks no concede API gratuita ni archivo: solo enlaces a su web con la cuenta gratuita y valores que el dueno transcriba o importe de su propio CSV. Personal, sin exportar ni redistribuir.'
         FROM od_source WHERE code = 'manual';",
    )
    .map_err(db_err)
}

/// Sows the EIA `od_source`/`od_source_terms` rows (INSERT OR
/// IGNORE, like the on-chain ones). EIA data is U.S. government
/// public domain: reuse, local storage and personal export
/// allowed with attribution. The key itself never lands here;
/// it lives in the OS keychain.
fn seed_eia_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('eia', 'EIA', 'U.S. Energy Information Administration', 'api_free_key',
             'https://www.eia.gov/opendata/', 'api_key_personal', 1, 'free', 'active',
             NULL, 'eia', 'eia',
             '6 series de energia en history.db legacy; id legacy = simbolo (EIA:RWTC); spot diario e inventarios semanales; clave gratuita solo en el llavero.',
             '2026-12-27T00:00:00Z', '2026-12-27T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Dominio publico EIA con atribucion (comprobado 2026-12-27)',
                'https://www.eia.gov/about/copyrights_reuse.php', NULL, '2026-12-27T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: U.S. Energy Information Administration.',
                'almacenamiento_local_sin_plazo',
                'API v2 con clave gratuita personal; maximo 5000 filas por respuesta JSON; guia de throttle aprox. 9000/hora y menos de 5/segundo, aqui 6 series como mucho dos veces al dia. Spot diario, no futuros ni tiempo real; inventarios miercoles 10:30 ET.'
         FROM od_source WHERE code = 'eia';",
    )
    .map_err(db_err)
}

/// Sows the Treasury `od_source`/`od_source_terms` rows
/// (INSERT OR IGNORE, like the EIA ones). U.S. government
/// data: reuse, local storage and personal export allowed
/// with attribution. CME FedWatch gets no row: nothing of
/// CME's is stored, it stays a manual web tool.
fn seed_treasury_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('us-treasury', 'US Treasury', 'U.S. Department of the Treasury', 'api_free_key',
             'https://home.treasury.gov/treasury-daily-interest-rate-xml-feed', 'public_no_key', 0, 'free', 'active',
             NULL, 'us-treasury', 'us-treasury',
             '34 series de bonos en history.db legacy; id legacy = simbolo (UST:10Y); curva par nominal/real y bills diarios sin clave, breakevens y spreads derivados en local. CME FedWatch manual, nada de CME se guarda.',
             '2026-12-27T00:00:00Z', '2026-12-27T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Datos del gobierno de EE. UU. con atribucion (comprobado 2026-12-27)',
                'https://home.treasury.gov/treasury-daily-interest-rate-xml-feed', NULL, '2026-12-27T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: U.S. Department of the Treasury.',
                'almacenamiento_local_sin_plazo',
                'XML diario sin clave: curva par nominal desde 1990, real TIPS desde 2003, bills desde 2002; una peticion por dataset y ano, espaciadas, backfill una vez y luego ano actual y anterior como mucho dos veces al dia. Breakevens y spreads derivados en local y etiquetados. CME prohibe scraping y su API FedWatch es de pago: probabilidades no automatizadas.'
         FROM od_source WHERE code = 'us-treasury';",
    )
    .map_err(db_err)
}

/// Sows the Fiscal Data `od_source`/`od_source_terms` rows
/// (INSERT OR IGNORE, like the Treasury ones). The API terms
/// offer the data free, without restriction, to copy, adapt
/// and redistribute: local storage and personal export are
/// allowed with attribution. Recent auctions are display
/// only and store nothing, so they get no series rows.
fn seed_fiscaldata_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('fiscaldata', 'Fiscal Data', 'U.S. Department of the Treasury, Bureau of the Fiscal Service', 'api_free_key',
             'https://fiscaldata.treasury.gov/api-documentation/', 'public_no_key', 0, 'free', 'active',
             NULL, 'fiscaldata', 'fiscaldata',
             '7 series FD: en history.db legacy; deuda total/publica/intragubernamental diaria, caja TGA diaria y resultado presupuestario mensual; subastas recientes solo en pantalla, nada se guarda.',
             '2026-12-27T00:00:00Z', '2026-12-27T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Fiscal Data sin restriccion con atribucion (comprobado 2026-12-27)',
                'https://fiscaldata.treasury.gov/api-documentation/', NULL, '2026-12-27T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: U.S. Department of the Treasury, Bureau of the Fiscal Service (Fiscal Data).',
                'almacenamiento_local_sin_plazo',
                'REST sin cuenta ni token; sin limite numerico publicado, aqui tres datasets como mucho dos veces al dia, paginados y espaciados. Deuda diaria desde 1993, TGA en el formato actual desde abril de 2022, MTS mensual desde 1980 en millones guardados en dolares. Subastas recientes de la tabla actual (treasury_securities_auctions_v2), solo pantalla.'
         FROM od_source WHERE code = 'fiscaldata';",
    )
    .map_err(db_err)
}

/// Sows the IMF PCPS `od_source`/`od_source_terms` rows
/// (INSERT OR IGNORE, like the Fiscal Data ones). The IMF's
/// special terms for statistical data allow downloading and
/// using PCPS with attribution, but commercial reuse needs
/// permission and bulk automated downloading is prohibited:
/// personal local storage only, no export or redistribution.
fn seed_imf_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('imf', 'IMF PCPS', 'International Monetary Fund', 'api_free_key',
             'https://www.imf.org/en/Research/commodity-prices', 'public_no_key', 0, 'free', 'active',
             NULL, 'imf', 'imf',
             '17 series IMF: en history.db legacy; metales y agricultura, medias mensuales mundiales en dolares corrientes desde 1980; energia sigue en EIA y el diario en Yahoo etiquetado.',
             '2026-12-28T00:00:00Z', '2026-12-28T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'IMF datos estadisticos con atribucion, uso comercial con permiso (comprobado 2026-12-28)',
                'https://www.imf.org/en/about/copyright-and-terms', NULL, '2026-12-28T00:00:00Z',
                'personal_only', 1, 1, 1, 1, 0, 0, NULL, 0,
                'Source: International Monetary Fund, Primary Commodity Price System (PCPS), https://data.imf.org/en/datasets/IMF.RES:PCPS.',
                'almacenamiento_local_sin_plazo',
                'SDMX 2.1 sin cuenta ni clave; descarga masiva automatizada prohibida, aqui una peticion pequena con 17 series como mucho dos veces al dia. Medias mensuales, actualizacion en la primera semana completa del mes. LBMA/LME/CME fuera por licencia de pago o scraping prohibido.'
         FROM od_source WHERE code = 'imf';",
    )
    .map_err(db_err)
}

/// Sows the CryptoQuant `od_source`/`od_source_terms` rows
/// (INSERT OR IGNORE, like the EIA ones). Basic is internal
/// non-commercial use under CC BY-NC 4.0 with attribution:
/// local personal storage and derived series allowed, no
/// export or redistribution of the raw data. The key itself
/// never lands here; it lives in the OS keychain.
fn seed_cq_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('cryptoquant', 'CryptoQuant Basic', 'CryptoQuant', 'api_free_key',
             'https://cryptoquant.com', 'api_key_personal', 1, 'free', 'active',
             NULL, 'cryptoquant', 'cryptoquant',
             '15 series diarias CQ: en history.db legacy; derivados BTC/ETH (funding, open interest, liquidaciones, ratio taker, prima Coinbase, holdings de fondos BTC y su cambio diario derivado en local); sin on-chain en Basic; clave gratuita solo en el llavero.',
             '2026-12-28T00:00:00Z', '2026-12-28T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'CryptoQuant Basic CC BY-NC 4.0 uso interno no comercial (comprobado 2026-12-28)',
                'https://docs.cryptoquant.com', NULL, '2026-12-28T00:00:00Z',
                'personal_noncommercial', 1, 1, 1, 1, 0, 0, NULL, NULL,
                'CryptoQuant (Basic, CC BY-NC 4.0).',
                'solo_base_local_personal',
                'Clave gratuita Basic: 10000 creditos/mes, 10 peticiones/minuto, diario, lookback API de unos 30 dias, solo market/derivados (on-chain es Professional, unos 99 USD/mes). API en aplicaciones propias internas no comerciales; no distribuir datos crudos ni revender. Creditos por llamada no publicados: 10 llamadas agrupadas como mucho una vez al dia, espaciadas 6 s, con contador local mensual; medir el consumo real en la cuenta CryptoQuant tras la primera sync. Historico inicial de unos 30 dias que crece en local; un hueco mayor no se recupera en Basic.'
         FROM od_source WHERE code = 'cryptoquant';",
    )
    .map_err(db_err)
}

/// Sows the New York Fed `od_source`/`od_source_terms` rows
/// (INSERT OR IGNORE, like the Fiscal Data ones). The Bank's
/// terms (updated 2023-06-09, checked 2026-12-28) licence
/// personal or business use, automated access that does not
/// burden the site, downloading/storing, copying/distributing
/// and creating derivatives, with attribution, no implied
/// endorsement and derivatives labelled: so the locally
/// derived recession probability (Treasury inputs, themselves
/// open official) is exportable and redistributable with that
/// attribution, not personal-only. EFFR is live only and gets
/// no series row.
fn seed_nyfed_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('nyfed', 'New York Fed', 'Federal Reserve Bank of New York', 'official',
             'https://www.newyorkfed.org', 'public_no_key', 0, 'free', 'active',
             NULL, 'nyfed', 'nyfed',
             'EFFR en vivo sin guardar (NYFED:EFFR) y probabilidad de recesion a 12 meses derivada en local (NYFED:REC_PROB) desde UST:3M10Y con el modelo publicado; fichero oficial allmonth.xls solo manual, no se descarga ni se parsea.',
             '2026-12-28T00:00:00Z', '2026-12-28T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Terminos NY Fed 2023-06-09 (comprobado 2026-12-28)',
                'https://newyorkfed.org/privacy/termsofuse', '2023-06-09T00:00:00Z', '2026-12-28T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                '© 2026 Federal Reserve Bank of New York. Content from the New York Fed subject to the Terms of Use at newyorkfed.org.',
                'almacenamiento_local_sin_plazo',
                'Licencia no exclusiva para uso personal o empresarial; acceso automatizado si no dana el sitio; descargar, almacenar, copiar, distribuir y crear derivados permitidos con atribucion, sin implicar respaldo y con los derivados etiquetados. REC_PROB se deriva en local del spread del Tesoro (UST:3M10Y) sin peticion nueva; no es prevision oficial. ICE MOVE y Cboe put/call no se implementan: licencia ICE y consentimiento escrito Cboe respectivamente.'
         FROM od_source WHERE code = 'nyfed';",
    )
    .map_err(db_err)
}

/// Sows the CFTC COT `od_source`/`od_source_terms` rows.
/// Public-domain government data: storage, derivation
/// and personal export allowed with attribution.
fn seed_cot_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('cftc-cot', 'CFTC COT', 'U.S. Commodity Futures Trading Commission', 'api_free_key',
             'https://www.cftc.gov/MarketReports/CommitmentsofTraders/index.htm', 'public_no_key', 0, 'free', 'active',
             NULL, 'cftc-cot', 'cftc-cot',
             '12 series COT: en history.db legacy; posicionamiento neto especulativo semanal como % del open interest (leveraged funds TFF, managed money Disaggregated), derivado en local desde los conteos publicados.',
             '2026-12-28T00:00:00Z', '2026-12-28T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Dominio publico con atribucion CFTC (comprobado 2026-12-28)',
                'https://www.cftc.gov/WebPolicy/index.htm', NULL, '2026-12-28T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: U.S. Commodity Futures Trading Commission (CFTC), Commitments of Traders.',
                'almacenamiento_local_sin_plazo',
                'Socrata publicreporting.cftc.gov sin clave ni token; dos datasets paginados y espaciados como mucho una vez al dia. Posiciones del martes, publicacion viernes 15:30 ET; fecha guardada = martes. Indices consolidados mini+micro con historico desde 2010.'
         FROM od_source WHERE code = 'cftc-cot';",
    )
    .map_err(db_err)
}

/// Sows the BIS `od_source`/`od_source_terms` rows. BIS
/// statistics are usable without restriction citing the
/// BIS: storage and personal export allowed.
fn seed_bis_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('bis', 'BIS statistics', 'Bank for International Settlements', 'api_free_key',
             'https://data.bis.org/', 'public_no_key', 0, 'free', 'active',
             NULL, 'bis', 'bis',
             '19 series BIS: en history.db legacy; credito privado/PIB, credit gap, DSR, vivienda real, REER y tipos oficiales JP/GB/CN, trimestral/mensual SDMX sin clave.',
             '2026-12-28T00:00:00Z', '2026-12-28T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Uso sin restricciones citando al BIS (comprobado 2026-12-28)',
                'https://data.bis.org/help/legal', NULL, '2026-12-28T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Bank for International Settlements (BIS) statistics.',
                'almacenamiento_local_sin_plazo',
                'SDMX REST v2 sin clave, una peticion CSV pequena por serie como mucho una vez al dia, espaciadas; version de dataflow 1.0 y 2.0 si la primera responde vacia. Trimestral fechado al primer mes del trimestre.'
         FROM od_source WHERE code = 'bis';",
    )
    .map_err(db_err)
}

/// Sows the housing `od_source`/`od_source_terms` rows that
/// no other catalogue has: FHFA and MIVAU, both free to
/// store and export citing them.
fn seed_housing_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('fhfa', 'FHFA House Price Index', 'Federal Housing Finance Agency', 'api_free_key',
             'https://www.fhfa.gov/data/hpi', 'public_no_key', 0, 'free', 'active',
             NULL, 'fhfa', 'fhfa',
             'Series FHFA: en history.db legacy; indice de compraventa por estado y area metropolitana de EE. UU., trimestral desestacionalizado.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z'),
            ('mivau', 'Valor tasado de la vivienda', 'Ministerio de Vivienda y Agenda Urbana', 'api_free_key',
             'https://www.mivau.gob.es/', 'public_no_key', 0, 'free', 'active',
             NULL, 'mivau', 'mivau',
             'Series MIVAU: en history.db legacy; valor tasado medio en euros por metro cuadrado, por provincia, trimestral. Es tasacion, no precio de venta.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Obra del gobierno de EE. UU., citando a la FHFA (comprobado 2026-12-29)',
                'https://www.fhfa.gov/data/hpi', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Federal Housing Finance Agency (FHFA), House Price Index.',
                'almacenamiento_local_sin_plazo',
                'Dos ficheros de texto sin clave, como mucho cada tres dias. Trimestral fechado al primer dia del trimestre.'
         FROM od_source WHERE code = 'fhfa'
         UNION ALL
         SELECT id, 'CC BY 4.0 citando al ministerio (comprobado 2026-12-29)',
                'https://creativecommons.org/licenses/by/4.0/', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Ministerio de Vivienda y Agenda Urbana (MIVAU).',
                'almacenamiento_local_sin_plazo',
                'Un CSV sin clave, como mucho cada tres dias. El fichero escribe 0 donde no hay dato y se omite. Trimestral fechado al primer dia del trimestre.'
         FROM od_source WHERE code = 'mivau';",
    )
    .map_err(db_err)
}

/// The housing series that come from one source.
fn housing_ids(source: &'static str) -> impl Iterator<Item = &'static str> {
    housing::CATALOG
        .iter()
        .filter(move |s| s.feed.source_id() == source)
        .map(|s| s.id.as_str())
}

fn insert_housing_rows(tx: &rusqlite::Transaction, wanted: impl Fn(&housing::Series) -> bool) -> Result<()> {
    for s in housing::CATALOG.iter().filter(|s| wanted(s)) {
        insert_series_row(
            tx,
            &s.id,
            &s.name,
            s.feed.source(),
            s.feed.licence(),
            s.feed.frequency(),
            s.feed.units(),
            s.feed.adjusted(),
            s.feed.category(),
            s.note,
        )?;
    }
    Ok(())
}

/// Sows the Deribit `od_source`/`od_source_terms` rows.
/// Market data for personal use only: local storage,
/// never exported or redistributed.
fn seed_deribit_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('deribit', 'Deribit DVOL', 'Deribit', 'api_free_key',
             'https://docs.deribit.com/', 'public_no_key', 0, 'free', 'active',
             NULL, 'deribit', 'deribit',
             '2 series DERIBIT: en history.db legacy; DVOL BTC/ETH diario en % desde 2021-03, uso personal, sin exportar.',
             '2026-12-28T00:00:00Z', '2026-12-28T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Market data solo uso personal (comprobado 2026-12-28)',
                'https://docs.deribit.com/', NULL, '2026-12-28T00:00:00Z',
                'personal_only', 1, 1, 1, 1, 0, 0, NULL, NULL,
                'Source: Deribit DVOL index.',
                'almacenamiento_local_sin_plazo',
                'API publica sin clave, dos llamadas como mucho dos veces al dia. Agregar/revender/publicar/reenviar exige aprobacion escrita: personal_only, sin exportar ni redistribuir.'
         FROM od_source WHERE code = 'deribit';",
    )
    .map_err(db_err)
}

/// Sows the `od_source`/`od_source_terms` rows of the stress and
/// risk gauges: open data, exported with their attribution.
fn seed_risk_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('ofr', 'OFR Financial Stress Index', 'Office of Financial Research', 'api_free_key',
             'https://www.financialresearch.gov/financial-stress-index/', 'public_no_key', 0, 'free', 'active',
             NULL, 'ofr', 'ofr',
             'Series OFR: en history.db; indice diario desde 2000 y sus partes por mercado y por region.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Obra del Gobierno de EE. UU. (comprobado 2026-12-29)',
                'https://www.financialresearch.gov/financial-stress-index/', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Office of Financial Research, OFR Financial Stress Index.',
                'almacenamiento_local_sin_plazo',
                'Un CSV sin clave, como mucho dos veces al dia.'
         FROM od_source WHERE code = 'ofr';
         INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('gpr', 'Geopolitical Risk Index', 'Dario Caldara y Matteo Iacoviello', 'api_free_key',
             'https://www.matteoiacoviello.com/gpr.htm', 'public_no_key', 0, 'free', 'active',
             NULL, 'gpr', 'gpr',
             'Series GPR: en history.db; indice diario y mensual desde 1985, y porcentaje de articulos por pais.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'CC BY (comprobado 2026-12-29)',
                'https://www.matteoiacoviello.com/gpr.htm', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Dario Caldara and Matteo Iacoviello, Geopolitical Risk Index.',
                'almacenamiento_local_sin_plazo',
                'Dos hojas de calculo sin clave: la diaria como mucho dos veces al dia, la mensual cada tres dias.'
         FROM od_source WHERE code = 'gpr';
         INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('epu', 'Economic Policy Uncertainty', 'PolicyUncertainty.com', 'api_free_key',
             'https://www.policyuncertainty.com/', 'public_no_key', 0, 'free', 'active',
             NULL, 'epu', 'epu',
             'Series EPU: en history.db; indices mensuales por pais y diario de EE. UU. desde 1985.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'CC BY 4.0 (comprobado 2026-12-29)',
                'https://www.policyuncertainty.com/', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Economic Policy Uncertainty, Baker, Bloom and Davis and country authors, PolicyUncertainty.com.',
                'almacenamiento_local_sin_plazo',
                'Dos ficheros sin clave: el diario como mucho dos veces al dia, el mensual cada tres dias.'
         FROM od_source WHERE code = 'epu';",
    )
    .map_err(db_err)
}

/// Sows the `od_source`/`od_source_terms` rows of the two central
/// banks: open data, exported with their attribution.
fn seed_central_bank_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('boe', 'Bank of England', 'Bank of England', 'api_free_key',
             'https://www.bankofengland.co.uk/legal', 'public_no_key', 0, 'free', 'active',
             NULL, 'boe', 'boe',
             'Series BOE: en history.db; tipos, deuda publica, hipotecas, dinero y balance.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'OGL v3.0 (comprobado 2026-12-29)',
                'https://www.bankofengland.co.uk/legal', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Bank of England. Contains data licensed under the Open Government Licence v3.0.',
                'almacenamiento_local_sin_plazo',
                'Tres peticiones sin clave como mucho dos veces al dia. Fuera quedan los tipos de cambio y los datos de LSEG, que la licencia excluye.'
         FROM od_source WHERE code = 'boe';
         INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('boc', 'Bank of Canada', 'Bank of Canada', 'api_free_key',
             'https://www.bankofcanada.ca/terms/', 'public_no_key', 0, 'free', 'active',
             NULL, 'boc', 'boc',
             'Series BOC: en history.db; tipos, inflacion, balance y materias primas.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Uso libre citando al Banco (comprobado 2026-12-29)',
                'https://www.bankofcanada.ca/terms/', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Bank of Canada.',
                'almacenamiento_local_sin_plazo',
                'Tres peticiones sin clave como mucho dos veces al dia. Fuera quedan los rendimientos de CanDeal y los tipos de cambio de LSEG, que el Banco no puede ceder.'
         FROM od_source WHERE code = 'boc';",
    )
    .map_err(db_err)
}

/// Sows the BLS `od_source`/`od_source_terms` rows: public domain.
fn seed_bls_source(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('bls', 'BLS', 'US Bureau of Labor Statistics', 'api_free_key',
             'https://www.bls.gov/developers/termsOfService.htm', 'public_no_key', 0, 'free', 'active',
             NULL, 'bls', 'bls',
             'Series BLS: en history.db; empleo, precios, salarios y productividad de EE. UU.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Dominio publico (comprobado 2026-12-29)',
                'https://www.bls.gov/developers/termsOfService.htm', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: US Bureau of Labor Statistics. BLS.gov cannot vouch for the data or analyses derived from these data after the data have been retrieved from BLS.gov.',
                'almacenamiento_local_sin_plazo',
                'API v1 sin clave: 25 peticiones al dia por conexion; aqui una por actualizacion y dos mas, una vez, para el historico.'
         FROM od_source WHERE code = 'bls';",
    )
    .map_err(db_err)
}

/// Sows the OECD's `od_source`/`od_source_terms` rows: CC BY 4.0.
fn seed_oecd_source(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('oecd-cli', 'OECD CLI', 'OECD', 'api_free_key',
             'https://www.oecd.org/en/about/terms-conditions.html', 'public_no_key', 0, 'free', 'active',
             NULL, 'oecd-cli', 'oecd-cli',
             'Series OECD: en history.db; indicador adelantado y confianza por pais.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'CC BY 4.0 (comprobado 2026-12-29)',
                'https://www.oecd.org/en/about/terms-conditions.html', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: OECD, Composite leading indicators (CC BY 4.0).',
                'almacenamiento_local_sin_plazo',
                'Una peticion sin clave cada tres dias, con todo el historico porque se revisa entero.'
         FROM od_source WHERE code = 'oecd-cli';",
    )
    .map_err(db_err)
}

/// Sows the World Bank's `od_source`/`od_source_terms` rows: CC BY 4.0.
fn seed_world_bank_source(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('world-bank', 'World Bank WDI', 'World Bank', 'api_free_key',
             'https://datacatalog.worldbank.org/public-licenses', 'public_no_key', 0, 'free', 'active',
             NULL, 'world-bank', 'world-bank',
             'Series WB: en history.db; bolsa, credito, PIB, reservas y comercio por pais, anuales.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'CC BY 4.0 (comprobado 2026-12-29)',
                'https://datacatalog.worldbank.org/public-licenses', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: World Bank, World Development Indicators (CC BY 4.0).',
                'almacenamiento_local_sin_plazo',
                'Una peticion sin clave por indicador cada 30 dias. Los metadatos de cada indicador dicen CC BY-4.0.'
         FROM od_source WHERE code = 'world-bank';",
    )
    .map_err(db_err)
}

/// Sows Alternative.me's `od_source`/`od_source_terms` rows: free with
/// its name next to the figure.
fn seed_fear_greed_source(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('fear-greed', 'Crypto Fear & Greed', 'Alternative.me', 'api_free_key',
             'https://alternative.me/crypto/fear-and-greed-index/', 'public_no_key', 0, 'free', 'active',
             NULL, 'fear-greed', 'fear-greed',
             'Serie FNG:CRYPTO en history.db; miedo y codicia de cripto, diaria desde 2018.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Uso libre con el nombre junto al dato (comprobado 2026-12-29)',
                'https://alternative.me/crypto/fear-and-greed-index/', NULL, '2026-12-29T00:00:00Z',
                'personal_only', 1, NULL, 1, 1, 0, 0, NULL, NULL,
                'Source: Alternative.me, Crypto Fear & Greed Index.',
                'almacenamiento_local_sin_plazo',
                'Dos peticiones sin clave al dia como mucho. No usar para hacerse pasar por ellos; no dicen nada de guardar.'
         FROM od_source WHERE code = 'fear-greed';",
    )
    .map_err(db_err)
}

/// Sows Kenneth French's `od_source`/`od_source_terms` rows: one's own
/// use, never passed on.
fn seed_factors_source(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('fama-french', 'Fama-French factors', 'Kenneth R. French', 'api_free_key',
             'https://mba.tuck.dartmouth.edu/pages/faculty/ken.french/data_library.html', 'public_no_key', 0, 'free', 'active',
             NULL, 'fama-french', 'fama-french',
             'Series FF: en history.db; factores de bolsa de EE. UU. y Europa, mensuales, en indice acumulado.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Uso propio, sin redistribuir (comprobado 2026-12-29)',
                'https://mba.tuck.dartmouth.edu/pages/faculty/ken.french/data_library.html', NULL, '2026-12-29T00:00:00Z',
                'personal_only', 1, NULL, 1, 1, 0, 0, NULL, NULL,
                'Copyright Eugene F. Fama and Kenneth R. French.',
                'almacenamiento_local_sin_plazo',
                'Cuatro ficheros sin clave por semana. Prohiben redistribuir los datos, tambien dentro de un programa: cada copia descarga los suyos.'
         FROM od_source WHERE code = 'fama-french';",
    )
    .map_err(db_err)
}

/// Sows growthepie's `od_source`/`od_source_terms` rows: CC BY-NC 4.0.
fn seed_growthepie_source(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('growthepie', 'growthepie', 'growthepie', 'api_free_key',
             'https://docs.growthepie.com/api', 'public_no_key', 0, 'free', 'active',
             NULL, 'growthepie', 'growthepie',
             'Series GTP: en history.db; actividad diaria de Ethereum y sus redes de capa 2.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'CC BY-NC 4.0 (comprobado 2026-12-29)',
                'https://docs.growthepie.com/api', NULL, '2026-12-29T00:00:00Z',
                'personal_noncommercial', 1, 1, 1, 1, 0, 0, NULL, NULL,
                'Source: growthepie, https://www.growthepie.com.',
                'almacenamiento_local_sin_plazo',
                'Una peticion sin clave dos veces al dia como mucho; cuatro la primera vez. Anuncian un plan de pago para uso comercial en enero de 2027 y avisan de que el acceso puede cambiar.'
         FROM od_source WHERE code = 'growthepie';",
    )
    .map_err(db_err)
}

/// Sows the Department of Agriculture's `od_source`/`od_source_terms`
/// rows: public domain.
fn seed_psd_source(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('usda-psd', 'USDA PSD Online', 'U.S. Department of Agriculture', 'api_free_key',
             'https://apps.fas.usda.gov/psdonline/', 'public_no_key', 0, 'free', 'active',
             NULL, 'usda-psd', 'usda-psd',
             'Series PSD: en history.db; cosechas, consumo y existencias por campana, mundo y EE. UU.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Dominio publico (comprobado 2026-12-29)',
                'https://apps.fas.usda.gov/psdonline/', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: U.S. Department of Agriculture, PSD Online.',
                'almacenamiento_local_sin_plazo',
                'Cinco ficheros sin clave cada tres dias como mucho. El departamento los renueva una vez al mes.'
         FROM od_source WHERE code = 'usda-psd';",
    )
    .map_err(db_err)
}

/// Sows the `od_source`/`od_source_terms` rows of the OFR's two
/// monitors: public domain.
fn seed_ofr_monitors_source(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('ofr-monitors', 'OFR monitors', 'Office of Financial Research', 'api_free_key',
             'https://www.financialresearch.gov/hedge-fund-monitor/api/', 'public_no_key', 0, 'free', 'active',
             NULL, 'ofr-monitors', 'ofr-monitors',
             'Series HFM: y STFM: en history.db; fondos de cobertura, repo, fondos monetarios y entregas fallidas de EE. UU.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Dominio publico (comprobado 2026-12-29)',
                'https://www.financialresearch.gov/hedge-fund-monitor/api/', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Office of Financial Research.',
                'almacenamiento_local_sin_plazo',
                'Dos peticiones sin clave: la de financiacion una vez al dia como mucho y la de fondos cada tres dias.'
         FROM od_source WHERE code = 'ofr-monitors';",
    )
    .map_err(db_err)
}

/// Sows the `od_source`/`od_source_terms` rows of Japan's two sources:
/// the Bank's for non-commercial use, the Ministry's open.
fn seed_japan_sources(tx: &rusqlite::Transaction) -> Result<()> {
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('boj', 'Bank of Japan', 'Bank of Japan', 'api_free_key',
             'https://www.stat-search.boj.or.jp/info/notice_en.html', 'public_no_key', 0, 'free', 'active',
             NULL, 'boj', 'boj',
             'Series BOJ: en history.db; tipos, dinero, precios, balance y encuesta Tankan de Japon.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Copia no comercial citando la fuente (comprobado 2026-12-29)',
                'https://www.stat-search.boj.or.jp/info/notice_en.html', NULL, '2026-12-29T00:00:00Z',
                'personal_noncommercial', 1, 1, 1, 1, 0, 0, NULL, NULL,
                'This service uses the API provided by the \"Bank of Japan Time-Series Data Search.\" The Bank of Japan does not guarantee the content of the service.',
                'almacenamiento_local_sin_plazo',
                'Doce peticiones sin clave: la diaria dos veces al dia como mucho, el resto cada tres dias. Piden que se les avise por correo si se publica un servicio que use la API.'
         FROM od_source WHERE code = 'boj';
         INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('mof-japan', 'Ministry of Finance, Japan', 'Ministry of Finance, Japan', 'api_free_key',
             'https://www.mof.go.jp/english/about_mof/notice/index.html', 'public_no_key', 0, 'free', 'active',
             NULL, 'mof-japan', 'mof-japan',
             'Series JGB: en history.db; rendimientos diarios de la deuda publica de Japon desde 1974.',
             '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z');
         INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Public Data License 1.0 (comprobado 2026-12-29)',
                'https://www.mof.go.jp/english/about_mof/notice/index.html', NULL, '2026-12-29T00:00:00Z',
                'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
                'Source: Ministry of Finance, Japan, Interest Rate.',
                'almacenamiento_local_sin_plazo',
                'Un fichero sin clave con el mes en curso dos veces al dia como mucho, y otro con todo lo anterior al empezar cada mes.'
         FROM od_source WHERE code = 'mof-japan';",
    )
    .map_err(db_err)
}

/// One catalogue row into the legacy `series` table
/// (insert or refresh), shared by the COT/BIS/Deribit
/// registrations.
#[allow(clippy::too_many_arguments)]
fn insert_series_row(
    tx: &rusqlite::Transaction,
    id: &str,
    name: &str,
    source: &str,
    licence: &str,
    frequency: &str,
    units: &str,
    adjusted: bool,
    category: &str,
    note: &str,
) -> Result<()> {
    tx.execute(
        "INSERT INTO series (id, name, source, licence, frequency, units, adjusted, category, note)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(id) DO UPDATE SET name=?2, source=?3, licence=?4,
             frequency=?5, units=?6, adjusted=?7, category=?8, note=?9",
        params![
            id,
            name,
            source,
            licence,
            frequency,
            units,
            adjusted as i64,
            category,
            note
        ],
    )
    .map_err(db_err)?;
    Ok(())
}

/// Marks the catalogue's series `active` in `od_series` (creating
/// rows the catalogue backfill could not, e.g. on a fresh database;
/// a series created here backfills any legacy observations it
/// already had) and the rest of those sources' series `retired`.
/// No-op while the od_* migration has not applied.
fn sync_od_catalog(tx: &rusqlite::Transaction, ids: Vec<&str>, source_codes: &[&str]) -> Result<()> {
    // Only once v1.1 is really in place: a failed/rolled-back
    // migration must never break the legacy catalogue registration.
    if od_schema_version(tx).as_deref() != Some("1.1") {
        return Ok(());
    }
    let mut created: Vec<&str> = Vec::new();
    for id in &ids {
        let known: bool = tx
            .query_row(
                "SELECT COUNT(*) FROM od_series WHERE legacy_series_id = ?1",
                params![id],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n > 0)
            .unwrap_or(false);
        if !known {
            created.push(id);
        }
        tx.execute(
            "INSERT INTO od_series
                (code, name, metric_id, source_id, terms_id, external_code,
                 frequency_code, calendar_timezone, unit, adjustment_default,
                 licence_class, personal_only, store_allowed, display_allowed,
                 export_allowed, redistribute_allowed, attribution_text,
                 retention_policy_id, status, notes, legacy_series_id,
                 legacy_source_text, legacy_category, legacy_licence_text,
                 legacy_frequency_text, legacy_adjusted, legacy_updated_at_ms,
                 created_at, updated_at)
             SELECT
                CASE WHEN ls.id LIKE 'ECB:%' OR ls.id LIKE 'ESTAT:%'
                       OR ls.id LIKE 'INE:%' OR ls.id LIKE 'BDE:%'
                       OR ls.id LIKE 'CM:%' OR ls.id LIKE 'BGEO:%'
                       OR ls.id LIKE 'LLAMA:%' OR ls.id LIKE 'EIA:%' OR ls.id LIKE 'UST:%'
                       OR ls.id LIKE 'FD:%' OR ls.id LIKE 'IMF:%' OR ls.id LIKE 'CQ:%' OR ls.id LIKE 'NYFED:%' OR ls.id LIKE 'COT:%' OR ls.id LIKE 'BIS:%' OR ls.id LIKE 'FHFA:%' OR ls.id LIKE 'MIVAU:%' OR ls.id LIKE 'DERIBIT:%' OR ls.id LIKE 'OFR:%' OR ls.id LIKE 'GPR:%' OR ls.id LIKE 'EPU:%' OR ls.id LIKE 'BOE:%' OR ls.id LIKE 'BOC:%' OR ls.id LIKE 'BLS:%' OR ls.id LIKE 'OECD:%' OR ls.id LIKE 'WB:%' OR ls.id LIKE 'FNG:%' OR ls.id LIKE 'FF:%' OR ls.id LIKE 'GTP:%' OR ls.id LIKE 'BOJ:%' OR ls.id LIKE 'JGB:%' OR ls.id LIKE 'PSD:%' OR ls.id LIKE 'HFM:%' OR ls.id LIKE 'STFM:%' OR ls.id LIKE 'BW:%' THEN ls.id
                     ELSE 'FRED:' || ls.id END,
                ls.name,
                (SELECT id FROM od_metric WHERE code = 'observation_value'),
                src.id,
                (SELECT t.id FROM od_source_terms t WHERE t.source_id = src.id
                 ORDER BY t.checked_at DESC, t.id DESC LIMIT 1),
                ls.id,
                CASE WHEN ls.frequency IN ('daily','weekly','monthly','quarterly','annual')
                     THEN ls.frequency ELSE 'irregular' END,
                'UTC', ls.units,
                CASE WHEN ls.adjusted = 1 THEN 'seasonally_adjusted' ELSE 'none' END,
                CASE WHEN ls.id = 'ECB:EURIBOR12M' THEN 'personal_only'
                     WHEN src.code = 'fred' THEN 'grey_area_local_only'
                     WHEN src.code = 'coinmetrics' THEN 'personal_noncommercial'
                     WHEN src.code = 'bgeometrics' THEN 'personal_only'
                     WHEN src.code = 'defillama' THEN 'personal_noncommercial'
                     WHEN src.code = 'imf' THEN 'personal_only'
                     WHEN src.code = 'cryptoquant' THEN 'personal_noncommercial'
                     WHEN src.code = 'deribit' THEN 'personal_only'
                     WHEN src.code = 'fear-greed' THEN 'personal_only'
                     WHEN src.code = 'fama-french' THEN 'personal_only'
                     WHEN src.code = 'growthepie' THEN 'personal_noncommercial'
                     WHEN src.code = 'boj' THEN 'personal_noncommercial'
                     WHEN src.code = 'manual' THEN 'personal_only'
                     ELSE 'open_official' END,
                CASE WHEN ls.id = 'ECB:EURIBOR12M' THEN 1
                     WHEN src.code IN ('ecb', 'eurostat', 'ine', 'bde', 'eia', 'us-treasury', 'fiscaldata', 'nyfed', 'cftc-cot', 'bis', 'fhfa', 'mivau', 'ofr', 'gpr', 'epu', 'boe', 'boc', 'bls', 'oecd-cli', 'world-bank', 'mof-japan', 'usda-psd', 'ofr-monitors') THEN 0 ELSE 1 END,
                CASE WHEN src.code IN ('fred', 'defillama', 'fear-greed', 'fama-french') THEN NULL ELSE 1 END,
                1,
                CASE WHEN ls.id = 'ECB:EURIBOR12M' THEN 0
                     WHEN src.code IN ('ecb', 'eurostat', 'ine', 'bde', 'eia', 'us-treasury', 'fiscaldata', 'nyfed', 'cftc-cot', 'bis', 'fhfa', 'mivau', 'ofr', 'gpr', 'epu', 'boe', 'boc', 'bls', 'oecd-cli', 'world-bank', 'mof-japan', 'usda-psd', 'ofr-monitors') THEN 1 ELSE 0 END,
                CASE WHEN ls.id = 'ECB:EURIBOR12M' THEN 0
                     WHEN src.code IN ('ecb', 'eurostat', 'ine', 'bde', 'eia', 'us-treasury', 'fiscaldata', 'nyfed', 'cftc-cot', 'bis', 'fhfa', 'mivau', 'ofr', 'gpr', 'epu', 'boe', 'boc', 'bls', 'oecd-cli', 'world-bank', 'mof-japan', 'usda-psd', 'ofr-monitors') THEN 1 ELSE 0 END,
                ls.licence,
                (SELECT id FROM od_retention_policy WHERE code = 'macro_long'),
                'active', ls.note, ls.id, ls.source, ls.category, ls.licence,
                ls.frequency, ls.adjusted, ls.updated_at,
                strftime('%Y-%m-%dT%H:%M:%SZ', 'now'),
                strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             FROM series ls
             JOIN od_source src ON src.code =
                CASE WHEN ls.id LIKE 'ECB:%' THEN 'ecb'
                     WHEN ls.id LIKE 'ESTAT:%' THEN 'eurostat'
                     WHEN ls.id LIKE 'INE:%' THEN 'ine'
                     WHEN ls.id LIKE 'BDE:%' THEN 'bde'
                     WHEN ls.id LIKE 'CM:%' THEN 'coinmetrics'
                     WHEN ls.id LIKE 'BGEO:%' THEN 'bgeometrics'
                     WHEN ls.id LIKE 'LLAMA:%' THEN 'defillama'
                     WHEN ls.id LIKE 'BW:%' THEN 'manual'
                     WHEN ls.id LIKE 'EIA:%' THEN 'eia'
                     WHEN ls.id LIKE 'UST:%' THEN 'us-treasury'
                     WHEN ls.id LIKE 'FD:%' THEN 'fiscaldata'
                     WHEN ls.id LIKE 'IMF:%' THEN 'imf'
                     WHEN ls.id LIKE 'CQ:%' THEN 'cryptoquant'
                     WHEN ls.id LIKE 'NYFED:%' THEN 'nyfed'
                     WHEN ls.id LIKE 'COT:%' THEN 'cftc-cot'
                     WHEN ls.id LIKE 'BIS:%' THEN 'bis'
                     WHEN ls.id LIKE 'FHFA:%' THEN 'fhfa'
                     WHEN ls.id LIKE 'MIVAU:%' THEN 'mivau'
                     WHEN ls.id LIKE 'DERIBIT:%' THEN 'deribit'
                     WHEN ls.id LIKE 'OFR:%' THEN 'ofr'
                     WHEN ls.id LIKE 'GPR:%' THEN 'gpr'
                     WHEN ls.id LIKE 'EPU:%' THEN 'epu'
                     WHEN ls.id LIKE 'BOE:%' THEN 'boe'
                     WHEN ls.id LIKE 'BOC:%' THEN 'boc'
                     WHEN ls.id LIKE 'BLS:%' THEN 'bls'
                     WHEN ls.id LIKE 'OECD:%' THEN 'oecd-cli'
                     WHEN ls.id LIKE 'WB:%' THEN 'world-bank'
                     WHEN ls.id LIKE 'FNG:%' THEN 'fear-greed'
                     WHEN ls.id LIKE 'FF:%' THEN 'fama-french'
                     WHEN ls.id LIKE 'GTP:%' THEN 'growthepie'
                     WHEN ls.id LIKE 'BOJ:%' THEN 'boj'
                     WHEN ls.id LIKE 'JGB:%' THEN 'mof-japan'
                     WHEN ls.id LIKE 'PSD:%' THEN 'usda-psd'
                     WHEN ls.id LIKE 'HFM:%' OR ls.id LIKE 'STFM:%' THEN 'ofr-monitors'
                     ELSE 'fred' END
             WHERE ls.id = ?1
             ON CONFLICT(legacy_series_id) DO UPDATE SET
                status = 'active', name = excluded.name,
                source_id = excluded.source_id, terms_id = excluded.terms_id,
                licence_class = excluded.licence_class,
                personal_only = excluded.personal_only,
                store_allowed = excluded.store_allowed,
                export_allowed = excluded.export_allowed,
                redistribute_allowed = excluded.redistribute_allowed,
                attribution_text = excluded.attribution_text,
                updated_at = excluded.updated_at",
            params![id],
        )
        .map_err(db_err)?;
    }
    let sources = source_codes
        .iter()
        .map(|c| format!("'{c}'"))
        .collect::<Vec<_>>()
        .join(",");
    let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    tx.execute(
        &format!(
            "UPDATE od_series SET status = 'retired'
             WHERE source_id IN (SELECT id FROM od_source WHERE code IN ({sources}))
               AND legacy_series_id NOT IN ({placeholders})
               AND status != 'retired'"
        ),
        rusqlite::params_from_iter(ids.iter()),
    )
    .map_err(db_err)?;
    for id in created {
        backfill_od_observations(tx, Some(id))?;
    }
    Ok(())
}

fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

pub(crate) fn db_err(e: rusqlite::Error) -> Error {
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
        // A transformation suffix (`FRED:CPIAUCSL.YOY`) charts the
        // origin series transformed locally; see `crate::transform`.
        let (base_id, transform) = match crate::transform::parse_symbol(&sym.id) {
            Some((base, t)) => (base, Some(t)),
            None => (sym.id.clone(), None),
        };
        let base = Symbol::bare(&base_id);
        // FRED series store under their bare id; Europe series under
        // their full symbol (`ECB:DFR`, `ESTAT:HICP_EA`).
        let (key, shown) = if base.exchange() == "FRED" {
            (base.ticker().to_string(), sym.id.clone())
        } else {
            (base_id.clone(), sym.id.clone())
        };
        let h = History::open()?;
        let obs = match transform {
            Some(t) => h.transformed(&key, t),
            None => h.observations(&key),
        };
        let bars = obs_bars(&obs);
        if bars.is_empty() {
            return Err(Error::Bad(match transform {
                Some(t) => format!(
                    "{shown} has no points yet: the {} transformation is derived \
                     locally from {base_id} and needs enough stored history \
                     ({}). The app downloads the origin series by itself; if its \
                     source uses a free key, add it in Settings → Data providers.",
                    t.label(),
                    t.formula()
                ),
                None if needs_key(base.exchange()) => format!(
                    "{shown} has no data yet. It downloads by itself once your free key is in Settings → Data providers."
                ),
                None => format!("{shown} has no data yet. It downloads by itself; the first time takes a few minutes."),
            }));
        }
        Ok(bars)
    }
}

/// The stored sources that download nothing without the user's own key.
fn needs_key(exchange: &str) -> bool {
    matches!(exchange, "FRED" | "BGEO" | "EIA" | "CQ")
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
    // With 99 series one discontinued or refused id must not block
    // the rest: keep going, remember the first failure, and report
    // it at the end so the source state stays honest.
    let mut failure: Option<crate::provider::Error> = None;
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
        match fred::fetch(key, s.id, &from).and_then(|obs| h.store(s.id, &obs, now)) {
            Ok(_) => done += 1,
            Err(e) => {
                if failure.is_none() {
                    failure = Some(e);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
    // The release calendar, last month and the next two, same key. A
    // calendar failure does not fail the data update.
    let today = today_utc(now);
    if let Ok(releases) = fred::fetch_releases(key, &add_days(&today, -31), &add_days(&today, 60)) {
        let _ = h.store_releases("fred", &releases);
        h.record_sync("fred-calendar", true, None);
    }
    match failure {
        Some(e) => Err(e),
        None => Ok(done),
    }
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

pub fn add_days(date: &str, days: i64) -> String {
    date_ms(date).map_or_else(|| date.to_string(), |ms| today_utc(ms + days * 86_400_000))
}

/// Updates the Europe catalogue (ECB, Eurostat, INE and Banco de
/// España, no key) if stale:
/// one spaced request per series, whole history each time (the
/// replies are small and revisions then simply overwrite). Runs on
/// the caller's thread — call it from a background one. Each source
/// records its own sync result; one failing does not stop the other.
pub fn update_europe() -> Result<usize> {
    let mut h = History::open()?;
    h.register_europe_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    for source in ["ecb", "eurostat", "ine", "bde"] {
        let prefix = match source {
            "ecb" => "ECB:",
            "eurostat" => "ESTAT:",
            "ine" => "INE:",
            _ => "BDE:",
        };
        let mut error: Option<String> = None;
        for s in europe::CATALOG
            .iter()
            .filter(|s| s.id.starts_with(prefix) && !s.url.is_empty())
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
        if source == "ecb" {
            // The risk premium is derived from the stored legs, so
            // it also refreshes when only one leg was stale.
            let spread = europe::spread(&h.observations("ECB:ES10Y"), &h.observations("ECB:DE10Y"));
            if !spread.is_empty() {
                h.store("ECB:ESDE_SPREAD", &spread, now)?;
                done += 1;
            }
            // Currency crosses are derived from the stored euro
            // fixings the same way, so they refresh whenever a
            // leg does and never cost a request.
            for (id, num, den) in europe::FX_CROSSES {
                let derived = europe::cross(&h.observations(num), &h.observations(den));
                if !derived.is_empty() {
                    h.store(id, &derived, now)?;
                    done += 1;
                }
            }
        }
    }
    Ok(done)
}

/// Updates the Coin Metrics catalogue (no key) if stale: one
/// request per asset carrying all its metrics, the whole
/// history the first time and a 30-day overlap after that, so
/// late revisions overwrite by period. At most twice a day per
/// series (the same gate as Europe), well inside the Community
/// 10-per-6-seconds limit. Runs on the caller's thread.
pub fn update_coinmetrics() -> Result<usize> {
    let mut h = History::open()?;
    h.register_onchain_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut error: Option<String> = None;
    for (asset, prefix) in onchain::CM_ASSETS {
        let stale = onchain::CM_CATALOG
            .iter()
            .filter(|s| s.id.starts_with(prefix))
            .any(|s| now - h.updated_at(s.id) >= STALE_MS);
        if !stale {
            continue;
        }
        // Incremental only when every series of the asset has
        // data; a missing one means the full history, so a new
        // catalogue series backfills instead of starting today.
        let latest: Vec<Option<String>> = onchain::CM_CATALOG
            .iter()
            .filter(|s| s.id.starts_with(prefix))
            .map(|s| h.latest(s.id).map(|o| o.date))
            .collect();
        let from = if latest.iter().all(Option::is_some) {
            let newest = latest.iter().flatten().max().cloned().unwrap_or_default();
            add_days(&newest, -30)
        } else {
            String::new()
        };
        match onchain::fetch_coinmetrics(asset, prefix, &from) {
            Ok(by_series) if !by_series.is_empty() => {
                for (id, obs) in &by_series {
                    if !obs.is_empty() {
                        h.store(id, obs, now)?;
                        done += 1;
                    }
                }
            }
            Ok(_) => error = Some(format!("Coin Metrics returned no {asset} observations")),
            Err(e) => error = Some(e.to_string()),
        }
        std::thread::sleep(std::time::Duration::from_millis(700));
    }
    h.record_sync("coinmetrics", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates the BGeometrics catalogue with the user's free key:
/// series due once a day, stalest first, at most
/// `onchain::BGEO_BUDGET` requests per run so the free
/// 15/day (10/hour) quota keeps headroom. The whole served
/// range the first time, a 30-day overlap after that; the
/// upsert deduplicates either way. A failure on one metric is
/// recorded and does not stop the rest; a refused key or a
/// spent quota stops the run, so no more quota burns. Runs on
/// the caller's thread. Without a key this is never called:
/// the catalogue shows NoKey, not an error.
pub fn update_bgeometrics(key: &str) -> Result<usize> {
    let mut h = History::open()?;
    h.register_onchain_catalog()?;
    let now = crate::provider::now_ms();
    let updated: Vec<(&'static str, i64)> = onchain::BGEO_CATALOG
        .iter()
        .map(|s| (s.id, h.updated_at(s.id)))
        .collect();
    let mut done = 0;
    let mut error: Option<String> = None;
    for id in onchain::bgeo_due(&updated, now) {
        let Some(s) = onchain::bgeo_series(id) else {
            continue;
        };
        let from = h.latest(id).map(|o| add_days(&o.date, -30)).unwrap_or_default();
        match onchain::fetch_bgeometrics(key, s, &from) {
            Ok(obs) if !obs.is_empty() => {
                h.store(id, &obs, now)?;
                done += 1;
            }
            Ok(_) => error = Some(format!("BGeometrics returned no observations for {}", s.metric)),
            Err(e) => {
                let message = e.to_string();
                let stop = message.contains("refused the key") || message.contains("limiting requests");
                error = Some(message);
                if stop {
                    break;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(1_000));
    }
    h.record_sync("bgeometrics", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates the DeFiLlama catalogue (no key) if stale: one
/// spaced request per fetched series, the whole daily history
/// each time (the upsert deduplicates by period, so revisions
/// land and nothing duplicates). The original four series run
/// at most twice a day; fees/revenue/holders and
/// stablecoin-by-chain series at most once a day, and derived
/// series are computed locally from the stored legs after the
/// fetch. A 429/limiting reply stops the run; another failure
/// is recorded and does not stop the rest. Runs on the
/// caller's thread.
pub fn update_defillama() -> Result<usize> {
    let mut h = History::open()?;
    h.register_defi_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut error: Option<String> = None;
    for s in defi::LLAMA_CATALOG.iter().filter(|s| !defi::is_derived(s)) {
        let gate = if matches!(
            s.id,
            "LLAMA:TVL" | "LLAMA:TVL_ETH" | "LLAMA:STABLE_MCAP" | "LLAMA:STABLE_ETH"
        ) {
            STALE_MS
        } else {
            24 * 3_600_000
        };
        if now - h.updated_at(s.id) < gate {
            continue;
        }
        match defi::fetch_defillama(s) {
            Ok(obs) if !obs.is_empty() => {
                h.store(s.id, &obs, now)?;
                done += 1;
            }
            Ok(_) => error = Some(format!("DeFiLlama returned no observations for {}", s.id)),
            Err(e) => {
                let message = e.to_string();
                let stop = message.contains("limiting requests");
                error = Some(message);
                if stop {
                    break;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(1_000));
    }
    // Derived locally, in catalogue order (aggregates before
    // their means and ratios): legs are read back from the
    // database, so a partial fetch still derives what it can.
    // Nothing fetched means nothing to recompute, unless a derived
    // series has never been stored.
    let fetched = done > 0;
    for s in defi::LLAMA_CATALOG.iter().filter(|s| defi::is_derived(s)) {
        if !fetched && h.latest(s.id).is_some() {
            continue;
        }
        let legs: Vec<Vec<Observation>> = defi::derived_legs(s.metric)
            .iter()
            .map(|id| h.observations(id))
            .collect();
        let obs = defi::derive(s.metric, &legs);
        if !obs.is_empty() {
            h.store(s.id, &obs, now + 1)?;
            done += 1;
        }
    }
    h.record_sync("defillama", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates the EIA energy catalogue with the user's free key
/// if stale: one spaced request per series (paging past the
/// 5,000-row cap), the whole history the first time and a
/// 30-day overlap after that, so revisions overwrite by
/// period. At most twice a day per series, far inside EIA's
/// published throttle guide. A failure on one series is
/// recorded and does not stop the rest; a refused key stops
/// the run. Runs on the caller's thread. Without a key this
/// is never called: the catalogue shows NoKey, not an error.
pub fn update_eia(key: &str) -> Result<usize> {
    let mut h = History::open()?;
    h.register_eia_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut error: Option<String> = None;
    for s in eia::CATALOG {
        if now - h.updated_at(s.id) < STALE_MS {
            continue;
        }
        let from = h.latest(s.id).map(|o| add_days(&o.date, -30)).unwrap_or_default();
        match eia::fetch(key, s, &from) {
            Ok(obs) if !obs.is_empty() => {
                h.store(s.id, &obs, now)?;
                done += 1;
            }
            Ok(_) => error = Some(format!("EIA returned no observations for {}", s.series_id)),
            Err(e) => {
                let message = e.to_string();
                let stop = message.contains("refused the key");
                error = Some(message);
                if stop {
                    break;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(1_000));
    }
    h.record_sync("eia", error.is_none(), error.as_deref());
    Ok(done)
}

/// Derives and stores `NYFED:REC_PROB` from the stored daily
/// `UST:3M10Y` spread. Returns whether anything was stored;
/// an empty spread stores nothing and is not an error.
fn derive_recession(h: &mut History, now: i64) -> Result<bool> {
    let derived = nyfed::recession_observations(&h.observations("UST:3M10Y"));
    if derived.is_empty() {
        return Ok(false);
    }
    h.store(nyfed::REC_PROB_ID, &derived, now)?;
    Ok(true)
}

/// Updates the Treasury bonds catalogue (no key) if stale:
/// one spaced request per dataset-year. The first run
/// backfills every published year (nominal from 1990, real
/// from 2003, bills from 2002), storing each year as it
/// lands and remembering how far it got in `app_meta`, so
/// closing the app mid-backfill resumes instead of silently
/// keeping a partial history. Once backfilled, only the
/// current and previous year refresh (revisions), at most
/// twice a day. Breakevens and spreads are then derived
/// from the stored legs, costing no request, and so is the
/// New York Fed recession probability (`NYFED:REC_PROB`)
/// from the monthly average 3M10Y spread. A failure on
/// one dataset-year is recorded and does not stop the rest.
/// Runs on the caller's thread.
pub fn update_treasury() -> Result<usize> {
    let mut h = History::open()?;
    h.register_treasury_catalog()?;
    h.register_nyfed_catalog()?;
    let now = crate::provider::now_ms();
    let this_year: i64 = today_utc(now)[..4].parse().unwrap_or(2026);
    let backfilled = treasury::DATASETS
        .iter()
        .all(|(dataset, _)| h.meta_get(&format!("treasury_backfill_{dataset}")).as_deref() == Some("done"));
    if backfilled && now - h.updated_at("UST:10Y") < STALE_MS {
        // Fresh Treasury data, but a database from before this
        // series existed has no recession probability yet:
        // derive it from the stored spread, still no request.
        if h.latest(nyfed::REC_PROB_ID).is_none() && derive_recession(&mut h, now)? {
            return Ok(1);
        }
        return Ok(0);
    }
    let mut done = 0;
    let mut error: Option<String> = None;
    // Today's curve first: the backfill below takes a couple of
    // minutes, and starts in 1990.
    if h.latest("UST:10Y").is_none() {
        for (dataset, _) in treasury::DATASETS {
            for year in [this_year, this_year - 1] {
                if let Ok(by_series) = treasury::fetch_year(dataset, year) {
                    for (id, obs) in by_series.iter().filter(|(_, o)| !o.is_empty()) {
                        h.store(id, obs, now)?;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(1_000));
            }
        }
    }
    for (dataset, first_year) in treasury::DATASETS {
        let key = format!("treasury_backfill_{dataset}");
        let through: i64 = h.meta_get(&key).and_then(|v| v.parse().ok()).unwrap_or(first_year - 1);
        let years: Vec<i64> = if h.meta_get(&key).as_deref() == Some("done") {
            vec![this_year - 1, this_year]
        } else {
            (through + 1..=this_year).collect()
        };
        for year in years {
            match treasury::fetch_year(dataset, year) {
                Ok(by_series) => {
                    for (id, obs) in &by_series {
                        if !obs.is_empty() {
                            h.store(id, obs, now)?;
                        }
                    }
                    done += 1;
                    if h.meta_get(&key).as_deref() != Some("done") {
                        h.meta_set(&key, &year.to_string());
                    }
                }
                Err(e) => {
                    error = Some(e.to_string());
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(1_000));
        }
        if error.is_none() && h.meta_get(&key).as_deref() != Some("done") {
            h.meta_set(&key, "done");
        }
    }
    for s in treasury::CATALOG {
        if let Some((a, b)) = s.legs {
            let derived = treasury::difference(&h.observations(a), &h.observations(b));
            if !derived.is_empty() {
                h.store(s.id, &derived, now)?;
                done += 1;
            }
        }
    }
    // The recession probability from the spread just derived:
    // local arithmetic on stored legs, no request, and nothing
    // stored (nor an error) while the spread is still empty.
    if derive_recession(&mut h, now)? {
        done += 1;
    }
    h.record_sync("us-treasury", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates the Fiscal Data catalogue (no key) if stale: one
/// spaced, paged request chain per dataset (debt, TGA cash,
/// monthly budget), the whole history the first time and a
/// 90-day overlap after that, so revisions overwrite by
/// period. At most twice a day per dataset; no numeric rate
/// limit is published and this stays far inside any sane
/// bound. A failure on one dataset is recorded and does not
/// stop the rest. Runs on the caller's thread.
pub fn update_fiscaldata() -> Result<usize> {
    let mut h = History::open()?;
    h.register_fiscaldata_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut error: Option<String> = None;
    for dataset in fiscaldata::DATASETS {
        if now - h.updated_at(dataset.gate()) < STALE_MS {
            continue;
        }
        let from = h
            .latest(dataset.gate())
            .map(|o| add_days(&o.date, -90))
            .unwrap_or_default();
        match fiscaldata::fetch(dataset, &from) {
            Ok(grouped) if !grouped.is_empty() => {
                for (id, obs) in &grouped {
                    if !obs.is_empty() {
                        h.store(id, obs, now)?;
                    }
                }
                done += 1;
            }
            Ok(_) => {
                error = Some(format!("Fiscal Data returned no observations for {dataset:?}"));
            }
            Err(e) => error = Some(e.to_string()),
        }
        std::thread::sleep(std::time::Duration::from_millis(1_000));
    }
    h.record_sync("fiscaldata", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates the IMF PCPS catalogue (no key) if stale: one
/// small SDMX-CSV request with the 17 metals/agriculture
/// series, the whole history from 1980 the first time and
/// a two-year overlap after that, so revisions overwrite
/// by period. At most twice a day; the IMF prohibits bulk
/// automated downloading and this is nowhere near it.
/// Runs on the caller's thread.
pub fn update_imf() -> Result<usize> {
    let mut h = History::open()?;
    h.register_imf_catalog()?;
    let now = crate::provider::now_ms();
    if now - h.updated_at(imf::GATE) < STALE_MS {
        return Ok(0);
    }
    let from_year = h
        .latest(imf::GATE)
        .and_then(|o| o.date[..4].parse::<i64>().ok())
        .map(|y| y - 2)
        .unwrap_or(1980);
    let mut error: Option<String> = None;
    let mut done = 0;
    match imf::fetch(from_year) {
        Ok(grouped) if !grouped.is_empty() => {
            for (id, obs) in &grouped {
                if !obs.is_empty() {
                    h.store(id, obs, now)?;
                }
            }
            done = 1;
        }
        Ok(_) => error = Some("IMF PCPS returned no observations".to_string()),
        Err(e) => error = Some(e.to_string()),
    }
    h.record_sync("imf", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates the CryptoQuant Basic catalogue with the user's
/// free key if stale: ten grouped endpoint calls (fields
/// shared per reply) at most once a day, spaced 6 seconds
/// (the Basic 10/minute bound), each attempted call counted
/// in the local monthly ledger because credits per call are
/// not published. The first sync asks the last 35 days (the
/// API serves about 30 on Basic); later ones overlap the
/// newest stored day by a week, clamped to the same window,
/// so a gap longer than the lookback stays a gap and is
/// never papered over. The fund flow is derived from the
/// stored holdings afterwards, costing no call. A refused
/// key, spent credits, data outside the plan or rate
/// limiting stops the run; any other failure is recorded
/// and the rest still syncs. Runs on the caller's thread.
/// Without a key this is never called: the catalogue shows
/// NoKey, not an error.
pub fn update_cryptoquant(key: &str) -> Result<usize> {
    const DAY_MS: i64 = 24 * 3_600_000;
    let mut h = History::open()?;
    h.register_cryptoquant_catalog()?;
    let now = crate::provider::now_ms();
    let today = today_utc(now);
    let window_start = add_days(&today, -35);
    let mut done = 0;
    let mut attempted = 0;
    let mut error: Option<String> = None;
    for e in cryptoquant::endpoints() {
        if now - h.updated_at(e.gate) < DAY_MS {
            continue;
        }
        let from = match h.latest(e.gate) {
            Some(o) => {
                let overlap = add_days(&o.date, -7);
                if overlap < window_start {
                    window_start.clone()
                } else {
                    overlap
                }
            }
            None => window_start.clone(),
        };
        cryptoquant::count_call(&mut h, now);
        attempted += 1;
        match cryptoquant::fetch(key, &e, &from.replace('-', ""), &today.replace('-', "")) {
            Ok(grouped) if !grouped.is_empty() => {
                for (id, obs) in &grouped {
                    if !obs.is_empty() {
                        h.store(id, obs, now)?;
                        done += 1;
                    }
                }
            }
            Ok(_) => {
                error = Some(format!(
                    "CryptoQuant returned no observations for {}/{}",
                    e.asset, e.path
                ));
            }
            Err(err) => {
                let message = err.to_string();
                let stop = cryptoquant::stops_run(&message);
                error = Some(message);
                if stop {
                    break;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(6_000));
    }
    // The fund flow derives from the stored holdings
    // (consecutive days only), whether or not this run
    // fetched: it costs no call and fills in after the
    // first sync the same way.
    let flow = cryptoquant::daily_change(&h.observations("CQ:BTC_FUND_HOLDINGS"));
    if !flow.is_empty() {
        h.store("CQ:BTC_FUND_FLOW", &flow, now)?;
    }
    if attempted > 0 {
        h.record_sync("cryptoquant", error.is_none(), error.as_deref());
    }
    Ok(done)
}

/// Updates the CFTC COT catalogue (no key) if stale: two
/// spaced, paged dataset requests (TFF + Disaggregated),
/// the whole history the first time and a 90-day overlap
/// after that. Weekly data, so at most once a day. A
/// failure on one dataset is recorded and does not stop
/// the other. Runs on the caller's thread.
pub fn update_cot() -> Result<usize> {
    let mut h = History::open()?;
    h.register_cot_catalog()?;
    let now = crate::provider::now_ms();
    if now - h.updated_at("COT:ES_NETPCT") < 24 * 3_600_000 {
        return Ok(0);
    }
    let from = h
        .latest("COT:ES_NETPCT")
        .map(|o| add_days(&o.date, -90))
        .unwrap_or_default();
    let mut done = 0;
    let mut error: Option<String> = None;
    for dataset in cot::DATASETS {
        match cot::fetch(dataset, &from) {
            Ok(grouped) if !grouped.is_empty() => {
                for (id, obs) in &grouped {
                    if !obs.is_empty() {
                        h.store(id, obs, now)?;
                    }
                }
                done += 1;
            }
            Ok(_) => error = Some(format!("CFTC returned no observations for {dataset}")),
            Err(e) => error = Some(e.to_string()),
        }
        std::thread::sleep(std::time::Duration::from_millis(1_000));
    }
    h.record_sync("cftc-cot", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates the BIS catalogue (no key) if stale: one small
/// spaced CSV request per series, whole history each
/// time (quarterly/monthly, a few hundred rows), at most
/// once a day. While the API is down, from the BIS's bulk
/// files instead (six, 3 MB in all). A failure on one series is recorded and
/// does not stop the rest. Runs on the caller's thread.
pub fn update_bis() -> Result<usize> {
    let mut h = History::open()?;
    h.register_bis_catalog()?;
    let now = crate::provider::now_ms();
    if now - h.updated_at("BIS:TC_ES") < 24 * 3_600_000 {
        return Ok(0);
    }
    let mut done = 0;
    let mut error: Option<String> = None;
    let mut left: Vec<&'static bis::Series> = Vec::new();
    for (i, s) in bis::CATALOG.iter().enumerate() {
        match bis::fetch_api(s) {
            Ok(obs) if !obs.is_empty() => {
                h.store(s.id, &obs, now)?;
                done += 1;
            }
            Ok(_) => left.push(s),
            // The API is down: the rest comes from the bulk files.
            Err(_) => {
                left.extend(&bis::CATALOG[i..]);
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let mut flows: Vec<&str> = left.iter().map(|s| s.flow).collect();
    flows.sort_unstable();
    flows.dedup();
    for flow in flows {
        let wanted: Vec<&'static bis::Series> = left.iter().copied().filter(|s| s.flow == flow).collect();
        match bis::fetch_bulk(flow, &wanted) {
            Ok(got) => {
                for (id, obs) in &got {
                    h.store(id, obs, now)?;
                    done += 1;
                }
                if let Some(s) = wanted.iter().find(|s| !got.iter().any(|(id, _)| *id == s.id)) {
                    error = Some(format!("BIS returned no observations for {}", s.key));
                }
            }
            Err(e) => error = Some(e.to_string()),
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    h.record_sync("bis", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates house prices and rents by place (no key) if stale:
/// one file per feed, at most every three days, since the
/// sources publish quarterly or yearly. A feed that fails is
/// recorded under its source and does not stop the rest. Runs
/// on the caller's thread.
pub fn update_housing() -> Result<usize> {
    let mut h = History::open()?;
    h.register_housing_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut failed: Vec<(&str, String)> = Vec::new();
    let mut asked: Vec<&str> = Vec::new();
    for feed in housing::Feed::ALL {
        let newest = housing::CATALOG
            .iter()
            .filter(|s| s.feed == feed)
            .map(|s| h.updated_at(&s.id))
            .max()
            .unwrap_or(0);
        if now - newest < 72 * 3_600_000 {
            continue;
        }
        asked.push(feed.source_id());
        match housing::fetch(feed) {
            Ok(found) => {
                for (s, obs) in found {
                    h.store(&s.id, &obs, now)?;
                    done += 1;
                }
            }
            Err(e) => failed.push((feed.source_id(), e.to_string())),
        }
    }
    asked.dedup();
    for source in asked {
        let error = failed.iter().find(|(s, _)| *s == source).map(|(_, e)| e.as_str());
        // The Europe update reports on the INE; only a failure
        // here is news.
        if error.is_some() || source != "ine" {
            h.record_sync(source, error.is_none(), error);
        }
    }
    Ok(done)
}

/// Updates the Deribit DVOL catalogue (no key) if stale:
/// two calls (BTC, ETH), the whole history since the
/// 2021 launch the first time and a 30-day overlap after
/// that, at most twice a day. Runs on the caller's
/// thread.
pub fn update_deribit() -> Result<usize> {
    let mut h = History::open()?;
    h.register_deribit_catalog()?;
    let now = crate::provider::now_ms();
    if now - h.updated_at("DERIBIT:BTC_DVOL") < STALE_MS {
        return Ok(0);
    }
    let mut done = 0;
    let mut error: Option<String> = None;
    for s in deribit::CATALOG {
        let from = h.latest(s.id).map(|o| add_days(&o.date, -30)).unwrap_or_default();
        match deribit::fetch(s, &from) {
            Ok(obs) if !obs.is_empty() => {
                h.store(s.id, &obs, now)?;
                done += 1;
            }
            Ok(_) => error = Some(format!("Deribit returned no observations for {}", s.currency)),
            Err(e) => error = Some(e.to_string()),
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    h.record_sync("deribit", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates the OFR's hedge fund and short-term funding series (no
/// key), one request each. Runs on the caller's thread.
pub fn update_ofr() -> Result<usize> {
    let mut h = History::open()?;
    h.register_ofr_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut asked = false;
    let mut error: Option<String> = None;
    for monitor in ofr::Monitor::ALL {
        let newest = ofr::batch(monitor).map(|s| h.updated_at(s.id)).max();
        if now - newest.unwrap_or(0) < monitor.stale_ms() {
            continue;
        }
        asked = true;
        match ofr::fetch(monitor) {
            Ok(found) => {
                for (s, obs) in found {
                    h.store(s.id, &obs, now)?;
                    done += 1;
                }
            }
            Err(e) => error = error.or(Some(e.to_string())),
        }
    }
    if asked {
        h.record_sync("ofr-monitors", error.is_none(), error.as_deref());
    }
    Ok(done)
}

/// Updates the world's harvests (no key): five files, renewed once a
/// month, asked for if they are over three days old. Runs on the
/// caller's thread.
pub fn update_psd() -> Result<usize> {
    let mut h = History::open()?;
    h.register_psd_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut asked = false;
    let mut error: Option<String> = None;
    for file in psd::File::ALL {
        let own = psd::CATALOG.iter().filter(|s| s.crop.file == file);
        let newest = own.map(|s| h.updated_at(&s.id)).max();
        if now - newest.unwrap_or(0) < 72 * 3_600_000 {
            continue;
        }
        asked = true;
        match psd::fetch(file) {
            Ok(found) => {
                for (s, obs) in found {
                    h.store(&s.id, &obs, now)?;
                    done += 1;
                }
            }
            Err(e) => error = error.or(Some(e.to_string())),
        }
    }
    if asked {
        h.record_sync("usda-psd", error.is_none(), error.as_deref());
    }
    Ok(done)
}

/// Updates Japan's series (no key). The Bank's come whole, one request
/// per table: the daily one at most twice a day, the rest every three
/// days. The bonds' file of this month is asked for at most twice a day,
/// and the one with everything before while days could be missing.
/// Runs on the caller's thread.
pub fn update_japan() -> Result<usize> {
    let mut h = History::open()?;
    h.register_japan_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut asked = false;
    let mut error: Option<String> = None;
    for table in japan::TABLES {
        let newest = japan::batch(*table).map(|s| h.updated_at(s.id)).max();
        let stale = if table.frequency == "daily" {
            STALE_MS
        } else {
            72 * 3_600_000
        };
        if now - newest.unwrap_or(0) < stale {
            continue;
        }
        asked = true;
        match japan::fetch(*table) {
            Ok(found) => {
                for (s, obs) in found {
                    h.store(s.id, &obs, now)?;
                    done += 1;
                }
            }
            Err(e) => error = error.or(Some(e.to_string())),
        }
    }
    if asked {
        h.record_sync("boj", error.is_none(), error.as_deref());
    }

    let newest = japan::BONDS.iter().map(|b| h.updated_at(b.id)).max();
    if now - newest.unwrap_or(0) < STALE_MS {
        return Ok(done);
    }
    let today = today_utc(now);
    let last = h.latest("JGB:10Y").map(|o| o.date);
    let found = if bonds_need_history(last.as_deref(), &today) {
        japan::fetch_bonds_all().and_then(|mut all| {
            all.extend(japan::fetch_bonds_month()?);
            Ok(all)
        })
    } else {
        japan::fetch_bonds_month()
    };
    let error = found.as_ref().err().map(|e| e.to_string());
    for (b, obs) in found.unwrap_or_default() {
        h.store(b.id, &obs, now)?;
        done += 1;
    }
    h.record_sync("mof-japan", error.is_none(), error.as_deref());
    Ok(done)
}

/// Whether the file of this month could leave a hole: nothing stored,
/// the last day is from another month, or the month just began, when
/// the big file may still lack the end of the one before.
fn bonds_need_history(last: Option<&str>, today: &str) -> bool {
    last.is_none_or(|d| d[..7] != today[..7]) || today[8..] <= *"10"
}

/// Updates the activity of Ethereum and its layer 2s (no key), at most
/// twice a day. A measure with nothing stored, or left behind for
/// longer than the recent file covers, is asked for whole; the rest
/// come together in that file. Runs on the caller's thread.
pub fn update_growthepie() -> Result<usize> {
    let mut h = History::open()?;
    h.register_growthepie_catalog()?;
    let now = crate::provider::now_ms();
    let oldest = add_days(&today_utc(now), 10 - growthepie::RECENT_DAYS);
    let mut done = 0;
    let mut asked = false;
    let mut recent = false;
    let mut error: Option<String> = None;
    for metric in growthepie::METRICS {
        let own = || growthepie::CATALOG.iter().filter(|s| s.metric == metric);
        let newest = own().map(|s| h.updated_at(&s.id)).max();
        if now - newest.unwrap_or(0) < STALE_MS {
            continue;
        }
        let last = own().filter_map(|s| h.latest(&s.id)).map(|o| o.date).max();
        if last.is_some_and(|d| d >= oldest) {
            recent = true;
            continue;
        }
        asked = true;
        match growthepie::fetch_all(metric) {
            Ok(found) => {
                for (s, obs) in found.into_iter().filter(|(s, _)| s.metric == metric) {
                    h.store(&s.id, &obs, now)?;
                    done += 1;
                }
            }
            Err(e) => error = error.or(Some(e.to_string())),
        }
    }
    if recent {
        asked = true;
        match growthepie::fetch_recent() {
            Ok(found) => {
                for (s, obs) in found {
                    // One still without its history waits for the whole file.
                    if h.latest(&s.id).is_some() {
                        h.store(&s.id, &obs, now)?;
                        done += 1;
                    }
                }
            }
            Err(e) => error = error.or(Some(e.to_string())),
        }
    }
    if asked {
        h.record_sync("growthepie", error.is_none(), error.as_deref());
    }
    Ok(done)
}

/// Updates the stock-market factors (no key): four small files, each
/// at most once a week. The index is compounded again from the first
/// month, since past months are revised. Runs on the caller's thread.
pub fn update_factors() -> Result<usize> {
    let mut h = History::open()?;
    h.register_factors_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut asked = false;
    let mut error: Option<String> = None;
    for file in factors::File::ALL {
        let own = factors::CATALOG.iter().filter(|s| s.file == file);
        let newest = own.map(|s| h.updated_at(s.id)).max();
        if now - newest.unwrap_or(0) < 7 * 24 * 3_600_000 {
            continue;
        }
        asked = true;
        match factors::fetch(file) {
            Ok(found) => {
                for (s, obs) in found {
                    h.store(s.id, &obs, now)?;
                    done += 1;
                }
            }
            Err(e) => error = error.or(Some(e.to_string())),
        }
    }
    if asked {
        h.record_sync("fama-french", error.is_none(), error.as_deref());
    }
    Ok(done)
}

/// Updates the crypto fear and greed index (no key) if stale: all of it
/// the first time, then the days since the last one and two weeks
/// before. Runs on the caller's thread.
pub fn update_fear_greed() -> Result<usize> {
    let mut h = History::open()?;
    h.register_fear_greed_catalog()?;
    let now = crate::provider::now_ms();
    // Kept a little under the usual wait: the new figure comes out at
    // midnight UTC and it's the one people open the app for.
    if now - h.updated_at(fear_greed::ID) < STALE_MS / 2 {
        return Ok(0);
    }
    let since = h.latest(fear_greed::ID).and_then(|o| {
        let last: jiff::civil::Date = o.date.parse().ok()?;
        let today: jiff::civil::Date = today_utc(now).parse().ok()?;
        u32::try_from((today - last).get_days() + 15).ok()
    });
    let got = fear_greed::fetch(since.unwrap_or(0));
    let error = got.as_ref().err().map(|e| e.to_string());
    let done = usize::from(got.is_ok());
    if let Ok(obs) = got {
        h.store(fear_greed::ID, &obs, now)?;
    }
    h.record_sync("fear-greed", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates the World Bank's yearly figures (no key): a request per
/// indicator, each at most once a month. One that fails leaves the
/// others and what is stored. Runs on the caller's thread.
pub fn update_world_bank() -> Result<usize> {
    let mut h = History::open()?;
    h.register_world_bank_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut asked = false;
    let mut error: Option<String> = None;
    for indicator in world_bank::INDICATORS {
        let own = world_bank::CATALOG.iter().filter(|s| s.indicator == indicator);
        let newest = own.map(|s| h.updated_at(&s.id)).max();
        if now - newest.unwrap_or(0) < 30 * 24 * 3_600_000 {
            continue;
        }
        asked = true;
        match world_bank::fetch(indicator) {
            Ok(found) => {
                for (s, obs) in found {
                    h.store(&s.id, &obs, now)?;
                    done += 1;
                }
            }
            Err(e) => error = error.or(Some(e.to_string())),
        }
    }
    if asked {
        h.record_sync("world-bank", error.is_none(), error.as_deref());
    }
    Ok(done)
}

/// Updates the OECD's cycle gauges (no key) if they are over three
/// days old: one request, the whole history, which the OECD revises
/// each month. Runs on the caller's thread.
pub fn update_oecd() -> Result<usize> {
    let mut h = History::open()?;
    h.register_oecd_catalog()?;
    let now = crate::provider::now_ms();
    let newest = oecd::CATALOG.iter().map(|s| h.updated_at(s.id)).max();
    if now - newest.unwrap_or(0) < 72 * 3_600_000 {
        return Ok(0);
    }
    let found = oecd::fetch("1960-01");
    let error = found.as_ref().err().map(|e| e.to_string());
    let mut done = 0;
    for (s, obs) in found.unwrap_or_default() {
        h.store(s.id, &obs, now)?;
        done += 1;
    }
    h.record_sync("oecd-cli", error.is_none(), error.as_deref());
    Ok(done)
}

/// Updates the US jobs and prices series (no key) if stale: one
/// request for the last ten years, which covers every revision, at
/// most twice a day. While the decades before are missing, one more
/// each until they're in. Runs on the caller's thread.
pub fn update_bls() -> Result<usize> {
    let mut h = History::open()?;
    h.register_bls_catalog()?;
    let now = crate::provider::now_ms();
    let newest = bls::CATALOG.iter().map(|s| h.updated_at(s.id)).max();
    if now - newest.unwrap_or(0) < STALE_MS {
        return Ok(0);
    }
    let mut last: i16 = today_utc(now)[..4].parse().unwrap_or(bls::FIRST_YEAR);
    let mut done = 0;
    let mut error = None;
    loop {
        match bls::fetch(last) {
            Ok(found) => {
                for (s, obs) in found {
                    h.store(s.id, &obs, now)?;
                    done += 1;
                }
            }
            Err(e) => {
                error = Some(e.to_string());
                break;
            }
        }
        last = bls_gap(&h, last - bls::YEARS);
        if last < bls::FIRST_YEAR {
            break;
        }
    }
    h.record_sync("bls", error.is_none(), error.as_deref());
    Ok(done)
}

/// The newest year at or before `last` without consumer prices, which
/// have every year; below the first one when nothing is missing.
fn bls_gap(h: &History, last: i16) -> i16 {
    let have = h.observations_since("BLS:CPI", "");
    let mut years = (bls::FIRST_YEAR..=last).rev();
    years
        .find(|y| !have.iter().any(|o| o.date.starts_with(&y.to_string())))
        .unwrap_or(bls::FIRST_YEAR - 1)
}

/// Updates the two central banks' series (no key) if stale: one
/// request per bank and frequency, at most twice a day. Daily series
/// ask for the last two months once stored; the rest, which get
/// revised further back, come whole. Runs on the caller's thread.
pub fn update_central_banks() -> Result<usize> {
    use central_banks::{Bank, Every};
    let mut h = History::open()?;
    h.register_central_banks_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    for bank in Bank::ALL {
        let mut asked = false;
        let mut error: Option<String> = None;
        for every in Every::ALL {
            let fresh = central_banks::batch(bank, every).map(|s| h.updated_at(s.id)).max();
            if now - fresh.unwrap_or(0) < STALE_MS {
                continue;
            }
            asked = true;
            // From the series furthest behind; one with nothing
            // stored makes it the whole history.
            let latest: Option<Vec<String>> = central_banks::batch(bank, every)
                .map(|s| h.latest(s.id).map(|o| o.date))
                .collect();
            let from = latest
                .filter(|_| every == Every::Day)
                .and_then(|dates| dates.into_iter().min())
                .map(|d| add_days(&d, -60));
            match central_banks::fetch(bank, every, from.as_deref()) {
                Ok(found) => {
                    for (s, obs) in found {
                        h.store(s.id, &obs, now)?;
                        done += 1;
                    }
                }
                Err(e) => error = error.or(Some(e.to_string())),
            }
        }
        if asked {
            h.record_sync(bank.source_id(), error.is_none(), error.as_deref());
        }
    }
    Ok(done)
}

/// Updates the stress and risk gauges (no key): five files, the
/// daily ones at most twice a day and the monthly ones every three
/// days. A file that fails leaves the others and what is stored.
/// Runs on the caller's thread.
pub fn update_risk() -> Result<usize> {
    let mut h = History::open()?;
    h.register_risk_catalog()?;
    let now = crate::provider::now_ms();
    let mut done = 0;
    let mut asked: Vec<(&str, Option<String>)> = Vec::new();
    for file in risk::File::ALL {
        let newest = risk::CATALOG
            .iter()
            .filter(|s| s.file == file)
            .map(|s| h.updated_at(s.id))
            .max()
            .unwrap_or(0);
        if now - newest < file.stale_hours() * 3_600_000 {
            continue;
        }
        let error = match risk::fetch(file) {
            Ok(found) => {
                for (s, obs) in found {
                    h.store(s.id, &obs, now)?;
                    done += 1;
                }
                None
            }
            Err(e) => Some(e.to_string()),
        };
        match asked.iter_mut().find(|(s, _)| *s == file.source_id()) {
            Some((_, was)) => *was = was.take().or(error),
            None => asked.push((file.source_id(), error)),
        }
    }
    for (source, error) in asked {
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
        // Current series plus the retired one, kept untouched.
        assert_eq!(h.series_count(), fred::CATALOG.len() + 1);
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
        assert_eq!(h.series_count(), fred::CATALOG.len() + 1);
        // od_* v1.1 applied on open, with a dated backup beside the
        // database and legacy rows intact; catalogue status synced.
        assert_eq!(h.migration_error(), None);
        assert_eq!(od_schema_version(&h.conn).as_deref(), Some("1.1"));
        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("history-backup-"))
            .collect();
        assert_eq!(backups.len(), 1, "one pre-migration backup");
        let status = |id: &str| -> String {
            h.conn
                .query_row(
                    "SELECT status FROM od_series WHERE legacy_series_id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .unwrap()
        };
        assert_eq!(status("DGS10"), "active");
        assert_eq!(status("FEDFUNDS"), "retired");
        let obs: i64 = h
            .conn
            .query_row("SELECT COUNT(*) FROM observations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(obs, 2, "legacy observations untouched");
        drop(h);
        // Reopening is idempotent: no second backup, same counts.
        let h = History::open_at(&path).unwrap();
        assert_eq!(h.migration_error(), None);
        assert_eq!(h.series_count(), fred::CATALOG.len() + 1);
        let backups = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("history-backup-"))
            .count();
        assert_eq!(backups, 1);
    }

    #[test]
    fn europe_redownload_upserts_and_csv_exports_only_licensed() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_catalog().unwrap();
        h.register_europe_catalog().unwrap();
        let id = europe::CATALOG[0].id;
        let batch = [obs("2026-11-01", 2.0, None), obs("2026-12-01", 2.1, None)];
        assert_eq!(h.store(id, &batch, 100).unwrap(), 2);
        // Whole-history re-download with a revision: no duplicates.
        let revised = [obs("2026-11-01", 2.0, None), obs("2026-12-01", 2.2, None)];
        assert_eq!(h.store(id, &revised, 200).unwrap(), 0);
        let rows: i64 = h
            .conn
            .query_row(
                "SELECT COUNT(*) FROM observations WHERE series_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 2);
        assert_eq!(h.latest(id).unwrap().value, 2.2);
        assert_eq!(h.observations(id).len(), 2);
        // CSV: Europe out with attribution, FRED never.
        h.store("DGS10", &[obs("2026-12-01", 4.2, Some("2026-12-02"))], 100)
            .unwrap();
        let csv = h.export_csv().unwrap();
        assert!(csv.contains(&format!("{id},2026-12-01,2.2,")), "{csv}");
        assert!(!csv.contains("DGS10"), "{csv}");
        // Same-vintage FRED revision is recorded, not silently lost.
        h.store("DGS10", &[obs("2026-12-01", 4.3, Some("2026-12-02"))], 300)
            .unwrap();
        assert_eq!(h.latest("DGS10").unwrap().value, 4.2);
        let (_, note) = h.sync_status("fred-vintage");
        assert!(note.unwrap().contains("DGS10"));
    }

    #[test]
    fn failed_od_migration_keeps_legacy_usable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        {
            // Legacy data plus a broken od_series squatting the name:
            // the migration must roll back whole, not half-apply.
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE series (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, source TEXT NOT NULL,
                    licence TEXT NOT NULL, frequency TEXT NOT NULL,
                    units TEXT NOT NULL, adjusted INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL DEFAULT 0,
                    category TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '');
                 CREATE TABLE observations (
                    series_id TEXT NOT NULL REFERENCES series(id), date TEXT NOT NULL,
                    value REAL NOT NULL, published TEXT, fetched_at INTEGER NOT NULL,
                    PRIMARY KEY (series_id, date, published));
                 CREATE TABLE od_series (x INTEGER);
                 INSERT INTO series (id, name, source, licence, frequency, units)
                    VALUES ('DGS10', '10Y', 'FRED', 'x', 'daily', 'percent');
                 INSERT INTO observations VALUES ('DGS10', '2026-12-01', 4.2, '2026-12-02', 43);",
            )
            .unwrap();
        }
        let mut h = History::open_at(&path).unwrap();
        assert!(h.migration_error().is_some());
        assert_eq!(h.latest("DGS10").unwrap().value, 4.2);
        h.register_catalog().unwrap();
        assert_eq!(h.series_count(), fred::CATALOG.len());
        let (_, err) = h.sync_status("history-migration");
        assert!(err.is_some(), "migration error recorded");
    }

    #[test]
    fn backfills_legacy_observations_deduplicating_europe() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        {
            // Pre-v1.1 database: FRED vintages, and Europe periods
            // duplicated by whole-history re-downloads (published
            // NULL, one row per fetch).
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE series (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, source TEXT NOT NULL,
                    licence TEXT NOT NULL, frequency TEXT NOT NULL,
                    units TEXT NOT NULL, adjusted INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL DEFAULT 0,
                    category TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '');
                 CREATE TABLE observations (
                    series_id TEXT NOT NULL REFERENCES series(id), date TEXT NOT NULL,
                    value REAL NOT NULL, published TEXT, fetched_at INTEGER NOT NULL,
                    PRIMARY KEY (series_id, date, published));
                 INSERT INTO series (id, name, source, licence, frequency, units)
                    VALUES ('DGS10', '10Y', 'FRED', 'x', 'daily', 'percent'),
                           ('ECB:DFR', 'Deposit facility', 'ECB', 'y', 'monthly', 'percent');
                 INSERT INTO observations VALUES
                    ('DGS10', '2026-11-02', 4.0, '2026-11-03', 100),
                    ('DGS10', '2026-12-01', 4.2, '2026-12-02', 100),
                    ('DGS10', '2026-12-01', 4.25, '2026-12-15', 200),
                    ('ECB:DFR', '2026-11-01', 1.9, NULL, 100),
                    ('ECB:DFR', '2026-12-01', 2.0, NULL, 100),
                    ('ECB:DFR', '2026-12-01', 2.1, NULL, 200),
                    ('ECB:DFR', '2026-12-01', 2.2, NULL, 300);",
            )
            .unwrap();
        }
        let count = |h: &History, sql: &str| -> i64 { h.conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        let mut h = History::open_at(&path).unwrap();
        assert_eq!(h.migration_error(), None);
        // 3 FRED vintages + 2 Europe periods; legacy untouched.
        assert_eq!(count(&h, "SELECT COUNT(*) FROM od_observation"), 5);
        assert_eq!(count(&h, "SELECT COUNT(*) FROM observations"), 7);
        let (value, fetched): (f64, i64) = h
            .conn
            .query_row(
                "SELECT value, legacy_fetched_at_ms FROM od_observation
                 WHERE period_start = '2026-12-01T00:00:00Z'
                   AND published_at IS NULL",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((value, fetched), (2.2, 300), "newest Europe fetch wins");
        // New writes keep od_observation in step: a Europe revision
        // updates the period's row, a FRED revision adds a vintage.
        h.register_catalog().unwrap();
        h.register_europe_catalog().unwrap();
        h.store("ECB:DFR", &[obs("2026-12-01", 2.3, None)], 400).unwrap();
        h.store("DGS10", &[obs("2026-12-01", 4.3, Some("2027-01-05"))], 400)
            .unwrap();
        assert_eq!(count(&h, "SELECT COUNT(*) FROM od_observation"), 6);
        assert_eq!(h.latest("ECB:DFR").unwrap().value, 2.3);
        let europe_value: f64 = h
            .conn
            .query_row(
                "SELECT value FROM od_observation
                 WHERE period_start = '2026-12-01T00:00:00Z'
                   AND published_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(europe_value, 2.3);
        drop(h);
        // Reopening neither re-copies nor duplicates, and makes no
        // second backup.
        let h = History::open_at(&path).unwrap();
        assert_eq!(h.migration_error(), None);
        assert_eq!(count(&h, "SELECT COUNT(*) FROM od_observation"), 6);
        assert_eq!(count(&h, "SELECT COUNT(*) FROM observations"), 8);
        let backups = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("history-backup-"))
            .count();
        assert_eq!(backups, 1);
    }

    #[test]
    fn failed_od_backfill_keeps_legacy_usable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        {
            let mut h = History::open_at(&path).unwrap();
            h.register_catalog().unwrap();
            h.store("DGS10", &[obs("2026-12-01", 4.2, Some("2026-12-02"))], 100)
                .unwrap();
        }
        {
            // Force the backfill to run again against a broken
            // od_observation: open must still serve the legacy data.
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "DELETE FROM od_schema_meta
                  WHERE key = 'legacy_observation_backfill';
                 DROP TABLE od_observation;
                 CREATE TABLE od_observation (x INTEGER);",
            )
            .unwrap();
        }
        let h = History::open_at(&path).unwrap();
        assert!(h.migration_error().is_some());
        assert_eq!(h.latest("DGS10").unwrap().value, 4.2);
        let (_, err) = h.sync_status("history-migration");
        assert!(err.unwrap().contains("backfill"), "error recorded");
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
        // FRED is personal-only: it never leaves in the CSV export.
        let csv = h.export_csv().unwrap();
        assert!(csv.starts_with("series,date,value,published,attribution\n"));
        assert!(!csv.contains("DGS10"), "FRED excluded: {csv}");
        // The file is its own, separate from settings/cache.
        assert!(h.file().ends_with("history.db"));
    }

    #[test]
    fn local_transformations_compute_without_storing_or_exporting() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_catalog().unwrap();
        // 13 months of CPI level, +12% over the year.
        let rows: Vec<Observation> = (0..13)
            .map(|i| {
                obs(
                    &format!("{:04}-{:02}-01", 2025 + i / 12, i % 12 + 1),
                    100.0 + i as f64,
                    Some("2026-02-01"),
                )
            })
            .collect();
        h.store("CPIAUCSL", &rows, 100).unwrap();
        assert_eq!(h.frequency("CPIAUCSL"), "monthly");
        let yoy = h.transformed("CPIAUCSL", crate::transform::Transform::Yoy);
        assert_eq!(yoy.len(), 1);
        assert_eq!(yoy[0].date, "2026-01-01");
        assert!((yoy[0].value - 12.0).abs() < 1e-9);
        // Computed on the fly: nothing new is stored, and the
        // personal-only origin (and its transformation) never
        // reaches the CSV export.
        assert_eq!(h.observations("CPIAUCSL").len(), 13);
        let csv = h.export_csv().unwrap();
        assert!(!csv.contains("CPIAUCSL"), "FRED excluded: {csv}");
        assert!(!csv.contains(".YOY"), "transforms never export: {csv}");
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
        assert_eq!(
            h.series_count(),
            fred::CATALOG.len() + europe::CATALOG.len() + housing_ids("ine").count()
        );
    }

    #[test]
    fn storing_a_long_daily_series_again_stays_quick() {
        // Each store copies the series into od_observation. A query that
        // pairs every stored row with every new one took half a minute
        // for one daily series; this is a fraction of a second.
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_europe_catalog().unwrap();
        let day0 = jiff::civil::date(2000, 1, 3);
        let obs: Vec<Observation> = (0..9000)
            .map(|i| Observation {
                date: day0.checked_add(jiff::Span::new().days(i)).unwrap().to_string(),
                value: i as f64,
                published: None,
            })
            .collect();
        let t = std::time::Instant::now();
        assert_eq!(h.store("ECB:DFR", &obs, 1_000).unwrap(), 9000);
        assert_eq!(h.store("ECB:MRO", &obs, 1_000).unwrap(), 9000);
        let mut revised = obs.clone();
        revised[8999].value = -1.0;
        assert_eq!(h.store("ECB:DFR", &revised, 2_000).unwrap(), 0);
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
        // The copy still follows: same rows, the newest value.
        let (n, last): (i64, f64) = h
            .conn
            .query_row(
                "SELECT COUNT(*), MIN(o.value) FROM od_observation o
                 JOIN od_series s ON s.id = o.series_id WHERE s.legacy_series_id = 'ECB:DFR'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((n, last), (9000, -1.0));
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

    #[test]
    fn onchain_catalog_registers_deduplicates_and_never_exports() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_onchain_catalog().unwrap();
        // Registering again sows no duplicate sources or series.
        h.register_onchain_catalog().unwrap();
        assert_eq!(
            h.series_count(),
            onchain::CM_CATALOG.len() + onchain::BGEO_CATALOG.len()
        );
        let rows = [obs("2026-12-20", 0.93, None), obs("2026-12-21", 0.91, None)];
        assert_eq!(h.store("CM:BTC_MVRV", &rows, 100).unwrap(), 2);
        assert_eq!(h.store("BGEO:BTC_SOPR", &rows, 100).unwrap(), 2);
        // Re-downloading the same periods updates in place
        // (published NULL), it does not duplicate rows.
        assert_eq!(h.store("CM:BTC_MVRV", &rows, 200).unwrap(), 0);
        assert_eq!(h.observations("CM:BTC_MVRV").len(), 2);
        assert_eq!(h.latest("CM:BTC_MVRV").unwrap().value, 0.91);
        // od_* mapping: own source, personal only, no export or
        // redistribution, attribution kept; the CSV export
        // therefore carries neither source.
        let flags = |id: &str| {
            h.conn()
                .query_row(
                    "SELECT src.code, s.licence_class, s.personal_only,
                            s.export_allowed, s.redistribute_allowed
                     FROM od_series s JOIN od_source src ON src.id = s.source_id
                     WHERE s.legacy_series_id = ?1",
                    params![id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, i64>(2)?,
                            r.get::<_, i64>(3)?,
                            r.get::<_, i64>(4)?,
                        ))
                    },
                )
                .unwrap()
        };
        assert_eq!(
            flags("CM:BTC_MVRV"),
            ("coinmetrics".into(), "personal_noncommercial".into(), 1, 0, 0)
        );
        assert_eq!(
            flags("BGEO:BTC_SOPR"),
            ("bgeometrics".into(), "personal_only".into(), 1, 0, 0)
        );
        let csv = h.export_csv().unwrap();
        assert!(!csv.contains("CM:BTC_MVRV") && !csv.contains("BGEO:BTC_SOPR"), "{csv}");
        // Terms rows were sown once each.
        let terms: i64 = h
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM od_source_terms t
                 JOIN od_source src ON src.id = t.source_id
                 WHERE src.code IN ('coinmetrics', 'bgeometrics')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(terms, 2);
    }

    #[test]
    fn defi_catalog_registers_deduplicates_and_never_exports() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_defi_catalog().unwrap();
        h.register_defi_catalog().unwrap();
        assert_eq!(h.series_count(), defi::LLAMA_CATALOG.len());
        let rows = [obs("2026-12-20", 100.0, None), obs("2026-12-21", 110.0, None)];
        assert_eq!(h.store("LLAMA:TVL", &rows, 100).unwrap(), 2);
        // Re-downloading the same periods updates in place.
        assert_eq!(h.store("LLAMA:TVL", &rows, 200).unwrap(), 0);
        assert_eq!(h.observations("LLAMA:TVL").len(), 2);
        // od_* mapping: DeFiLlama source, personal only, no
        // export or redistribution, archiving not express
        // (store_allowed NULL); DexScreener has terms sown but
        // no series, because nothing of it is stored.
        let (code, class, personal, export, redist, store): (String, String, i64, i64, i64, Option<i64>) = h
            .conn()
            .query_row(
                "SELECT src.code, s.licence_class, s.personal_only,
                        s.export_allowed, s.redistribute_allowed, s.store_allowed
                 FROM od_series s JOIN od_source src ON src.id = s.source_id
                 WHERE s.legacy_series_id = 'LLAMA:TVL'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .unwrap();
        assert_eq!(
            (code.as_str(), class.as_str(), personal, export, redist, store),
            ("defillama", "personal_noncommercial", 1, 0, 0, None)
        );
        let csv = h.export_csv().unwrap();
        assert!(!csv.contains("LLAMA:TVL"), "{csv}");
        let terms: i64 = h
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM od_source_terms t
                 JOIN od_source src ON src.id = t.source_id
                 WHERE src.code IN ('defillama', 'dexscreener')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(terms, 2);
        let dex_series: i64 = h
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM od_series s
                 JOIN od_source src ON src.id = s.source_id
                 WHERE src.code = 'dexscreener'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(dex_series, 0);
    }

    #[test]
    fn manual_bw_rows_store_dedupe_and_never_export() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        let rows = vec![
            defi::ManualRow {
                series_id: "BW:ETF_FLOW".into(),
                date: "2026-12-27".into(),
                value: 100.0,
                note: "Source: Blockworks".into(),
            },
            defi::ManualRow {
                series_id: "BW:ETF_FLOW".into(),
                date: "2026-12-28".into(),
                value: 200.0,
                note: "Source: Blockworks".into(),
            },
        ];
        assert_eq!(h.store_manual(&rows).unwrap(), 2);
        // Re-entering a date replaces it, in both tables.
        let again = vec![defi::ManualRow {
            value: 150.0,
            ..rows[0].clone()
        }];
        assert_eq!(h.store_manual(&again).unwrap(), 1);
        let obs = h.observations("BW:ETF_FLOW");
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].value, 150.0);
        assert_eq!(h.manual_series().len(), 1);
        let (class, personal, export): (String, i64, i64) = h
            .conn()
            .query_row(
                "SELECT s.licence_class, s.personal_only, s.export_allowed
                 FROM od_series s JOIN od_source src ON src.id = s.source_id
                 WHERE s.legacy_series_id = 'BW:ETF_FLOW' AND src.code = 'manual'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((class.as_str(), personal, export), ("personal_only", 1, 0));
        assert!(!h.export_csv().unwrap().contains("BW:ETF_FLOW"));
    }

    #[test]
    fn eia_catalog_registers_deduplicates_and_exports_with_attribution() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_eia_catalog().unwrap();
        h.register_eia_catalog().unwrap();
        assert_eq!(h.series_count(), eia::CATALOG.len());
        let rows = [obs("2026-12-22", 57.9, None), obs("2026-12-23", 58.12, None)];
        assert_eq!(h.store("EIA:RWTC", &rows, 100).unwrap(), 2);
        assert_eq!(h.store("EIA:RWTC", &rows, 200).unwrap(), 0);
        assert_eq!(h.observations("EIA:RWTC").len(), 2);
        // od_* mapping: EIA source, public domain, not personal
        // only, export/redistribution allowed with attribution.
        let (code, class, personal, export, redist): (String, String, i64, i64, i64) = h
            .conn()
            .query_row(
                "SELECT src.code, s.licence_class, s.personal_only,
                        s.export_allowed, s.redistribute_allowed
                 FROM od_series s JOIN od_source src ON src.id = s.source_id
                 WHERE s.legacy_series_id = 'EIA:RWTC'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            (code.as_str(), class.as_str(), personal, export, redist),
            ("eia", "open_official", 0, 1, 1)
        );
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("EIA:RWTC,2026-12-23,58.12,"), "{csv}");
    }

    #[test]
    fn treasury_catalog_registers_deduplicates_and_exports_with_attribution() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_treasury_catalog().unwrap();
        h.register_treasury_catalog().unwrap();
        assert_eq!(h.series_count(), treasury::CATALOG.len());
        let rows = [obs("2026-12-23", 4.93, None), obs("2026-12-24", 4.93, None)];
        assert_eq!(h.store("UST:10Y", &rows, 100).unwrap(), 2);
        assert_eq!(h.store("UST:10Y", &rows, 200).unwrap(), 0);
        assert_eq!(h.observations("UST:10Y").len(), 2);
        let (code, class, personal, export, redist): (String, String, i64, i64, i64) = h
            .conn()
            .query_row(
                "SELECT src.code, s.licence_class, s.personal_only,
                        s.export_allowed, s.redistribute_allowed
                 FROM od_series s JOIN od_source src ON src.id = s.source_id
                 WHERE s.legacy_series_id = 'UST:10Y'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            (code.as_str(), class.as_str(), personal, export, redist),
            ("us-treasury", "open_official", 0, 1, 1)
        );
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("UST:10Y,2026-12-24,4.93,"), "{csv}");
        assert!(csv.contains("U.S. Department of the Treasury"), "{csv}");
    }

    #[test]
    fn fiscaldata_catalog_registers_deduplicates_and_exports_with_attribution() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_fiscaldata_catalog().unwrap();
        h.register_fiscaldata_catalog().unwrap();
        assert_eq!(h.series_count(), fiscaldata::CATALOG.len());
        let rows = [
            obs("2026-12-22", 40_800_000_000_000.0, None),
            obs("2026-12-23", 40_833_934_536_082.87, None),
        ];
        assert_eq!(h.store("FD:DEBT_TOTAL", &rows, 100).unwrap(), 2);
        assert_eq!(h.store("FD:DEBT_TOTAL", &rows, 200).unwrap(), 0);
        assert_eq!(h.observations("FD:DEBT_TOTAL").len(), 2);
        let (code, class, personal, export, redist): (String, String, i64, i64, i64) = h
            .conn()
            .query_row(
                "SELECT src.code, s.licence_class, s.personal_only,
                        s.export_allowed, s.redistribute_allowed
                 FROM od_series s JOIN od_source src ON src.id = s.source_id
                 WHERE s.legacy_series_id = 'FD:DEBT_TOTAL'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            (code.as_str(), class.as_str(), personal, export, redist),
            ("fiscaldata", "open_official", 0, 1, 1)
        );
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("FD:DEBT_TOTAL,2026-12-23,"), "{csv}");
        assert!(csv.contains("Fiscal Data"), "{csv}");
    }

    #[test]
    fn imf_catalog_registers_deduplicates_and_stays_personal_only() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_imf_catalog().unwrap();
        h.register_imf_catalog().unwrap();
        assert_eq!(h.series_count(), imf::CATALOG.len());
        let rows = [obs("2026-08-01", 3400.25, None), obs("2026-09-01", 3650.5, None)];
        assert_eq!(h.store("IMF:PGOLD", &rows, 100).unwrap(), 2);
        assert_eq!(h.store("IMF:PGOLD", &rows, 200).unwrap(), 0);
        assert_eq!(h.observations("IMF:PGOLD").len(), 2);
        let (code, class, personal, export, redist): (String, String, i64, i64, i64) = h
            .conn()
            .query_row(
                "SELECT src.code, s.licence_class, s.personal_only,
                        s.export_allowed, s.redistribute_allowed
                 FROM od_series s JOIN od_source src ON src.id = s.source_id
                 WHERE s.legacy_series_id = 'IMF:PGOLD'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            (code.as_str(), class.as_str(), personal, export, redist),
            ("imf", "personal_only", 1, 0, 0)
        );
        // Personal only: the CSV export must not carry it.
        let csv = h.export_csv().unwrap();
        assert!(!csv.contains("IMF:PGOLD"), "{csv}");
    }

    #[test]
    fn cryptoquant_catalog_registers_personal_only_and_never_exports() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_cryptoquant_catalog().unwrap();
        h.register_cryptoquant_catalog().unwrap();
        assert_eq!(h.series_count(), cryptoquant::CATALOG.len());
        let rows = [obs("2026-12-27", 0.01, None), obs("2026-12-28", -0.005, None)];
        assert_eq!(h.store("CQ:BTC_FUNDING", &rows, 100).unwrap(), 2);
        assert_eq!(h.store("CQ:BTC_FUNDING", &rows, 200).unwrap(), 0);
        assert_eq!(h.observations("CQ:BTC_FUNDING").len(), 2);
        // od_* mapping: the CQ: prefix must land on the
        // cryptoquant source as personal_noncommercial,
        // personal-only, no export/redistribution — never
        // the fred/open_official fallback.
        let (code, class, personal, export, redist): (String, String, i64, i64, i64) = h
            .conn()
            .query_row(
                "SELECT src.code, s.licence_class, s.personal_only,
                        s.export_allowed, s.redistribute_allowed
                 FROM od_series s JOIN od_source src ON src.id = s.source_id
                 WHERE s.legacy_series_id = 'CQ:BTC_FUNDING'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            (code.as_str(), class.as_str(), personal, export, redist),
            ("cryptoquant", "personal_noncommercial", 1, 0, 0)
        );
        let (terms_class, terms_personal, store, display, derived, terms_export, terms_redist): (
            String,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = h
            .conn()
            .query_row(
                "SELECT t.licence_class, t.personal_only, t.store_allowed,
                        t.display_allowed, t.derived_allowed, t.export_allowed,
                        t.redistribute_allowed
                 FROM od_source_terms t JOIN od_source src ON src.id = t.source_id
                 WHERE src.code = 'cryptoquant'",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(
            (
                terms_class.as_str(),
                terms_personal,
                store,
                display,
                derived,
                terms_export,
                terms_redist
            ),
            ("personal_noncommercial", 1, 1, 1, 1, 0, 0)
        );
        // Personal-only: the CSV export never carries CQ:.
        let csv = h.export_csv().unwrap();
        assert!(!csv.contains("CQ:"), "{csv}");
        // The call ledger counts attempts within the month.
        let now = crate::provider::now_ms();
        assert_eq!(cryptoquant::calls_in(&h, now), 0);
        assert_eq!(cryptoquant::count_call(&mut h, now), 1);
        assert_eq!(cryptoquant::calls_in(&h, now), 1);
    }

    #[test]
    fn nyfed_recession_registers_derives_and_exports_with_attribution() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_treasury_catalog().unwrap();
        h.register_nyfed_catalog().unwrap();
        h.register_nyfed_catalog().unwrap();
        assert_eq!(h.series_count(), treasury::CATALOG.len() + nyfed::CATALOG.len());
        // No spread stored yet: deriving stores nothing, no error.
        assert!(!derive_recession(&mut h, 100).unwrap());
        assert!(h.observations(nyfed::REC_PROB_ID).is_empty());
        // A month of daily spread averaging 0.98128 derives the
        // published 12.42%, dated t+12.
        let spread: Vec<Observation> = (1..=20)
            .map(|d| obs(&format!("2026-10-{d:02}"), 0.98128, None))
            .collect();
        h.store("UST:3M10Y", &spread, 100).unwrap();
        assert!(derive_recession(&mut h, 200).unwrap());
        let got = h.observations(nyfed::REC_PROB_ID);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].date, "2027-10-01");
        assert!((got[0].value - 12.42).abs() < 0.01, "{}", got[0].value);
        // od_* mapping: New York Fed source, open official, not
        // personal only, export/redistribution with attribution;
        // the terms row allows storing and deriving too.
        let (code, class, personal, export, redist): (String, String, i64, i64, i64) = h
            .conn()
            .query_row(
                "SELECT src.code, s.licence_class, s.personal_only,
                        s.export_allowed, s.redistribute_allowed
                 FROM od_series s JOIN od_source src ON src.id = s.source_id
                 WHERE s.legacy_series_id = 'NYFED:REC_PROB'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            (code.as_str(), class.as_str(), personal, export, redist),
            ("nyfed", "open_official", 0, 1, 1)
        );
        let (store, display, derived): (i64, i64, i64) = h
            .conn()
            .query_row(
                "SELECT t.store_allowed, t.display_allowed, t.derived_allowed
                 FROM od_source_terms t JOIN od_source src ON src.id = t.source_id
                 WHERE src.code = 'nyfed'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((store, display, derived), (1, 1, 1));
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("NYFED:REC_PROB,2027-10-01,12.4"), "{csv}");
        assert!(csv.contains("Federal Reserve Bank of New York"), "{csv}");
        assert!(csv.contains("Terms of Use at newyorkfed.org"), "{csv}");
    }

    #[test]
    fn cot_bis_export_with_attribution_and_dvol_never_exports() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_cot_catalog().unwrap();
        h.register_cot_catalog().unwrap();
        h.register_bis_catalog().unwrap();
        h.register_deribit_catalog().unwrap();
        assert_eq!(
            h.series_count(),
            cot::CATALOG.len() + bis::CATALOG.len() + deribit::CATALOG.len()
        );
        h.store("COT:ES_NETPCT", &[obs("2026-12-15", -10.0, None)], 100)
            .unwrap();
        h.store("BIS:TC_ES", &[obs("2024-10-01", 124.0, None)], 100).unwrap();
        h.store("DERIBIT:BTC_DVOL", &[obs("2026-12-17", 47.0, None)], 100)
            .unwrap();
        let row = |id: &str| -> (String, String, i64, i64, i64) {
            h.conn()
                .query_row(
                    "SELECT src.code, s.licence_class, s.personal_only,
                            s.export_allowed, s.redistribute_allowed
                     FROM od_series s JOIN od_source src ON src.id = s.source_id
                     WHERE s.legacy_series_id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .unwrap()
        };
        assert_eq!(
            row("COT:ES_NETPCT"),
            ("cftc-cot".into(), "open_official".into(), 0, 1, 1)
        );
        assert_eq!(row("BIS:TC_ES"), ("bis".into(), "open_official".into(), 0, 1, 1));
        assert_eq!(
            row("DERIBIT:BTC_DVOL"),
            ("deribit".into(), "personal_only".into(), 1, 0, 0)
        );
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("COT:ES_NETPCT,2026-12-15,-10,"), "{csv}");
        assert!(csv.contains("Commodity Futures Trading Commission"), "{csv}");
        assert!(csv.contains("BIS:TC_ES,2024-10-01,124,"), "{csv}");
        assert!(csv.contains("Bank for International Settlements"), "{csv}");
        assert!(!csv.contains("DERIBIT:"), "{csv}");
    }

    #[test]
    fn risk_gauges_export_with_their_attribution() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_risk_catalog().unwrap();
        h.register_risk_catalog().unwrap();
        assert_eq!(h.series_count(), risk::CATALOG.len());
        for (id, value) in [("OFR:FSI", -1.6), ("GPR:ES", 0.14), ("EPU:ES", 176.0)] {
            h.store(id, &[obs("2026-11-01", value, None)], 100).unwrap();
            let row: (String, i64) = h
                .conn()
                .query_row(
                    "SELECT src.code, s.export_allowed FROM od_series s
                     JOIN od_source src ON src.id = s.source_id WHERE s.legacy_series_id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(row, (risk::series(id).unwrap().file.source_id().to_string(), 1));
        }
        let csv = h.export_csv().unwrap();
        for text in [
            "OFR:FSI,2026-11-01,-1.6",
            "Office of Financial Research",
            "Caldara and Matteo Iacoviello",
            "PolicyUncertainty.com",
        ] {
            assert!(csv.contains(text), "{text}: {csv}");
        }
    }

    #[test]
    fn central_banks_export_with_their_attribution() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_central_banks_catalog().unwrap();
        h.register_central_banks_catalog().unwrap();
        assert_eq!(h.series_count(), central_banks::CATALOG.len());
        h.store("BOE:RATE", &[obs("2026-12-23", 4.0, None)], 100).unwrap();
        h.store("BOC:RATE", &[obs("2026-12-23", 2.75, None)], 100).unwrap();
        let csv = h.export_csv().unwrap();
        for text in [
            "BOE:RATE,2026-12-23,4",
            "BOC:RATE,2026-12-23,2.75",
            "Open Government Licence",
            "Source: Bank of Canada",
        ] {
            assert!(csv.contains(text), "{text}: {csv}");
        }
    }

    #[test]
    fn japans_bonds_export_and_its_banks_series_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_japan_catalog().unwrap();
        h.register_japan_catalog().unwrap();
        assert_eq!(h.series_count(), japan::CATALOG.len() + japan::BONDS.len());
        h.store("BOJ:CALL", &[obs("2026-12-25", 1.5, None)], 100).unwrap();
        h.store("JGB:10Y", &[obs("2026-12-25", 2.8, None)], 100).unwrap();
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("JGB:10Y,2026-12-25,2.8") && csv.contains("Ministry of Finance, Japan"));
        assert!(!csv.contains("BOJ:"));
    }

    #[test]
    fn the_big_bonds_file_is_only_asked_for_when_days_could_be_missing() {
        assert!(bonds_need_history(None, "2026-12-29"));
        assert!(bonds_need_history(Some("2026-11-30"), "2026-12-29"));
        assert!(bonds_need_history(Some("2027-01-05"), "2027-01-06"));
        assert!(!bonds_need_history(Some("2026-12-25"), "2026-12-29"));
    }

    #[test]
    fn harvests_export_with_their_source() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_psd_catalog().unwrap();
        h.register_psd_catalog().unwrap();
        assert_eq!(h.series_count(), psd::CATALOG.len());
        h.store("PSD:WHEAT_GROWN", &[obs("2026-01-01", 829158.0, None)], 100)
            .unwrap();
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("PSD:WHEAT_GROWN,2026-01-01,829158") && csv.contains("U.S. Department of Agriculture"));
    }

    #[test]
    fn hedge_funds_and_repo_export_with_their_source() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_ofr_catalog().unwrap();
        h.register_ofr_catalog().unwrap();
        assert_eq!(h.series_count(), ofr::CATALOG.len());
        h.store("HFM:COUNT", &[obs("2026-09-30", 2347.0, None)], 100).unwrap();
        h.store("STFM:DVP_RATE", &[obs("2026-12-24", 4.23, None)], 100).unwrap();
        let csv = h.export_csv().unwrap();
        for text in [
            "HFM:COUNT,2026-09-30,2347",
            "Hedge Fund Monitor",
            "STFM:DVP_RATE,2026-12-24,4.23",
            "Short-term Funding Monitor",
        ] {
            assert!(csv.contains(text), "{text}: {csv}");
        }
    }

    #[test]
    fn network_activity_is_stored_but_left_out_of_exports() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_growthepie_catalog().unwrap();
        h.register_growthepie_catalog().unwrap();
        assert_eq!(h.series_count(), growthepie::CATALOG.len());
        h.store("GTP:BASE_TX", &[obs("2026-12-27", 8.0, None)], 100).unwrap();
        assert_eq!(h.latest("GTP:BASE_TX").unwrap().value, 8.0);
        assert!(!h.export_csv().unwrap().contains("GTP:"));
    }

    #[test]
    fn factors_are_stored_but_left_out_of_exports() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_factors_catalog().unwrap();
        h.register_factors_catalog().unwrap();
        assert_eq!(h.series_count(), factors::CATALOG.len());
        h.store("FF:US_VALUE", &[obs("2026-10-01", 101.0, None)], 100).unwrap();
        assert_eq!(h.latest("FF:US_VALUE").unwrap().value, 101.0);
        assert!(!h.export_csv().unwrap().contains("FF:"));
    }

    #[test]
    fn fear_and_greed_is_stored_but_left_out_of_exports() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_fear_greed_catalog().unwrap();
        h.register_fear_greed_catalog().unwrap();
        h.store(fear_greed::ID, &[obs("2026-12-29", 12.0, None)], 100).unwrap();
        assert_eq!(h.latest(fear_greed::ID).unwrap().value, 12.0);
        assert!(!h.export_csv().unwrap().contains("FNG:"));
    }

    #[test]
    fn the_world_banks_years_export_with_their_source() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_world_bank_catalog().unwrap();
        h.register_world_bank_catalog().unwrap();
        assert_eq!(h.series_count(), world_bank::CATALOG.len());
        h.store("WB:ES_MARKET_CAP", &[obs("2025-01-01", 67.95, None)], 100)
            .unwrap();
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("WB:ES_MARKET_CAP,2025-01-01,67.95"), "{csv}");
        assert!(csv.contains("World Development Indicators"), "{csv}");
    }

    #[test]
    fn the_oecds_gauges_export_with_their_source() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_oecd_catalog().unwrap();
        h.register_oecd_catalog().unwrap();
        assert_eq!(h.series_count(), oecd::CATALOG.len());
        h.store("OECD:ES_CLI", &[obs("2026-11-01", 99.37, None)], 100).unwrap();
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("OECD:ES_CLI,2026-11-01,99.37"), "{csv}");
        assert!(csv.contains("Composite leading indicators"), "{csv}");
    }

    #[test]
    fn bls_exports_with_its_sentence_and_finds_the_years_it_lacks() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_bls_catalog().unwrap();
        h.register_bls_catalog().unwrap();
        assert_eq!(h.series_count(), bls::CATALOG.len());
        assert_eq!(bls_gap(&h, 2016), 2016);
        let years: Vec<_> = (2007..=2026).map(|y| obs(&format!("{y}-01-01"), 200.0, None)).collect();
        h.store("BLS:CPI", &years, 100).unwrap();
        assert_eq!(bls_gap(&h, 2016), 2006);
        let rest: Vec<_> = (1997..2007).map(|y| obs(&format!("{y}-01-01"), 160.0, None)).collect();
        h.store("BLS:CPI", &rest, 100).unwrap();
        assert!(bls_gap(&h, 2016) < bls::FIRST_YEAR);
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("BLS:CPI,2026-01-01,200"), "{csv}");
        assert!(csv.contains("BLS.gov cannot vouch"), "{csv}");
    }

    /// The launch: every source registers on its own thread, on a
    /// database that doesn't exist yet. None may lose its turn.
    #[test]
    fn sources_updating_at_once_all_register() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        let registrations: [fn(&mut History) -> Result<()>; 17] = [
            History::register_catalog,
            History::register_housing_catalog,
            History::register_onchain_catalog,
            History::register_cot_catalog,
            History::register_bis_catalog,
            History::register_deribit_catalog,
            History::register_risk_catalog,
            History::register_central_banks_catalog,
            History::register_bls_catalog,
            History::register_oecd_catalog,
            History::register_world_bank_catalog,
            History::register_fear_greed_catalog,
            History::register_factors_catalog,
            History::register_growthepie_catalog,
            History::register_japan_catalog,
            History::register_psd_catalog,
            History::register_ofr_catalog,
        ];
        std::thread::scope(|s| {
            for register in registrations {
                let path = &path;
                s.spawn(move || {
                    let mut h = History::open_at(path).unwrap();
                    assert_eq!(h.migration_error(), None);
                    register(&mut h).unwrap();
                });
            }
        });
        let h = History::open_at(&path).unwrap();
        for id in [
            "DGS10",
            "INE:HPI",
            "FHFA:CA",
            "COT:ES_NETPCT",
            "BIS:TC_ES",
            "DERIBIT:BTC_DVOL",
            "GPR:ES",
            "BOC:RATE",
            "BLS:CPI",
            "OECD:ES_CLI",
            "WB:ES_MARKET_CAP",
            "FNG:CRYPTO",
            "FF:US_VALUE",
            "GTP:BASE_TX",
            "BOJ:CALL",
            "JGB:10Y",
            "PSD:CORN_STOCKS_USE",
            "HFM:NET_ASSETS",
            "STFM:DVP_RATE",
        ] {
            let n: i64 = h
                .conn()
                .query_row("SELECT COUNT(*) FROM series WHERE id = ?1", [id], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 1, "{id}");
        }
    }

    #[test]
    fn housing_exports_with_attribution_and_survives_the_europe_catalogue() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        h.register_housing_catalog().unwrap();
        assert_eq!(h.series_count(), europe::CATALOG.len() + housing::CATALOG.len());
        for (id, date, value) in [
            ("INE:IPV_MADRID", "2026-07-01", 116.2),
            ("INE:RENT_MADRID", "2024-01-01", 121.0),
            ("MIVAU:VT_MADRID", "2026-04-01", 4089.6),
            ("FHFA:CA", "2026-07-01", 500.0),
        ] {
            h.store(id, &[obs(date, value, None)], 100).unwrap();
        }
        // Europe's own registration retires what it is not given.
        h.register_europe_catalog().unwrap();
        let row = |id: &str| -> (String, String, String, i64) {
            h.conn()
                .query_row(
                    "SELECT src.code, s.status, s.frequency_code, s.export_allowed
                     FROM od_series s JOIN od_source src ON src.id = s.source_id
                     WHERE s.legacy_series_id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap()
        };
        let want = |src: &str, freq: &str| (src.to_string(), "active".to_string(), freq.to_string(), 1);
        assert_eq!(row("INE:IPV_MADRID"), want("ine", "quarterly"));
        assert_eq!(row("INE:RENT_MADRID"), want("ine", "annual"));
        assert_eq!(row("MIVAU:VT_MADRID"), want("mivau", "quarterly"));
        assert_eq!(row("FHFA:CA"), want("fhfa", "quarterly"));
        let end: String = h
            .conn()
            .query_row(
                "SELECT o.period_end FROM od_observation o JOIN od_series s ON s.id = o.series_id
                 WHERE s.legacy_series_id = 'INE:RENT_MADRID'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(end, "2025-01-01T00:00:00Z");
        let csv = h.export_csv().unwrap();
        assert!(csv.contains("FHFA:CA,2026-07-01,500,"), "{csv}");
        assert!(csv.contains("Ministerio de Vivienda"), "{csv}");
    }
}
