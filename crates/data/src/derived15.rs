//! Higher timeframes derived from the native 15-minute bars
//! (`crypto15`): 1h, 4h, daily, weekly and 2-weekly, aligned in
//! UTC (weekly from Monday 00:00 UTC; 2-weekly anchored on
//! Monday 1970-01-05 UTC). Only the native 15 minutes is stored;
//! derived bars are computed on read and registered in
//! `od_series`/`od_derived_definition` so their provenance —
//! same source, same quote currency, same licence — is explicit.
//! A derived bar is final only when its whole bucket has closed
//! and every 15-minute slot is present; a bucket with gaps is
//! reported incomplete, never silently treated as whole.

use crate::crypto15::{BAR_MS, Bar15, Pilot, bars_15m};
use crate::history::History;
use crate::provider::{Error, Result};
use rusqlite::{Connection, params};

/// (timeframe seconds, code suffix, frequency code, label)
pub const DERIVED: &[(i64, &str, &str, &str)] = &[
    (3_600, "1h", "1h", "1h"),
    (14_400, "4h", "4h", "4h"),
    (86_400, "1d", "daily", "daily"),
    (604_800, "1w", "weekly", "weekly"),
    (1_209_600, "2w", "2weekly", "2-weekly"),
];

/// Monday 1970-01-05T00:00:00Z: the weekly/2-weekly anchor.
const MONDAY_ANCHOR_MS: i64 = 4 * 86_400_000;

/// One derived bar with its completeness.
#[derive(Clone, Debug, PartialEq)]
pub struct DerivedBar {
    pub bar: Bar15,
    /// Bucket closed and every 15m slot present and final.
    pub is_final: bool,
    pub present: usize,
    pub expected: usize,
}

/// Start of the bucket containing `ms` for `tf_secs`, UTC.
pub fn bucket_start(ms: i64, tf_secs: i64) -> i64 {
    let tf_ms = tf_secs * 1000;
    if tf_secs >= 604_800 {
        MONDAY_ANCHOR_MS + (ms - MONDAY_ANCHOR_MS).div_euclid(tf_ms) * tf_ms
    } else {
        ms.div_euclid(tf_ms) * tf_ms
    }
}

/// Derived bars of a pilot series in `[from_ms, to_ms)`, oldest
/// first. Buckets with no 15m bars at all are omitted.
pub fn derived_bars(
    h: &History,
    pilot: &Pilot,
    tf_secs: i64,
    from_ms: i64,
    to_ms: i64,
    now_ms: i64,
) -> Vec<DerivedBar> {
    let tf_ms = tf_secs * 1000;
    let expected = (tf_ms / BAR_MS) as usize;
    let start = bucket_start(from_ms, tf_secs);
    let native = bars_15m(h, pilot, start, to_ms);
    let mut out: Vec<DerivedBar> = Vec::new();
    for (b, is_final) in native {
        let bucket = bucket_start(b.start_ms, tf_secs);
        match out.last_mut() {
            Some(d) if d.bar.start_ms == bucket => {
                d.bar.high = d.bar.high.max(b.high);
                d.bar.low = d.bar.low.min(b.low);
                d.bar.close = b.close;
                d.bar.volume += b.volume;
                d.bar.quote_volume = match (d.bar.quote_volume, b.quote_volume) {
                    (Some(a), Some(q)) => Some(a + q),
                    _ => None,
                };
                d.bar.trades = match (d.bar.trades, b.trades) {
                    (Some(a), Some(t)) => Some(a + t),
                    _ => None,
                };
                d.present += 1;
                d.is_final = d.is_final && is_final;
            }
            _ => out.push(DerivedBar {
                bar: Bar15 { start_ms: bucket, ..b },
                is_final,
                present: 1,
                expected,
            }),
        }
    }
    for d in &mut out {
        d.is_final = d.is_final && d.present == d.expected && d.bar.start_ms + tf_ms <= now_ms;
    }
    out.retain(|d| d.bar.start_ms >= from_ms - tf_ms && d.bar.start_ms < to_ms);
    out
}

fn db_err(e: rusqlite::Error) -> Error {
    Error::Bad(format!("history database: {e}"))
}

/// Registers the derived series (1h/4h/1d/1w/2w) of a pilot in
/// `od_series` with their definition and input, copying source,
/// terms, licence and quote currency from the native series.
/// Idempotent; the native series must already be registered.
pub(crate) fn register_derived(conn: &Connection, pilot: &Pilot, now_ms: i64) -> Result<()> {
    type NativeIds = (i64, Option<i64>, i64, i64, Option<i64>);
    let native: Option<NativeIds> = conn
        .query_row(
            "SELECT id, subject_id, dataset_id, source_id, terms_id
             FROM od_series WHERE code = ?1",
            params![pilot.code],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .ok();
    let Some((native_id, subject_id, dataset_id, source_id, terms_id)) = native else {
        return Ok(());
    };
    let now = crate::crypto15::iso_ms(now_ms);
    for (tf_secs, freq, freq_code, label) in DERIVED {
        let code = format!("{}:{}", pilot.code.trim_end_matches(":15m"), freq);
        let name = format!(
            "Bitcoin / {} ({}, {})",
            if pilot.quote_currency == "USD" {
                "US dollar"
            } else {
                "Tether"
            },
            pilot.venue_name,
            label
        );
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
                 ?4, ?5, ?6, ?7, 1, ?8, ?9, 'UTC', 'BTC', ?10, 0, 'none',
                 ?11, 1, ?12, 1, 1, 0, 0, ?13,
                 (SELECT id FROM od_retention_policy WHERE code = 'crypto_15m_long'),
                 'active', ?14, ?15, ?15)
             ON CONFLICT(code) DO UPDATE SET name = excluded.name,
                 status = 'active', updated_at = excluded.updated_at",
            params![
                code,
                name,
                subject_id,
                dataset_id,
                source_id,
                terms_id,
                format!("{}:{}", pilot.external_code, freq),
                freq_code,
                tf_secs,
                pilot.quote_currency,
                pilot.licence_class,
                pilot.store_allowed,
                pilot.attribution,
                format!(
                    "Derivada de las velas nativas de 15 min de {} ({}); alineada en UTC, solo final si el cubo está completo y cerrado.",
                    pilot.external_code, pilot.quote_currency
                ),
                now
            ],
        )
        .map_err(db_err)?;
        let series_id: i64 = conn
            .query_row("SELECT id FROM od_series WHERE code = ?1", params![code], |r| r.get(0))
            .map_err(db_err)?;
        conn.execute(
            "INSERT INTO od_derived_definition (output_series_id, formula, method,
                 calendar_rule, min_coverage, version, notes)
             VALUES (?1, ?2, 'resample_bars', ?3, 1.0, 1, ?4)
             ON CONFLICT(output_series_id) DO UPDATE SET
                 formula = excluded.formula, calendar_rule = excluded.calendar_rule",
            params![
                series_id,
                format!("OHLCV {label} desde velas 15m: open=primera, high=máx, low=mín, close=última, volume=suma"),
                if *tf_secs >= 604_800 {
                    "Semana desde lunes 00:00 UTC; 2 semanas con ancla 1970-01-05 UTC"
                } else {
                    "Cubo alineado a la rejilla UTC del timeframe"
                },
                "Solo final con el cubo completo y cerrado; huecos = incompleta."
            ],
        )
        .map_err(db_err)?;
        let definition_id: i64 = conn
            .query_row(
                "SELECT id FROM od_derived_definition WHERE output_series_id = ?1",
                params![series_id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        conn.execute(
            "INSERT OR IGNORE INTO od_derived_input (derived_definition_id, input_series_id, role)
             VALUES (?1, ?2, 'native_15m')",
            params![definition_id, native_id],
        )
        .map_err(db_err)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto15::{COINBASE_BTC_USD, Fetched, sync_pilot};

    const T0: i64 = 1_767_139_200_000; // 2025-12-31? grid-aligned

    fn bar(start_ms: i64, close: f64) -> Bar15 {
        Bar15 {
            start_ms,
            open: close,
            high: close + 1.0,
            low: close - 1.0,
            close,
            volume: 1.0,
            quote_volume: None,
            trades: None,
        }
    }

    #[test]
    fn hourly_aggregation_completeness_and_weekly_anchor() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        let pilot = Pilot {
            window_bars: 96,
            floor_ms: T0 - 86_400_000,
            ..COINBASE_BTC_USD
        };
        // One full hour (4 bars) then an hour missing one bar.
        let bars: Vec<Bar15> = [0, 1, 2, 3, 4, 5, 7]
            .iter()
            .map(|i| bar(T0 + i * BAR_MS, 100.0 + *i as f64))
            .collect();
        let now = T0 + 8 * BAR_MS;
        let mut fake = |start: i64, end: i64| {
            Ok(Fetched {
                bars: bars
                    .iter()
                    .filter(|b| b.start_ms >= start && b.start_ms < end)
                    .cloned()
                    .collect(),
                covered_start_ms: start,
            })
        };
        sync_pilot(&mut h, &pilot, 100, &mut fake, &mut || now).unwrap();
        let hourly = derived_bars(&h, &pilot, 3_600, T0, T0 + 8 * BAR_MS, now);
        assert_eq!(hourly.len(), 2);
        assert!(hourly[0].is_final && hourly[0].present == 4);
        assert_eq!(hourly[0].bar.open, 100.0);
        assert_eq!(hourly[0].bar.close, 103.0);
        assert_eq!(hourly[0].bar.volume, 4.0);
        assert!(!hourly[1].is_final && hourly[1].present == 3);
        // Weekly buckets start Monday 00:00 UTC.
        let monday = bucket_start(T0, 604_800);
        assert_eq!(crate::history::today_utc(monday), "2025-12-29");
        assert_eq!(
            bucket_start(monday, 1_209_600) % (14 * 86_400_000),
            MONDAY_ANCHOR_MS % (14 * 86_400_000)
        );
        // Derived series register with provenance.
        register_derived(h.conn(), &pilot, now).unwrap();
        let n: i64 = h
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM od_series WHERE is_derived = 1 AND currency = 'USD'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 5);
    }
}
