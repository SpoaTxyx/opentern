//! Native 15-minute crypto history in the local `history.db`
//! (`od_bar`), pilot: BTC only, one series per exchange and quote
//! currency — Coinbase `BTC-USD` in real USD and Binance `BTCUSDT`
//! labelled USDT. The two are never mixed or converted, and there
//! are no euro series. Higher timeframes derive from these bars;
//! only the native 15 minutes is stored.
//!
//! Each series backfills backwards window by window from the
//! latest bar to the start of its market, checkpointing after
//! every window in `od_schema_meta`, so closing the app (or the
//! PC) mid-backfill resumes where it stopped. Every window is an
//! `od_ingestion_run`; missing final slots inside the known
//! coverage become `od_gap` rows (Coinbase publishes no candle
//! for an interval with no trades — a gap is recorded, never
//! filled with an invented price). The bar still forming is
//! stored with `is_final = 0` and replaced on the next sync; once
//! closed it is final. Re-running a window is idempotent.
//!
//! Personal and local only: both sources are registered
//! `personal_only` with `export_allowed = 0`, so these bars never
//! leave this computer (Coinbase Market Data Terms, personal /
//! research use, no redistribution or benchmarks; Binance Vision
//! Dataset Terms v1.1, CC BY-NC-SA 4.0 plus personal-trading
//! permission, attribution to Binance Vision). No keys, no
//! trading, no execution: public endpoints only, spaced well
//! inside the published limits.

use crate::history::History;
use crate::provider::{self, Error, Result};
use rusqlite::{Connection, params};
use std::collections::HashSet;

/// One native bar: 15 minutes, aligned to the UTC epoch grid.
pub const BAR_MS: i64 = 900_000;
const BAR_SECS: i64 = 900;
/// Empty windows in a row before the start of the market is
/// declared (a quiet stretch is not the listing date).
const EMPTY_STREAK_DONE: i64 = 16;

/// One stored bar as the adapters deliver it.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar15 {
    pub start_ms: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub quote_volume: Option<f64>,
    pub trades: Option<i64>,
}

/// What one fetch covered: the bars, and the start of the range
/// they cover (an archive month may cover more than was asked).
pub struct Fetched {
    pub bars: Vec<Bar15>,
    pub covered_start_ms: i64,
}

/// A pilot series and everything its provenance row needs.
#[derive(Clone, Copy)]
pub struct Pilot {
    /// Stable `od_series.code`.
    pub code: &'static str,
    pub name: &'static str,
    pub source_code: &'static str,
    pub source_name: &'static str,
    pub provider_name: &'static str,
    pub homepage_url: &'static str,
    pub source_notes: &'static str,
    pub dataset_code: &'static str,
    pub dataset_name: &'static str,
    pub rate_limit_note: &'static str,
    /// Symbol at the source (`BTC-USD`, `BTCUSDT`).
    pub external_code: &'static str,
    pub venue_code: &'static str,
    pub venue_name: &'static str,
    /// Quote currency as it really is: `USD` or `USDT`, never merged.
    pub quote_currency: &'static str,
    pub licence_class: &'static str,
    pub store_allowed: Option<i64>,
    pub attribution: &'static str,
    pub retention_note: &'static str,
    pub terms_label: &'static str,
    pub terms_url: &'static str,
    pub terms_effective: Option<&'static str>,
    pub terms_notes: &'static str,
    pub adapter_name: &'static str,
    /// Bars per backfill window (the source's page size).
    pub window_bars: i64,
    /// Never ask before this (the market did not exist).
    pub floor_ms: i64,
    pub notes: &'static str,
}

/// Coinbase BTC-USD: real dollars, 300 candles per request,
/// public limit 10 requests/second per IP (we ask at most 2/s).
pub const COINBASE_BTC_USD: Pilot = Pilot {
    code: "coinbase:BTC-USD:15m",
    name: "Bitcoin / US dollar (Coinbase, 15m)",
    source_code: "coinbase_exchange",
    source_name: "Coinbase Exchange",
    provider_name: "Coinbase",
    homepage_url: "https://docs.cdp.coinbase.com",
    source_notes: "Spot principal; velas 15m, máx. 300 por petición, sin clave.",
    dataset_code: "exchange_candles",
    dataset_name: "Coinbase Exchange product candles",
    rate_limit_note: "Public: 10 requests/second per IP; this app asks at most 2/second",
    external_code: "BTC-USD",
    venue_code: "coinbase",
    venue_name: "Coinbase Exchange",
    quote_currency: "USD",
    licence_class: "personal_research",
    store_allowed: None,
    attribution: "Coinbase Exchange",
    retention_note: "no_plazo_expreso",
    terms_label: "Market Data Terms (actualizados 2026-08-07)",
    terms_url: "https://www.coinbase.com/legal/market_data",
    terms_effective: Some("2026-08-07T00:00:00Z"),
    terms_notes: "Licencia personal/investigación expresa. Prohibido redistribuir, crear benchmarks y entrenar IA. Sin plazo de retención expreso: base local personal, sin exportar.",
    adapter_name: "coinbase-candles-15m",
    window_bars: 300,
    // BTC-USD listed on Coinbase in January 2015.
    floor_ms: 1_420_070_400_000, // 2015-01-01T00:00:00Z
    notes: "Precio de Coinbase en USD reales. Sin vela en intervalos sin operaciones: el hueco se registra, no se rellena.",
};

/// Binance BTCUSDT: quoted in USDT, labelled as such and never
/// treated as USD. Deep history from the Binance Vision monthly
/// archive; the recent tail from the public klines API
/// (1,000 per request, weight 2 of 6,000/minute per IP).
pub const BINANCE_BTC_USDT: Pilot = Pilot {
    code: "binance:BTCUSDT:15m",
    name: "Bitcoin / Tether (Binance, 15m)",
    source_code: "binance_vision",
    source_name: "Binance Vision",
    provider_name: "Binance",
    homepage_url: "https://data.binance.vision",
    source_notes: "Archivo mensual Binance Vision + API pública de klines, sin clave. Cotización USDT, nunca USD.",
    dataset_code: "spot_klines_15m",
    dataset_name: "Binance spot klines 15m (Vision archive + public API)",
    rate_limit_note: "Klines weight 2 of 6,000/minute per IP; archive files spaced; this app asks at most 2/second",
    external_code: "BTCUSDT",
    venue_code: "binance",
    venue_name: "Binance",
    quote_currency: "USDT",
    licence_class: "personal_noncommercial",
    store_allowed: Some(1),
    attribution: "Binance Vision (CC BY-NC-SA 4.0)",
    retention_note: "personal_local_sin_redistribuir",
    terms_label: "Binance Vision Dataset Terms v1.1 (2026-12-21)",
    terms_url: "https://data.binance.vision/Binance_Vision-Terms_of_Use.pdf",
    terms_effective: Some("2026-12-21T00:00:00Z"),
    terms_notes: "CC BY-NC-SA 4.0 con permiso expreso de trading personal con fondos propios. Descargar/cachear permitido; prohibido uso comercial, redistribuir/hostear datos o derivados e integrarlos en productos comerciales. Atribución a Binance Vision.",
    adapter_name: "binance-vision-klines-15m",
    window_bars: 1000,
    // BTCUSDT listed on Binance in August 2017.
    floor_ms: 1_501_545_600_000, // 2017-08-01T00:00:00Z
    notes: "Precio de Binance en USDT (stablecoin), no en USD. Histórico profundo del archivo mensual Binance Vision con checksum; cola reciente por API pública.",
};

/// What one sync run did, for the log and the tests.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SyncReport {
    pub windows: usize,
    pub bars_seen: usize,
    pub bars_inserted: usize,
    pub bars_updated: usize,
    pub gaps_open: usize,
    pub backfill_done: bool,
    pub first_bar_ms: Option<i64>,
    pub last_final_ms: Option<i64>,
}

pub(crate) fn iso_ms(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let secs = ms.rem_euclid(86_400_000) / 1000;
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        crate::history::today_utc(days * 86_400_000),
        secs / 3600,
        (secs / 60) % 60,
        secs % 60
    )
}

fn db_err(e: rusqlite::Error) -> Error {
    Error::Bad(format!("history database: {e}"))
}

fn meta_get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM od_schema_meta WHERE key = ?1", params![key], |r| {
        r.get(0)
    })
    .ok()
}

fn meta_set(conn: &Connection, key: &str, value: &str, now_ms: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO od_schema_meta (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value,
             updated_at = excluded.updated_at",
        params![key, value, iso_ms(now_ms)],
    )
    .map_err(db_err)?;
    Ok(())
}

fn meta_key(pilot: &Pilot, what: &str) -> String {
    format!("crypto15:{}:{what}", pilot.code)
}

/// Ids of a registered pilot series and its provenance rows.
struct Registered {
    series_id: i64,
    source_id: i64,
    dataset_id: i64,
    terms_id: i64,
}

/// Registers (or refreshes) the pilot's source, terms, dataset,
/// instrument, venue, listing and series rows. Idempotent; never
/// touches stored bars or coverage.
fn register_pilot(conn: &Connection, pilot: &Pilot, now_ms: i64) -> Result<Registered> {
    let now = iso_ms(now_ms);
    conn.execute(
        "INSERT INTO od_source (code, name, provider, source_kind, homepage_url,
             access_kind, requires_key, cost_class, status, app_catalog_code,
             legacy_sync_code, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'exchange', ?4, 'public_no_key', 0, 'free',
             'active', ?5, ?5, ?6, ?7, ?7)
         ON CONFLICT(code) DO UPDATE SET name = excluded.name,
             status = 'active', notes = excluded.notes,
             updated_at = excluded.updated_at",
        params![
            pilot.source_code,
            pilot.source_name,
            pilot.provider_name,
            pilot.homepage_url,
            pilot.venue_code,
            pilot.source_notes,
            now
        ],
    )
    .map_err(db_err)?;
    let source_id: i64 = conn
        .query_row(
            "SELECT id FROM od_source WHERE code = ?1",
            params![pilot.source_code],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    conn.execute(
        "INSERT OR IGNORE INTO od_source_terms (source_id, version_label,
             terms_url, effective_at, checked_at, licence_class, personal_only,
             store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed,
             attribution_text, retention_note, notes)
         VALUES (?1, ?2, ?3, ?4, '2026-12-22T00:00:00Z', ?5, 1, ?6, 1, 1, 0, 0,
             0, 0, ?7, ?8, ?9)",
        params![
            source_id,
            pilot.terms_label,
            pilot.terms_url,
            pilot.terms_effective,
            pilot.licence_class,
            pilot.store_allowed,
            pilot.attribution,
            pilot.retention_note,
            pilot.terms_notes
        ],
    )
    .map_err(db_err)?;
    let terms_id: i64 = conn
        .query_row(
            "SELECT id FROM od_source_terms WHERE source_id = ?1
             ORDER BY checked_at DESC, id DESC LIMIT 1",
            params![source_id],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    conn.execute(
        "INSERT INTO od_dataset (source_id, code, name, delay_seconds,
             rate_limit_note, status)
         VALUES (?1, ?2, ?3, 0, ?4, 'active')
         ON CONFLICT(source_id, code) DO UPDATE SET name = excluded.name,
             rate_limit_note = excluded.rate_limit_note, status = 'active'",
        params![source_id, pilot.dataset_code, pilot.dataset_name, pilot.rate_limit_note],
    )
    .map_err(db_err)?;
    let dataset_id: i64 = conn
        .query_row(
            "SELECT id FROM od_dataset WHERE source_id = ?1 AND code = ?2",
            params![source_id, pilot.dataset_code],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    // Instrument (BTC), venue and listing, so the quote currency
    // lives in the identity, not only in a note.
    let listing_code = format!("{}:{}", pilot.venue_code, pilot.external_code);
    for (kind, code, name) in [
        ("instrument", "BTC", "Bitcoin"),
        ("venue", pilot.venue_code, pilot.venue_name),
        ("listing", listing_code.as_str(), pilot.external_code),
    ] {
        conn.execute(
            "INSERT INTO od_subject (subject_type, code, display_name, status,
                 created_at, updated_at)
             VALUES (?1, ?2, ?3, 'active', ?4, ?4)
             ON CONFLICT(subject_type, code) DO UPDATE SET
                 display_name = excluded.display_name, updated_at = excluded.updated_at",
            params![kind, code, name, now],
        )
        .map_err(db_err)?;
    }
    let instrument_id: i64 = conn
        .query_row(
            "SELECT id FROM od_subject WHERE subject_type = 'instrument' AND code = 'BTC'",
            [],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    let venue_id: i64 = conn
        .query_row(
            "SELECT id FROM od_subject WHERE subject_type = 'venue' AND code = ?1",
            params![pilot.venue_code],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    conn.execute(
        "INSERT OR IGNORE INTO od_instrument (subject_id, instrument_kind, currency)
         VALUES (?1, 'token', 'BTC')",
        params![instrument_id],
    )
    .map_err(db_err)?;
    conn.execute(
        "INSERT OR IGNORE INTO od_venue (subject_id, venue_kind, timezone)
         VALUES (?1, 'crypto_exchange', 'UTC')",
        params![venue_id],
    )
    .map_err(db_err)?;
    let listing_id: i64 = conn
        .query_row(
            "SELECT id FROM od_subject WHERE subject_type = 'listing' AND code = ?1",
            params![listing_code],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    conn.execute(
        "INSERT INTO od_listing (subject_id, instrument_subject_id,
             venue_subject_id, symbol, quote_currency, is_primary)
         VALUES (?1, ?2, ?3, ?4, ?5, 1)
         ON CONFLICT(venue_subject_id, symbol, valid_from) DO UPDATE SET
             quote_currency = excluded.quote_currency",
        params![
            listing_id,
            instrument_id,
            venue_id,
            pilot.external_code,
            pilot.quote_currency
        ],
    )
    .map_err(db_err)?;
    conn.execute(
        "INSERT OR IGNORE INTO od_metric (code, name, default_unit, description)
         VALUES ('ohlcv_15m', 'Velas OHLCV 15m', NULL,
             'Vela nativa de 15 minutos: apertura, máximo, mínimo, cierre y volumen.')",
        [],
    )
    .map_err(db_err)?;
    conn.execute(
        "INSERT INTO od_series (code, name, subject_id, metric_id, dataset_id,
             source_id, terms_id, external_code, is_derived, frequency_code,
             timeframe_seconds, calendar_timezone, unit, currency, delay_seconds,
             adjustment_default, licence_class, personal_only, store_allowed,
             display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, attribution_text, retention_policy_id,
             status, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3,
             (SELECT id FROM od_metric WHERE code = 'ohlcv_15m'),
             ?4, ?5, ?6, ?7, 0, '15m', 900, 'UTC', 'BTC', ?8, 0, 'none',
             ?9, 1, ?10, 1, 1, 0, 0, ?11,
             (SELECT id FROM od_retention_policy WHERE code = 'crypto_15m_long'),
             'active', ?12, ?13, ?13)
         ON CONFLICT(code) DO UPDATE SET name = excluded.name,
             dataset_id = excluded.dataset_id, source_id = excluded.source_id,
             terms_id = excluded.terms_id, external_code = excluded.external_code,
             currency = excluded.currency, licence_class = excluded.licence_class,
             personal_only = 1, store_allowed = excluded.store_allowed,
             export_allowed = 0, redistribute_allowed = 0,
             attribution_text = excluded.attribution_text,
             status = 'active', notes = excluded.notes,
             updated_at = excluded.updated_at",
        params![
            pilot.code,
            pilot.name,
            instrument_id,
            dataset_id,
            source_id,
            terms_id,
            pilot.external_code,
            pilot.quote_currency,
            pilot.licence_class,
            pilot.store_allowed,
            pilot.attribution,
            pilot.notes,
            now
        ],
    )
    .map_err(db_err)?;
    let series_id: i64 = conn
        .query_row("SELECT id FROM od_series WHERE code = ?1", params![pilot.code], |r| {
            r.get(0)
        })
        .map_err(db_err)?;
    Ok(Registered {
        series_id,
        source_id,
        dataset_id,
        terms_id,
    })
}

fn align_down(ms: i64) -> i64 {
    ms.div_euclid(BAR_MS) * BAR_MS
}

/// (first bar start, last final bar start) stored for a series.
fn coverage(conn: &Connection, series_id: i64) -> (Option<i64>, Option<i64>) {
    let first = conn
        .query_row(
            "SELECT MIN(source_time_ms) FROM od_bar
             WHERE series_id = ?1 AND timeframe_seconds = ?2",
            params![series_id, BAR_SECS],
            |r| r.get::<_, Option<i64>>(0),
        )
        .ok()
        .flatten();
    let last_final = conn
        .query_row(
            "SELECT MAX(source_time_ms) FROM od_bar
             WHERE series_id = ?1 AND timeframe_seconds = ?2 AND is_final = 1",
            params![series_id, BAR_SECS],
            |r| r.get::<_, Option<i64>>(0),
        )
        .ok()
        .flatten();
    (first, last_final)
}

/// Stores one fetched window in a transaction: ingestion run,
/// bar upserts, gap scan over the covered range, coverage and
/// the caller's checkpoint keys. Returns (inserted, updated).
#[allow(clippy::too_many_arguments)]
fn store_window(
    h: &mut History,
    pilot: &Pilot,
    reg: &Registered,
    range_start: i64,
    range_end: i64,
    fetched: &Fetched,
    now_ms: i64,
    checkpoint: &[(&str, String)],
) -> Result<(usize, usize)> {
    let tx = h.conn_mut().transaction().map_err(db_err)?;
    tx.execute(
        "INSERT INTO od_ingestion_run (source_id, dataset_id, series_id,
             adapter_name, terms_id, started_at, status, range_start, range_end)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'running', ?7, ?8)",
        params![
            reg.source_id,
            reg.dataset_id,
            reg.series_id,
            pilot.adapter_name,
            reg.terms_id,
            iso_ms(now_ms),
            iso_ms(range_start),
            iso_ms(range_end)
        ],
    )
    .map_err(db_err)?;
    let run_id = tx.last_insert_rowid();
    // Validate and dedupe (last wins); anything off-grid, outside
    // the covered range or impossible is dropped, never stored.
    let mut by_start: std::collections::BTreeMap<i64, &Bar15> = Default::default();
    let mut dropped = 0usize;
    for b in &fetched.bars {
        let valid = b.start_ms.rem_euclid(BAR_MS) == 0
            && b.start_ms >= range_start
            && b.start_ms < range_end
            && [b.open, b.high, b.low, b.close, b.volume].iter().all(|v| v.is_finite())
            && b.high >= b.low
            && b.high >= b.open
            && b.high >= b.close
            && b.low <= b.open
            && b.low <= b.close
            && b.volume >= 0.0;
        if valid {
            by_start.insert(b.start_ms, b);
        } else {
            dropped += 1;
        }
    }
    let existing: HashSet<i64> = {
        let mut stmt = tx
            .prepare(
                "SELECT source_time_ms FROM od_bar WHERE series_id = ?1
                 AND timeframe_seconds = ?2 AND source_time_ms >= ?3
                 AND source_time_ms < ?4",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![reg.series_id, BAR_SECS, range_start, range_end], |r| {
                r.get::<_, i64>(0)
            })
            .map_err(db_err)?;
        rows.flatten().collect()
    };
    let (mut inserted, mut updated) = (0usize, 0usize);
    for b in by_start.values() {
        let is_final = i64::from(b.start_ms + BAR_MS <= now_ms);
        // A closed bar whose values change on re-download is a
        // source correction: keep the new values, mark revised.
        let changed = tx
            .execute(
                "INSERT INTO od_bar (series_id, timeframe_seconds, bar_start,
                     bar_end, open, high, low, close, volume, quote_volume,
                     source_time_ms, trades_count, is_final, quality,
                     retrieved_at, ingestion_run_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                     ?13, 'official', ?14, ?15)
                 ON CONFLICT(series_id, timeframe_seconds, bar_start) DO UPDATE SET
                     open = excluded.open, high = excluded.high,
                     low = excluded.low, close = excluded.close,
                     volume = excluded.volume,
                     quote_volume = excluded.quote_volume,
                     trades_count = excluded.trades_count,
                     is_final = excluded.is_final,
                     quality = CASE WHEN od_bar.is_final = 1
                         AND (od_bar.open != excluded.open
                           OR od_bar.high != excluded.high
                           OR od_bar.low != excluded.low
                           OR od_bar.close != excluded.close
                           OR od_bar.volume != excluded.volume)
                         THEN 'revised' ELSE od_bar.quality END,
                     retrieved_at = excluded.retrieved_at,
                     ingestion_run_id = excluded.ingestion_run_id
                 WHERE od_bar.open != excluded.open
                    OR od_bar.high != excluded.high
                    OR od_bar.low != excluded.low
                    OR od_bar.close != excluded.close
                    OR od_bar.volume != excluded.volume
                    OR od_bar.is_final != excluded.is_final",
                params![
                    reg.series_id,
                    BAR_SECS,
                    iso_ms(b.start_ms),
                    iso_ms(b.start_ms + BAR_MS),
                    b.open,
                    b.high,
                    b.low,
                    b.close,
                    b.volume,
                    b.quote_volume,
                    b.start_ms,
                    b.trades,
                    is_final,
                    iso_ms(now_ms),
                    run_id
                ],
            )
            .map_err(db_err)?;
        if existing.contains(&b.start_ms) {
            updated += changed;
        } else {
            inserted += changed;
        }
    }
    // Gap scan: final slots inside the known coverage with no bar
    // are recorded; slots that now have a bar resolve their gap.
    let (first, last_final) = coverage(&tx, reg.series_id);
    if let (Some(first), Some(last_final)) = (first, last_final) {
        let scan_start = range_start.max(first);
        let scan_end = range_end.min(last_final + BAR_MS);
        if scan_start < scan_end {
            let present: HashSet<i64> = {
                let mut stmt = tx
                    .prepare(
                        "SELECT source_time_ms FROM od_bar WHERE series_id = ?1
                         AND timeframe_seconds = ?2 AND source_time_ms >= ?3
                         AND source_time_ms < ?4",
                    )
                    .map_err(db_err)?;
                let rows = stmt
                    .query_map(params![reg.series_id, BAR_SECS, scan_start, scan_end], |r| {
                        r.get::<_, i64>(0)
                    })
                    .map_err(db_err)?;
                rows.flatten().collect()
            };
            let mut slot = align_down(scan_start);
            if slot < scan_start {
                slot += BAR_MS;
            }
            let mut gap_from: Option<i64> = None;
            let mut runs: Vec<(i64, i64)> = Vec::new();
            while slot < scan_end {
                if present.contains(&slot) {
                    if let Some(from) = gap_from.take() {
                        runs.push((from, slot));
                    }
                } else if gap_from.is_none() {
                    gap_from = Some(slot);
                }
                slot += BAR_MS;
            }
            if let Some(from) = gap_from {
                runs.push((from, scan_end));
            }
            for (from, to) in &runs {
                tx.execute(
                    "INSERT INTO od_gap (series_id, timeframe_seconds, gap_start,
                         gap_end, reason, status, detected_at, notes)
                     VALUES (?1, ?2, ?3, ?4, 'source_no_data', 'open', ?5, ?6)
                     ON CONFLICT(series_id, timeframe_seconds, gap_start, gap_end)
                     DO UPDATE SET status = 'open', resolved_at = NULL",
                    params![
                        reg.series_id,
                        BAR_SECS,
                        iso_ms(*from),
                        iso_ms(*to),
                        iso_ms(now_ms),
                        "Sin vela de la fuente en este intervalo (sin operaciones o hueco de origen); no rellenado."
                    ],
                )
                .map_err(db_err)?;
            }
            // Gaps fully inside the scanned range that no longer
            // miss any slot are backfilled.
            tx.execute(
                "UPDATE od_gap SET status = 'backfilled', resolved_at = ?4
                 WHERE series_id = ?1 AND timeframe_seconds = ?2
                   AND status = 'open' AND gap_start >= ?3 AND gap_end <= ?5",
                params![
                    reg.series_id,
                    BAR_SECS,
                    iso_ms(scan_start),
                    iso_ms(now_ms),
                    iso_ms(scan_end)
                ],
            )
            .map_err(db_err)?;
            // The UPDATE above cannot see which slots are missing;
            // reopen any gap that still overlaps a missing run.
            for (from, to) in &runs {
                tx.execute(
                    "UPDATE od_gap SET status = 'open', resolved_at = NULL
                     WHERE series_id = ?1 AND timeframe_seconds = ?2
                       AND gap_start < ?4 AND gap_end > ?3",
                    params![reg.series_id, BAR_SECS, iso_ms(*from), iso_ms(*to)],
                )
                .map_err(db_err)?;
            }
        }
        tx.execute(
            "UPDATE od_series SET coverage_start = ?2, coverage_end = ?3,
                 updated_at = ?4 WHERE id = ?1",
            params![
                reg.series_id,
                iso_ms(first),
                iso_ms(last_final + BAR_MS),
                iso_ms(now_ms)
            ],
        )
        .map_err(db_err)?;
    }
    for (what, value) in checkpoint {
        meta_set(&tx, &meta_key(pilot, what), value, now_ms)?;
    }
    tx.execute(
        "UPDATE od_ingestion_run SET finished_at = ?2, status = ?3,
             rows_seen = ?4, rows_inserted = ?5, rows_updated = ?6,
             error_message = ?7 WHERE id = ?1",
        params![
            run_id,
            iso_ms(now_ms),
            if dropped > 0 { "partial" } else { "ok" },
            fetched.bars.len() as i64,
            inserted as i64,
            updated as i64,
            (dropped > 0).then(|| format!("{dropped} invalid bars dropped"))
        ],
    )
    .map_err(db_err)?;
    tx.commit().map_err(db_err)?;
    Ok((inserted, updated))
}

fn record_failed_window(
    h: &mut History,
    pilot: &Pilot,
    reg: &Registered,
    range_start: i64,
    range_end: i64,
    now_ms: i64,
    error: &Error,
) {
    let _ = h.conn_mut().execute(
        "INSERT INTO od_ingestion_run (source_id, dataset_id, series_id,
             adapter_name, terms_id, started_at, finished_at, status,
             range_start, range_end, error_message)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, 'error', ?7, ?8, ?9)",
        params![
            reg.source_id,
            reg.dataset_id,
            reg.series_id,
            pilot.adapter_name,
            reg.terms_id,
            iso_ms(now_ms),
            iso_ms(range_start),
            iso_ms(range_end),
            error.to_string()
        ],
    );
}

/// Syncs one pilot series: the latest window first (including
/// the bar still forming), then backwards window by window until
/// the market's start or `max_windows` windows this run. The
/// checkpoint after each window makes any interruption resumable;
/// a failed window is recorded and retried next run, never
/// skipped. `fetch(start, end)` returns the bars whose start is
/// in `[start, end)`.
pub(crate) fn sync_pilot(
    h: &mut History,
    pilot: &Pilot,
    max_windows: usize,
    fetch: &mut dyn FnMut(i64, i64) -> Result<Fetched>,
    clock: &mut dyn FnMut() -> i64,
) -> Result<SyncReport> {
    let now_ms = clock();
    if h.migration_error().is_some() {
        return Err(Error::Bad(
            "history database migration pending; crypto history waits".into(),
        ));
    }
    let reg = register_pilot(h.conn_mut(), pilot, now_ms)?;
    crate::derived15::register_derived(h.conn_mut(), pilot, now_ms)?;
    let mut report = SyncReport::default();
    let current = align_down(now_ms);
    let latest_end = current + BAR_MS;
    let latest_start = latest_end - pilot.window_bars * BAR_MS;
    let (_, prev_last_final) = coverage(h.conn(), reg.series_id);
    // 1. Latest window: tail, forming bar, and the anchor the
    //    backwards fill starts from.
    let fetched = match fetch(latest_start, latest_end) {
        Ok(f) => f,
        Err(e) => {
            record_failed_window(h, pilot, &reg, latest_start, latest_end, now_ms, &e);
            return Err(e);
        }
    };
    report.windows += 1;
    report.bars_seen += fetched.bars.len();
    let covered = fetched.covered_start_ms.min(latest_start);
    let (ins, upd) = store_window(h, pilot, &reg, covered, latest_end, &fetched, now_ms, &[])?;
    report.bars_inserted += ins;
    report.bars_updated += upd;
    // 2. Backwards fill. State: next window end, how far down to
    //    fill (`fill_until`: the floor for the first backfill, or
    //    the previous coverage when the PC was off a long time),
    //    and the empty-window streak near the listing.
    let done = meta_get(h.conn(), &meta_key(pilot, "backfill_done")).as_deref() == Some("1");
    let mut next_end: i64 = meta_get(h.conn(), &meta_key(pilot, "next_end_ms"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(covered);
    let mut fill_until: i64 = meta_get(h.conn(), &meta_key(pilot, "fill_until_ms"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(pilot.floor_ms);
    let mut empty_streak: i64 = meta_get(h.conn(), &meta_key(pilot, "empty_streak"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if done {
        // Only a PC-off gap between the old coverage and the
        // latest window reopens the fill, down to that coverage.
        if let Some(prev) = prev_last_final
            && prev + BAR_MS < covered
        {
            next_end = covered;
            fill_until = prev + BAR_MS;
            empty_streak = 0;
            meta_set(h.conn(), &meta_key(pilot, "backfill_done"), "0", now_ms)?;
        } else {
            report.backfill_done = true;
            let (first, last_final) = coverage(h.conn(), reg.series_id);
            report.first_bar_ms = first;
            report.last_final_ms = last_final;
            report.gaps_open = open_gaps(h.conn(), reg.series_id);
            return Ok(report);
        }
    }
    while report.windows < max_windows && next_end > fill_until {
        let start = (next_end - pilot.window_bars * BAR_MS).max(pilot.floor_ms);
        let fetched = match fetch(start, next_end) {
            Ok(f) => f,
            Err(e) => {
                record_failed_window(h, pilot, &reg, start, next_end, now_ms, &e);
                // Checkpoint stays: this window retries next run.
                meta_set(h.conn(), &meta_key(pilot, "next_end_ms"), &next_end.to_string(), now_ms)?;
                meta_set(
                    h.conn(),
                    &meta_key(pilot, "fill_until_ms"),
                    &fill_until.to_string(),
                    now_ms,
                )?;
                return Err(e);
            }
        };
        report.windows += 1;
        report.bars_seen += fetched.bars.len();
        let covered_start = fetched.covered_start_ms.min(start).max(pilot.floor_ms);
        if fetched.bars.is_empty() {
            empty_streak += 1;
        } else {
            empty_streak = 0;
        }
        let reached_floor = covered_start <= pilot.floor_ms;
        let searching_listing = fill_until <= pilot.floor_ms;
        let finished =
            covered_start <= fill_until || (searching_listing && (reached_floor || empty_streak >= EMPTY_STREAK_DONE));
        let (ins, upd) = store_window(
            h,
            pilot,
            &reg,
            covered_start,
            next_end,
            &fetched,
            clock(),
            &[
                ("next_end_ms", covered_start.to_string()),
                ("fill_until_ms", fill_until.to_string()),
                ("empty_streak", empty_streak.to_string()),
                ("backfill_done", if finished { "1".into() } else { "0".into() }),
            ],
        )?;
        report.bars_inserted += ins;
        report.bars_updated += upd;
        next_end = covered_start;
        if finished {
            report.backfill_done = true;
            break;
        }
    }
    if next_end <= fill_until {
        report.backfill_done = true;
        meta_set(h.conn(), &meta_key(pilot, "backfill_done"), "1", now_ms)?;
    }
    let (first, last_final) = coverage(h.conn(), reg.series_id);
    report.first_bar_ms = first;
    report.last_final_ms = last_final;
    report.gaps_open = open_gaps(h.conn(), reg.series_id);
    Ok(report)
}

fn open_gaps(conn: &Connection, series_id: i64) -> usize {
    conn.query_row(
        "SELECT COUNT(*) FROM od_gap WHERE series_id = ?1 AND status = 'open'",
        params![series_id],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0) as usize
}

/// Stored 15m bars of a pilot series in `[from_ms, to_ms)`,
/// oldest first, with their final flag.
pub fn bars_15m(h: &History, pilot: &Pilot, from_ms: i64, to_ms: i64) -> Vec<(Bar15, bool)> {
    let Ok(mut stmt) = h.conn().prepare(
        "SELECT b.source_time_ms, b.open, b.high, b.low, b.close, b.volume,
                b.quote_volume, b.trades_count, b.is_final
         FROM od_bar b JOIN od_series s ON s.id = b.series_id
         WHERE s.code = ?1 AND b.timeframe_seconds = ?2
           AND b.source_time_ms >= ?3 AND b.source_time_ms < ?4
         ORDER BY b.source_time_ms",
    ) else {
        return Vec::new();
    };
    let rows = stmt.query_map(params![pilot.code, BAR_SECS, from_ms, to_ms], |r| {
        Ok((
            Bar15 {
                start_ms: r.get(0)?,
                open: r.get(1)?,
                high: r.get(2)?,
                low: r.get(3)?,
                close: r.get(4)?,
                volume: r.get(5)?,
                quote_volume: r.get(6)?,
                trades: r.get(7)?,
            },
            r.get::<_, i64>(8)? == 1,
        ))
    });
    rows.map(|rows| rows.flatten().collect()).unwrap_or_default()
}

/// Coinbase fetch: one window of at most 300 candles, spaced to
/// at most 2 requests/second (public limit is 10/second per IP).
fn coinbase_fetch() -> impl FnMut(i64, i64) -> Result<Fetched> {
    let agent = provider::Shared;
    let mut first = true;
    move |start: i64, end: i64| {
        if !first {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        first = false;
        // Coinbase includes both ends: asking start..last-bar-start
        // returns at most 300 candles for a 300-bar window.
        let url = format!(
            "https://api.exchange.coinbase.com/products/BTC-USD/candles\
             ?granularity=900&start={}&end={}",
            provider::rfc3339(start),
            provider::rfc3339(end - BAR_MS)
        );
        let bars = crate::coinbase::parse_candles(&provider::get_json(&agent, &url)?)?
            .into_iter()
            .filter(|b| b.time >= start && b.time < end)
            .map(|b| Bar15 {
                start_ms: b.time,
                open: b.open,
                high: b.high,
                low: b.low,
                close: b.close,
                volume: b.volume,
                quote_volume: None,
                trades: None,
            })
            .collect();
        Ok(Fetched {
            bars,
            covered_start_ms: start,
        })
    }
}

/// Runs the BTC 15m pilot sync (Coinbase BTC-USD in USD and
/// Binance BTCUSDT in USDT, kept apart) on the caller's thread — call it from a
/// background one. Each source records its own sync result; one
/// failing does not stop the other. Returns both reports.
pub fn update_crypto15_pilot() -> Vec<(&'static str, Result<SyncReport>)> {
    let mut out = Vec::new();
    for (pilot, fetch) in [
        (
            &COINBASE_BTC_USD,
            Box::new(coinbase_fetch()) as Box<dyn FnMut(i64, i64) -> Result<Fetched>>,
        ),
        (
            &BINANCE_BTC_USDT,
            Box::new(crate::binance_vision::fetch()) as Box<dyn FnMut(i64, i64) -> Result<Fetched>>,
        ),
    ] {
        let result: Result<SyncReport> = (|| {
            let mut h = History::open()?;
            let mut fetch = fetch;
            let report = sync_pilot(&mut h, pilot, usize::MAX, &mut fetch, &mut provider::now_ms)?;
            h.record_sync(pilot.venue_code, true, None);
            Ok(report)
        })();
        if let Err(e) = &result
            && let Ok(mut h) = History::open()
        {
            h.record_sync(pilot.venue_code, false, Some(&e.to_string()));
        }
        out.push((pilot.code, result));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;
    // 2026-12-20T00:00:00Z, on the 15m grid.
    const T0: i64 = 1_767_139_200_000;

    fn bar(start_ms: i64, close: f64) -> Bar15 {
        Bar15 {
            start_ms,
            open: close,
            high: close + 1.0,
            low: close - 1.0,
            close,
            volume: 2.0,
            quote_volume: None,
            trades: None,
        }
    }

    fn open() -> (tempfile::TempDir, History) {
        let dir = tempfile::tempdir().unwrap();
        let h = History::open_at(&dir.path().join("history.db")).unwrap();
        (dir, h)
    }

    /// A fake source holding `bars`, answering windows from them.
    fn fake(bars: Vec<Bar15>) -> impl FnMut(i64, i64) -> Result<Fetched> {
        move |start, end| {
            Ok(Fetched {
                bars: bars
                    .iter()
                    .filter(|b| b.start_ms >= start && b.start_ms < end)
                    .cloned()
                    .collect(),
                covered_start_ms: start,
            })
        }
    }

    fn pilot_small() -> Pilot {
        Pilot {
            window_bars: 4,
            floor_ms: T0 - 3 * DAY,
            ..COINBASE_BTC_USD
        }
    }

    #[test]
    fn backfill_resumes_idempotent_and_finalizes_forming_bar() {
        let (_dir, mut h) = open();
        let pilot = pilot_small();
        // Two days of bars ending in the forming bar at T0.
        let bars: Vec<Bar15> = (0..=8).map(|i| bar(T0 - (8 - i) * BAR_MS, 100.0 + i as f64)).collect();
        let now = T0 + BAR_MS / 2;
        // First run: latest window only (interrupted backfill).
        let r1 = sync_pilot(&mut h, &pilot, 1, &mut fake(bars.clone()), &mut || now).unwrap();
        assert_eq!(r1.windows, 1);
        assert!(!r1.backfill_done);
        assert_eq!(bars_15m(&h, &pilot, 0, T0 + BAR_MS).len(), 4);
        // The forming bar is stored not-final.
        let stored = bars_15m(&h, &pilot, T0, T0 + BAR_MS);
        assert_eq!(stored.len(), 1);
        assert!(!stored[0].1, "forming bar must not be final");
        // Resume: finishes the backfill to the floor.
        let r2 = sync_pilot(&mut h, &pilot, 100, &mut fake(bars.clone()), &mut || now).unwrap();
        assert!(r2.backfill_done);
        assert_eq!(r2.first_bar_ms, Some(T0 - 8 * BAR_MS));
        assert_eq!(bars_15m(&h, &pilot, 0, T0 + BAR_MS).len(), 9);
        // Idempotent: same data again inserts and updates nothing.
        let r3 = sync_pilot(&mut h, &pilot, 100, &mut fake(bars.clone()), &mut || now).unwrap();
        assert_eq!((r3.bars_inserted, r3.bars_updated), (0, 0));
        // Later, the forming bar closes with a new close: final.
        let mut bars2 = bars.clone();
        bars2.last_mut().unwrap().close = 111.0;
        bars2.last_mut().unwrap().high = 112.0;
        let r4 = sync_pilot(&mut h, &pilot, 100, &mut fake(bars2), &mut || T0 + BAR_MS + 1000).unwrap();
        assert_eq!(r4.bars_updated, 1);
        let stored = bars_15m(&h, &pilot, T0, T0 + BAR_MS);
        assert!(stored[0].1 && stored[0].0.close == 111.0);
    }

    #[test]
    fn gaps_recorded_and_resolved_never_filled() {
        let (_dir, mut h) = open();
        let pilot = pilot_small();
        // Missing the bar at T0-2*BAR inside the coverage.
        let bars: Vec<Bar15> = [4, 3, 1, 0].iter().map(|i| bar(T0 - i * BAR_MS, 100.0)).collect();
        let now = T0 + BAR_MS / 2;
        let r = sync_pilot(&mut h, &pilot, 100, &mut fake(bars), &mut || now).unwrap();
        assert_eq!(r.gaps_open, 1);
        let (reason, status): (String, String) = h
            .conn()
            .query_row("SELECT reason, status FROM od_gap", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((reason.as_str(), status.as_str()), ("source_no_data", "open"));
        // No invented bar at the missing slot.
        assert!(bars_15m(&h, &pilot, T0 - 2 * BAR_MS, T0 - BAR_MS).is_empty());
        // The source later publishes it: gap resolves, bar stored.
        let bars: Vec<Bar15> = (0..=4).map(|i| bar(T0 - i * BAR_MS, 100.0)).collect();
        // Force a refill window over the gap (PC-off style reopen
        // is covered elsewhere; here clear the done flag).
        meta_set(h.conn(), &meta_key(&pilot, "backfill_done"), "0", now).unwrap();
        meta_set(
            h.conn(),
            &meta_key(&pilot, "next_end_ms"),
            &(T0 + BAR_MS).to_string(),
            now,
        )
        .unwrap();
        meta_set(
            h.conn(),
            &meta_key(&pilot, "fill_until_ms"),
            &(T0 - 4 * BAR_MS).to_string(),
            now,
        )
        .unwrap();
        let r = sync_pilot(&mut h, &pilot, 100, &mut fake(bars), &mut || now).unwrap();
        assert_eq!(r.gaps_open, 0);
        assert_eq!(bars_15m(&h, &pilot, T0 - 2 * BAR_MS, T0 - BAR_MS).len(), 1);
    }

    #[test]
    fn failed_window_recorded_and_retried_not_skipped() {
        let (_dir, mut h) = open();
        let pilot = pilot_small();
        let bars: Vec<Bar15> = (0..=8).map(|i| bar(T0 - i * BAR_MS, 100.0)).collect();
        let now = T0 + BAR_MS;
        let mut calls = 0;
        let mut flaky = |start: i64, end: i64| {
            calls += 1;
            if calls == 2 {
                return Err(Error::Offline);
            }
            Ok(Fetched {
                bars: bars
                    .iter()
                    .filter(|b| b.start_ms >= start && b.start_ms < end)
                    .cloned()
                    .collect(),
                covered_start_ms: start,
            })
        };
        assert!(sync_pilot(&mut h, &pilot, 100, &mut flaky, &mut || now).is_err());
        let errors: i64 = h
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM od_ingestion_run WHERE status = 'error'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(errors, 1);
        // Next run resumes at the failed window and completes.
        let r = sync_pilot(&mut h, &pilot, 100, &mut fake(bars), &mut || now).unwrap();
        assert!(r.backfill_done);
        assert_eq!(r.first_bar_ms, Some(T0 - 8 * BAR_MS));
    }

    #[test]
    fn pc_off_gap_fills_down_to_old_coverage() {
        let (_dir, mut h) = open();
        let pilot = pilot_small();
        let bars: Vec<Bar15> = (0..=8).map(|i| bar(T0 - i * BAR_MS, 100.0)).collect();
        let now = T0 + BAR_MS;
        sync_pilot(&mut h, &pilot, 100, &mut fake(bars), &mut || now).unwrap();
        // PC off for 3 days; source now has bars up to T0+3d.
        let later = T0 + 3 * DAY;
        let bars: Vec<Bar15> = (0..=(8 + 3 * 96)).map(|i| bar(later - i * BAR_MS, 100.0)).collect();
        let r = sync_pilot(&mut h, &pilot, 100, &mut fake(bars), &mut || later + BAR_MS).unwrap();
        assert!(r.backfill_done);
        assert_eq!(r.gaps_open, 0);
        assert_eq!(bars_15m(&h, &pilot, T0, later + BAR_MS).len(), (3 * 96 + 1) as usize);
    }

    #[test]
    fn provenance_personal_only_and_quote_currency() {
        let (_dir, mut h) = open();
        let now = T0 + BAR_MS;
        for pilot in [&COINBASE_BTC_USD, &BINANCE_BTC_USDT] {
            let p = Pilot {
                window_bars: 4,
                floor_ms: T0 - DAY,
                ..*pilot
            };
            let bars = vec![bar(T0, 100.0)];
            sync_pilot(&mut h, &p, 100, &mut fake(bars), &mut || now).unwrap();
            let (currency, personal, export, source): (String, i64, i64, String) = h
                .conn()
                .query_row(
                    "SELECT currency, personal_only, export_allowed, source_code
                     FROM od_v_series_provenance WHERE series_code = ?1",
                    params![pilot.code],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(currency, pilot.quote_currency);
            assert_eq!((personal, export), (1, 0));
            assert_eq!(source, pilot.source_code);
        }
        // USD and USDT series coexist, distinct.
        let n: i64 = h
            .conn()
            .query_row("SELECT COUNT(*) FROM od_series WHERE frequency_code = '15m'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(n, 2);
    }
}
