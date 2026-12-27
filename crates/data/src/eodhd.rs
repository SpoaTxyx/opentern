//! EODHD Free: European stocks and ETFs, end-of-day bars only.
//!
//! Terms and limits checked against the official EODHD pages on
//! 2026-12-27: the Free plan gives 20 API calls/day (reset at
//! midnight GMT) and one year of end-of-day history for every
//! ticker, Madrid (`.MC`) included; the demo token only covers a
//! few sample tickers and is never used here. A non-professional
//! user may store, manipulate and analyse the data for private,
//! non-commercial purposes and keep it after cancelling, but may
//! not sell, retransmit, redistribute or display it to others.
//! Everything stored here is therefore `personal_only`, with
//! export and redistribution off. A persistent daily ledger in
//! `history.db` stops at 20 calls so the app never burns past
//! the free budget; the key is never checked on its own.
//!
//! Symbols live under an `EOD:` prefix with the EODHD ticker
//! (`EOD:SAN.MC`) so provenance and licence never mix with Yahoo
//! bars for the same listing. The IBEX 35 itself is a licensed
//! index with no clean free feed (BME has no free API), so the
//! shortcuts are IBEX 35 ETFs, always labelled ETF, never the
//! official index. Prices are adjusted for splits and dividends
//! (the `adjusted_close` factor applied to the whole bar).

use std::time::Duration;

use opentern_core::{AssetKind, Bar, Symbol, Timeframe, Unit};
use rusqlite::params;
use serde_json::Value;

use crate::history::History;
use crate::provider::{self, Error, Live, Provider, Result as ProviderResult, Shared, now_ms};

pub const SOURCE_ID: &str = "eodhd";
pub const DAILY_CALL_LIMIT: u32 = 20;
const CALL_META_KEY: &str = "eodhd_calls_utc";
const API: &str = "https://eodhd.com/api";
/// Free history depth: never ask for more than about a year, so
/// a request cannot fail (or waste a call) on depth alone.
const FREE_HISTORY_DAYS: i64 = 370;

/// European exchanges this cut accepts: (EODHD code, currency,
/// timezone). Codes from EODHD's supported-exchanges list
/// (checked 2026-12-27); anything else is filtered out of search
/// and refused as a typed symbol, so a same-code listing outside
/// Europe can never slip in.
pub const EUROPE_EXCHANGES: &[(&str, &str, &str)] = &[
    ("MC", "EUR", "Europe/Madrid"),
    ("XETRA", "EUR", "Europe/Berlin"),
    ("F", "EUR", "Europe/Berlin"),
    ("STU", "EUR", "Europe/Berlin"),
    ("MU", "EUR", "Europe/Berlin"),
    ("HA", "EUR", "Europe/Berlin"),
    ("DU", "EUR", "Europe/Berlin"),
    ("VI", "EUR", "Europe/Vienna"),
    ("PA", "EUR", "Europe/Paris"),
    ("BR", "EUR", "Europe/Brussels"),
    ("LS", "EUR", "Europe/Lisbon"),
    ("AS", "EUR", "Europe/Amsterdam"),
    ("SW", "CHF", "Europe/Zurich"),
    ("LSE", "GBP", "Europe/London"),
    ("IR", "EUR", "Europe/Dublin"),
    ("CO", "DKK", "Europe/Copenhagen"),
    ("ST", "SEK", "Europe/Stockholm"),
    ("OL", "NOK", "Europe/Oslo"),
    ("HE", "EUR", "Europe/Helsinki"),
    ("PR", "CZK", "Europe/Prague"),
    ("BUD", "HUF", "Europe/Budapest"),
    ("WAR", "PLN", "Europe/Warsaw"),
    ("AT", "EUR", "Europe/Athens"),
    ("RO", "RON", "Europe/Bucharest"),
    ("ZSE", "EUR", "Europe/Zagreb"),
];

fn exchange_info(code: &str) -> Option<(&'static str, &'static str)> {
    EUROPE_EXCHANGES
        .iter()
        .find(|(c, _, _)| *c == code)
        .map(|(_, cur, tz)| (*cur, *tz))
}

/// Shortcuts of this cut: (EODHD ticker, name). The IBEX 35
/// entries are ETFs tracking it, never the official index.
pub const SHORTCUTS: &[(&str, &str)] = &[
    (
        "AMIBX.MC",
        "Amundi Ibex 35 UCITS ETF Acc (ETF tracking the IBEX 35; not the official index)",
    ),
    (
        "BBVAI.MC",
        "Accion IBEX 35 Cotizado Armonizado FI (ETF tracking the IBEX 35; not the official index)",
    ),
    (
        "LYXIB.MC",
        "Lyxor UCITS Ibex35 (DR) D-EUR (ETF tracking the IBEX 35; not the official index)",
    ),
    ("SAN.MC", "Banco Santander (Madrid)"),
    ("IBE.MC", "Iberdrola (Madrid)"),
    ("CABK.MC", "CaixaBank (Madrid)"),
];

pub fn shortcut_symbol(ticker: &str) -> Symbol {
    let mut sym = Symbol::bare(&format!("EOD:{ticker}"));
    sym.description = shortcut_description(ticker).unwrap_or_default();
    sym.kind = if shortcut_description(ticker).is_some_and(|d| d.contains("ETF")) {
        AssetKind::Fund
    } else {
        AssetKind::Stock
    };
    let ex = ticker.rsplit('.').next().unwrap_or_default();
    let (cur, tz) = exchange_info(ex).unwrap_or(("EUR", "Europe/Madrid"));
    sym.currency = cur.into();
    sym.timezone = tz.into();
    sym
}

pub fn shortcut_description(ticker: &str) -> Option<String> {
    SHORTCUTS
        .iter()
        .find(|(t, _)| *t == ticker)
        .map(|(_, name)| name.to_string())
}

/// A typed `EOD:` ticker is usable only as `CODE.EXCHANGE` with
/// a European exchange from the list above.
pub fn valid_ticker(ticker: &str) -> bool {
    let Some((code, ex)) = ticker.rsplit_once('.') else {
        return false;
    };
    !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        && exchange_info(ex).is_some()
}

/// One Search API hit that passed the Europe stock/ETF filter.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Full EODHD ticker, e.g. `SAN.MC`.
    pub ticker: String,
    pub name: String,
    pub exchange: String,
    pub country: String,
    pub currency: String,
    pub kind: String,
}

impl Found {
    pub fn symbol(&self) -> Symbol {
        let mut sym = Symbol::bare(&format!("EOD:{}", self.ticker));
        sym.description = shortcut_description(&self.ticker).unwrap_or_else(|| {
            if self.is_etf() {
                format!("{} (ETF)", self.name)
            } else {
                self.name.clone()
            }
        });
        sym.kind = if self.is_etf() {
            AssetKind::Fund
        } else {
            AssetKind::Stock
        };
        let (cur, tz) = exchange_info(&self.exchange).unwrap_or(("EUR", "Europe/Madrid"));
        sym.currency = if self.currency.is_empty() {
            cur.into()
        } else {
            self.currency.clone()
        };
        sym.timezone = tz.into();
        sym
    }
    pub fn is_etf(&self) -> bool {
        self.kind.eq_ignore_ascii_case("ETF")
    }
}

fn accepted_type(kind: &str) -> bool {
    matches!(
        kind,
        "Common Stock" | "ETF" | "Preferred Stock" | "REIT" | "Closed-end Fund"
    )
}

/// Parses a Search API response, keeping only European
/// stocks/ETFs. Madrid listings sort first. Pure: fixture-tested.
pub fn parse_search(v: &Value) -> Result<Vec<Found>, String> {
    let rows = v
        .as_array()
        .ok_or("EODHD search returned no list. Check the key in Settings → Data providers.")?;
    let mut out: Vec<Found> = Vec::new();
    for row in rows {
        let get = |k: &str| {
            row.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let code = get("Code").to_uppercase();
        let exchange = get("Exchange").to_uppercase();
        let found = Found {
            ticker: format!("{code}.{exchange}"),
            name: get("Name"),
            exchange,
            country: get("Country"),
            currency: get("Currency").to_uppercase(),
            kind: get("Type"),
        };
        if code.is_empty()
            || exchange_info(&found.exchange).is_none()
            || !accepted_type(&found.kind)
            || out.iter().any(|f| f.ticker == found.ticker)
        {
            continue;
        }
        out.push(found);
    }
    out.sort_by_key(|f| (f.exchange != "MC", f.ticker.clone()));
    Ok(out)
}

/// Parses an EOD response into ascending daily bars. The bar
/// time is the trading date at 00:00 UTC, matching how other
/// daily sources in the app stamp daily bars. OHLC are scaled by
/// `adjusted_close / close` (splits and dividends); volume is
/// EODHD's split-adjusted volume. Pure: fixture-tested.
pub fn parse_eod(v: &Value) -> Result<Vec<Bar>, String> {
    let rows = v
        .as_array()
        .ok_or("EODHD returned no end-of-day list for this symbol.")?;
    let num = |row: &Value, k: &str| -> Option<f64> {
        row.get(k)
            .and_then(|x| x.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| x.as_f64()))
            .filter(|x| x.is_finite())
    };
    let mut bars = Vec::new();
    for row in rows {
        let date = row.get("date").and_then(Value::as_str).unwrap_or_default();
        let Some(t) = date_ms(&date[..date.len().min(10)]) else {
            continue;
        };
        let (Some(o), Some(h), Some(l), Some(c)) =
            (num(row, "open"), num(row, "high"), num(row, "low"), num(row, "close"))
        else {
            continue;
        };
        if o <= 0.0 || h <= 0.0 || l <= 0.0 || c <= 0.0 {
            continue;
        }
        let factor = num(row, "adjusted_close")
            .filter(|a| *a > 0.0)
            .map(|a| a / c)
            .unwrap_or(1.0);
        let (o, h, l, c) = (o * factor, h * factor, l * factor, c * factor);
        bars.push(Bar {
            time: t,
            open: o,
            high: h.max(o).max(c),
            low: l.min(o).min(c),
            close: c,
            volume: num(row, "volume").unwrap_or(0.0).max(0.0),
            quote_volume: None,
        });
    }
    bars.sort_by_key(|b| b.time);
    bars.dedup_by_key(|b| b.time);
    if bars.is_empty() {
        return Err("EODHD returned no usable daily bars for this symbol.".into());
    }
    Ok(bars)
}

/// `YYYY-MM-DD` → ms at 00:00 UTC, or None.
fn date_ms(date: &str) -> Option<i64> {
    let mut it = date.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400_000)
}

fn today_utc(now: i64) -> String {
    crate::history::today_utc(now)
}

fn iso_utc(now: i64) -> String {
    let secs = now.div_euclid(1000).rem_euclid(86_400);
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        today_utc(now),
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Calls spent today (UTC/GMT) according to the local ledger.
pub fn calls_used_today() -> u32 {
    let Ok(h) = History::open() else { return 0 };
    calls_used_in(&h, now_ms())
}

fn calls_used_in(h: &History, now: i64) -> u32 {
    let Some(raw) = h.meta_get(CALL_META_KEY) else {
        return 0;
    };
    let mut it = raw.split(':');
    let (Some(day), Some(n)) = (it.next(), it.next()) else {
        return 0;
    };
    if day != today_utc(now) {
        return 0;
    }
    n.parse().unwrap_or(0)
}

/// Reserves one call before a billable request. Fails closed at
/// the Free daily limit; the reservation is kept even if the
/// request then fails, because EODHD may still have counted it.
fn reserve_call() -> Result<u32, String> {
    let mut h = History::open().map_err(|e| e.to_string())?;
    reserve_call_in(&mut h, now_ms())
}

fn reserve_call_in(h: &mut History, now: i64) -> Result<u32, String> {
    let used = calls_used_in(h, now);
    if used >= DAILY_CALL_LIMIT {
        return Err(
            "EODHD daily call limit reached (20/day on Free, resets at midnight GMT). Stored daily bars remain available offline."
                .into(),
        );
    }
    let next = used + 1;
    h.meta_set(CALL_META_KEY, &format!("{}:{next}", today_utc(now)));
    Ok(next)
}

fn record(ok: bool, error: Option<&str>) {
    if let Ok(mut h) = History::open() {
        h.record_sync(SOURCE_ID, ok, error);
    }
}

fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn get(path: &str, key: &str) -> Result<Value, String> {
    // EODHD takes the token as a query parameter; the URL is
    // never logged or put in an error message here.
    let url = format!("{API}{path}api_token={}&fmt=json", enc(key));
    provider::get_json(&Shared, &url).map_err(|e| e.to_string())
}

/// Explicit European symbol search (1 call). Called only when
/// the user asks for it, never per keystroke: Free allows only
/// 20 calls a day for search and charts together.
pub fn search_europe(key: &str, query: &str) -> Result<Vec<Found>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Type a ticker or company name to search EODHD.".into());
    }
    reserve_call()?;
    let result = get(&format!("/search/{}?limit=50&", enc(q)), key).and_then(|v| parse_search(&v));
    match &result {
        Ok(_) => record(true, None),
        Err(e) => record(false, Some(e)),
    }
    result
}

/// Fetches the free year of daily bars for one ticker (1 call),
/// stores them in `history.db`/`od_bar` as personal-only and
/// returns them ascending.
fn fetch_daily(key: &str, ticker: &str) -> Result<Vec<Bar>, String> {
    if !valid_ticker(ticker) {
        return Err(format!(
            "{ticker} is not a European EODHD ticker like SAN.MC or SAP.XETRA; this cut only loads European listings."
        ));
    }
    reserve_call()?;
    let from = today_utc(now_ms() - FREE_HISTORY_DAYS * 86_400_000);
    let result = get(&format!("/eod/{}?period=d&order=a&from={from}&", enc(ticker)), key).and_then(|v| parse_eod(&v));
    match &result {
        Ok(bars) => {
            store_bars(ticker, bars);
            record(true, None);
        }
        Err(e) => record(false, Some(e)),
    }
    result
}

/// Registers the EODHD source/terms/dataset/series rows and
/// upserts daily bars into `od_bar`, personal-only, no export,
/// no redistribution. Best-effort: the chart cache (`bars.db`)
/// is filled by the hub regardless; this is the
/// licence/provenance record and the offline fallback.
fn store_bars(ticker: &str, bars: &[Bar]) {
    let Ok(mut h) = History::open() else { return };
    let _ = store_bars_in(&mut h, ticker, bars, now_ms());
}

fn store_bars_in(h: &mut History, ticker: &str, bars: &[Bar], now: i64) -> Result<(), String> {
    let ex = ticker.rsplit('.').next().unwrap_or_default();
    let (currency, tz) = exchange_info(ex).unwrap_or(("EUR", "Europe/Madrid"));
    let tx = h.conn_mut().transaction().map_err(|e| e.to_string())?;
    let stamp = iso_utc(now);
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('eodhd', 'EODHD Free', 'EODHD', 'api_free_key',
             'https://eodhd.com', 'api_key_personal', 1, 'free', 'active',
             NULL, 'eodhd', 'eodhd',
             'Acciones y ETF de Europa, velas diarias EOD:<codigo>.<bolsa> (p. ej. EOD:SAN.MC); clave gratuita solo en el llavero. El IBEX 35 va via ETF etiquetados, no es el indice oficial.',
             '2026-12-27T00:00:00Z', '2026-12-27T00:00:00Z');",
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'EODHD personal use (comprobado 2026-12-27)',
                'https://eodhd.com/financial-apis/terms-conditions',
                NULL, '2026-12-27T00:00:00Z', 'personal_only', 1, 1, 1, 1, 0, 0, 0, NULL,
                'EODHD, uso personal no comercial.',
                'solo_base_local_personal',
                'Usuario no profesional: almacenar, manipular y analizar en privado permitido, tambien tras cancelar; prohibido vender, retransmitir, redistribuir o mostrar a terceros. Free: 20 llamadas/dia (reinicio medianoche GMT) y 1 ano de EOD por ticker, Madrid .MC incluido; el token demo es solo para unos pocos tickers de prueba.'
         FROM od_source WHERE code = 'eodhd'",
        [],
    )
    .map_err(|e| e.to_string())?;
    let source_id: i64 = tx
        .query_row("SELECT id FROM od_source WHERE code = 'eodhd'", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let terms_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM od_source_terms WHERE source_id = ?1 ORDER BY checked_at DESC, id DESC LIMIT 1",
            params![source_id],
            |r| r.get(0),
        )
        .ok();
    tx.execute(
        "INSERT OR IGNORE INTO od_dataset
            (source_id, code, name, description, geography, rate_limit_note, status)
         VALUES (?1, 'eodhd_europe_daily', 'EODHD Europe daily bars',
                 'Velas diarias OHLCV fin de dia de acciones y ETF de Europa (ajuste por splits y dividendos via adjusted_close). Uso personal; sin exportar ni redistribuir.',
                 'Europe', '20 llamadas/dia en Free (medianoche GMT); 1 ano de historico por ticker.', 'active')",
        params![source_id],
    )
    .map_err(|e| e.to_string())?;
    let dataset_id: Option<i64> = tx
        .query_row("SELECT id FROM od_dataset WHERE code = 'eodhd_europe_daily'", [], |r| {
            r.get(0)
        })
        .ok();
    tx.execute(
        "INSERT OR IGNORE INTO od_metric (code, name, default_unit, description)
         VALUES ('ohlcv_daily', 'Velas OHLCV diarias', NULL,
                 'Vela diaria: apertura, maximo, minimo, cierre y volumen.')",
        [],
    )
    .map_err(|e| e.to_string())?;
    let name = shortcut_description(ticker).unwrap_or_else(|| format!("{ticker} (European stock/ETF, daily)"));
    tx.execute(
        "INSERT INTO od_series
            (code, name, metric_id, dataset_id, source_id, terms_id, external_code,
             frequency_code, timeframe_seconds, calendar_timezone, unit, currency,
             adjustment_default, licence_class, personal_only, store_allowed,
             display_allowed, derived_allowed, export_allowed, redistribute_allowed,
             attribution_text, retention_policy_id, status, notes,
             created_at, updated_at)
         VALUES (?1, ?2,
                 (SELECT id FROM od_metric WHERE code = 'ohlcv_daily'),
                 ?3, ?4, ?5, ?6, 'daily', 86400, ?7, ?8, ?8,
                 'other', 'personal_only', 1, 1, 1, 1, 0, 0,
                 'EODHD, uso personal no comercial.',
                 (SELECT id FROM od_retention_policy WHERE code = 'daily_long'),
                 'active',
                 'Serie diaria EOD: uso personal, sin exportar ni redistribuir. Semanal/mensual derivados en local.',
                 ?9, ?9)
         ON CONFLICT(code) DO UPDATE SET
            name = excluded.name, dataset_id = excluded.dataset_id,
            terms_id = excluded.terms_id, status = 'active',
            personal_only = 1, export_allowed = 0, redistribute_allowed = 0,
            updated_at = excluded.updated_at",
        params![
            format!("EOD:{ticker}"),
            name,
            dataset_id,
            source_id,
            terms_id,
            ticker,
            tz,
            currency,
            stamp
        ],
    )
    .map_err(|e| e.to_string())?;
    let series_id: i64 = tx
        .query_row(
            "SELECT id FROM od_series WHERE source_id = ?1 AND external_code = ?2",
            params![source_id, ticker],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO od_ingestion_run
            (source_id, dataset_id, series_id, adapter_name, terms_id,
             started_at, finished_at, status, rows_seen)
         VALUES (?1, ?2, ?3, 'eodhd', ?4, ?5, ?5, 'ok', ?6)",
        params![source_id, dataset_id, series_id, terms_id, stamp, bars.len() as i64],
    )
    .map_err(|e| e.to_string())?;
    let run_id = tx.last_insert_rowid();
    for b in bars {
        tx.execute(
            "INSERT INTO od_bar
                (series_id, timeframe_seconds, bar_start, bar_end, open, high, low, close,
                 volume, source_time_ms, is_final, quality, retrieved_at, ingestion_run_id)
             VALUES (?1, 86400, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, 'official', ?10, ?11)
             ON CONFLICT(series_id, timeframe_seconds, bar_start) DO UPDATE SET
                open = excluded.open, high = excluded.high, low = excluded.low,
                close = excluded.close, volume = excluded.volume,
                retrieved_at = excluded.retrieved_at,
                ingestion_run_id = excluded.ingestion_run_id",
            params![
                series_id,
                iso_utc(b.time),
                iso_utc(b.time + 86_400_000),
                b.open,
                b.high,
                b.low,
                b.close,
                b.volume,
                b.time,
                stamp,
                run_id
            ],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

/// Daily bars already stored locally for a ticker (offline
/// fallback and quote peeks that must not spend calls).
pub fn stored_bars(ticker: &str) -> Vec<Bar> {
    let Ok(h) = History::open() else {
        return Vec::new();
    };
    stored_bars_in(&h, ticker)
}

fn stored_bars_in(h: &History, ticker: &str) -> Vec<Bar> {
    let Ok(mut stmt) = h.conn().prepare(
        "SELECT b.bar_start, b.open, b.high, b.low, b.close, COALESCE(b.volume, 0)
         FROM od_bar b
         JOIN od_series s ON s.id = b.series_id
         JOIN od_source src ON src.id = s.source_id
         WHERE src.code = 'eodhd' AND s.external_code = ?1
           AND b.timeframe_seconds = 86400
         ORDER BY b.bar_start",
    ) else {
        return Vec::new();
    };
    let rows = stmt.query_map(params![ticker], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, f64>(1)?,
            r.get::<_, f64>(2)?,
            r.get::<_, f64>(3)?,
            r.get::<_, f64>(4)?,
            r.get::<_, f64>(5)?,
        ))
    });
    let Ok(rows) = rows else { return Vec::new() };
    rows.flatten()
        .filter_map(|(start, o, h, l, c, v)| {
            Some(Bar {
                time: date_ms(start.get(..10)?)?,
                open: o,
                high: h,
                low: l,
                close: c,
                volume: v,
                quote_volume: None,
            })
        })
        .collect()
}

fn ticker_of(sym: &Symbol) -> String {
    sym.ticker().to_uppercase()
}

/// Daily-only provider. Weekly/monthly are derived locally by
/// the hub resampler from these daily bars.
pub struct Eodhd {
    key: String,
}

impl Eodhd {
    pub fn new(key: String) -> Self {
        Self { key }
    }

    fn daily(&self, sym: &Symbol) -> Result<Vec<Bar>, String> {
        let ticker = ticker_of(sym);
        match fetch_daily(&self.key, &ticker) {
            Ok(bars) => Ok(bars),
            Err(e) => {
                // Offline/quota fallback: stored bars beat an
                // empty chart, and the sync log carries the error.
                let stored = stored_bars(&ticker);
                if stored.is_empty() { Err(e) } else { Ok(stored) }
            }
        }
    }
}

impl Provider for Eodhd {
    fn natives(&self) -> Vec<Timeframe> {
        vec![Timeframe::new(1, Unit::Day)]
    }

    fn latest(&self, sym: &Symbol, tf: Timeframe, n: usize) -> ProviderResult<Vec<Bar>> {
        daily_only(tf)?;
        let bars = self.daily(sym).map_err(Error::Bad)?;
        Ok(tail(bars, n))
    }

    fn since(&self, sym: &Symbol, tf: Timeframe, start: i64) -> ProviderResult<Vec<Bar>> {
        daily_only(tf)?;
        let bars = self.daily(sym).map_err(Error::Bad)?;
        Ok(bars.into_iter().filter(|b| b.time >= start).collect())
    }

    fn before(&self, sym: &Symbol, tf: Timeframe, end: i64, n: usize) -> ProviderResult<Vec<Bar>> {
        daily_only(tf)?;
        // Free depth is one year and each ask costs a call:
        // paging further back only ever serves what is already
        // stored locally (it accumulates day by day), never a
        // fresh request for history Free cannot give.
        let stored = stored_bars(&ticker_of(sym));
        if !stored.is_empty() {
            return Ok(tail(stored.into_iter().filter(|b| b.time < end).collect(), n));
        }
        let bars = self.daily(sym).map_err(Error::Bad)?;
        Ok(tail(bars.into_iter().filter(|b| b.time < end).collect(), n))
    }

    fn stream(&self, sym: &Symbol, tf: Timeframe, sink: &mut dyn FnMut(Live) -> bool) -> ProviderResult<()> {
        daily_only(tf)?;
        // Emit the stored last bar first (no call), then refresh
        // at most every 6 hours: end-of-day data changes once a
        // day and Free allows only 20 calls for everything.
        let ticker = ticker_of(sym);
        if let Some(last) = stored_bars(&ticker).last().copied()
            && !sink(Live::Bar(last))
        {
            return Ok(());
        }
        loop {
            for _ in 0..43_200 {
                std::thread::sleep(Duration::from_millis(500));
                if !sink(Live::Idle) {
                    return Ok(());
                }
            }
            if let Ok(bars) = fetch_daily(&self.key, &ticker) {
                for b in bars {
                    if !sink(Live::Bar(b)) {
                        return Ok(());
                    }
                }
            }
        }
    }
}

/// The newest `n` of an ascending bar list, still ascending.
fn tail(bars: Vec<Bar>, n: usize) -> Vec<Bar> {
    let skip = bars.len().saturating_sub(n.max(1));
    bars.into_iter().skip(skip).collect()
}

fn daily_only(tf: Timeframe) -> ProviderResult<()> {
    if tf == Timeframe::new(1, Unit::Day) {
        Ok(())
    } else {
        Err(Error::Bad(
            "EODHD in OpenDesk loads end-of-day bars only; weekly and monthly are derived locally.".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn search_keeps_only_european_stocks_and_etfs_madrid_first() {
        let v = json!([
            {"Code":"SAP","Exchange":"XETRA","Name":"SAP SE","Type":"Common Stock","Country":"Germany","Currency":"EUR","ISIN":"DE0007164600"},
            {"Code":"SAN","Exchange":"MC","Name":"Banco Santander SA","Type":"Common Stock","Country":"Spain","Currency":"EUR","ISIN":"ES0113900J37"},
            {"Code":"AAPL","Exchange":"US","Name":"Apple Inc","Type":"Common Stock","Country":"USA","Currency":"USD"},
            {"Code":"AMIBX","Exchange":"MC","Name":"Amundi Ibex 35 UCITS ETF Acc","Type":"ETF","Country":"Spain","Currency":"EUR"},
            {"Code":"EURUSD","Exchange":"FOREX","Name":"Euro US Dollar","Type":"Currency","Country":"","Currency":"USD"},
            {"Code":"0P0001","Exchange":"MC","Name":"Some Pension Fund","Type":"FUND","Country":"Spain","Currency":"EUR"}
        ]);
        let found = parse_search(&v).unwrap();
        let tickers: Vec<&str> = found.iter().map(|f| f.ticker.as_str()).collect();
        assert_eq!(tickers, ["AMIBX.MC", "SAN.MC", "SAP.XETRA"]);
        assert!(found[0].is_etf());
        assert_eq!(found[0].symbol().id, "EOD:AMIBX.MC");
        assert_eq!(found[1].symbol().timezone, "Europe/Madrid");
        assert_eq!(found[2].symbol().currency, "EUR");
    }

    #[test]
    fn eod_parses_adjusted_ascending_and_dedupes() {
        let v = json!([
            {"date":"2026-12-23","open":10.0,"high":10.4,"low":9.9,"close":10.2,"adjusted_close":5.1,"volume":123456},
            {"date":"2026-12-22","open":9.8,"high":10.1,"low":9.7,"close":10.0,"adjusted_close":5.0,"volume":98765},
            {"date":"2026-12-23","open":10.0,"high":10.4,"low":9.9,"close":10.2,"adjusted_close":5.1,"volume":123456},
            {"date":"bad","open":1,"high":1,"low":1,"close":1,"adjusted_close":1,"volume":1}
        ]);
        let bars = parse_eod(&v).unwrap();
        assert_eq!(bars.len(), 2);
        assert!(bars[0].time < bars[1].time);
        // Split/dividend factor 0.5 applied to the whole bar.
        assert_eq!(bars[1].close, 5.1);
        assert_eq!(bars[1].open, 5.0);
        assert_eq!(bars[1].volume, 123_456.0);
    }

    #[test]
    fn ibex_shortcuts_are_etfs_not_the_official_index() {
        for (ticker, _) in SHORTCUTS {
            assert!(valid_ticker(ticker), "{ticker}");
            let d = shortcut_description(ticker).unwrap();
            if d.contains("IBEX 35") && !d.contains("Madrid") {
                assert!(d.contains("ETF"), "{d}");
                assert!(d.contains("not the official index"), "{d}");
            }
        }
        assert_eq!(shortcut_symbol("AMIBX.MC").id, "EOD:AMIBX.MC");
        assert_eq!(shortcut_symbol("AMIBX.MC").kind, AssetKind::Fund);
        assert_eq!(shortcut_symbol("SAN.MC").kind, AssetKind::Stock);
        assert!(!valid_ticker("AAPL.US"));
        assert!(!valid_ticker("SAN"));
        assert!(!valid_ticker("GSPC.INDX"));
        assert!(valid_ticker("SAP.XETRA"));
    }

    #[test]
    fn call_ledger_stops_at_free_limit_and_resets_next_day() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        let now = date_ms("2026-12-27").unwrap() + 12 * 3_600_000;
        for _ in 0..DAILY_CALL_LIMIT {
            reserve_call_in(&mut h, now).unwrap();
        }
        assert_eq!(calls_used_in(&h, now), DAILY_CALL_LIMIT);
        assert!(reserve_call_in(&mut h, now).is_err());
        let tomorrow = now + 86_400_000;
        assert_eq!(calls_used_in(&h, tomorrow), 0);
        assert_eq!(reserve_call_in(&mut h, tomorrow).unwrap(), 1);
    }

    #[test]
    fn stored_bars_are_personal_only_and_never_exportable() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        let bars = vec![Bar {
            time: date_ms("2026-12-23").unwrap(),
            open: 5.0,
            high: 5.2,
            low: 4.95,
            close: 5.1,
            volume: 123_456.0,
            quote_volume: None,
        }];
        store_bars_in(&mut h, "AMIBX.MC", &bars, date_ms("2026-12-27").unwrap()).unwrap();
        let stored = stored_bars_in(&h, "AMIBX.MC");
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].close, 5.1);
        let (personal, export, redistribute): (i64, i64, i64) = h
            .conn()
            .query_row(
                "SELECT personal_only, export_allowed, redistribute_allowed
                 FROM od_series WHERE code = 'EOD:AMIBX.MC'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((personal, export, redistribute), (1, 0, 0));
        let csv = h.export_csv().unwrap();
        assert!(!csv.contains("AMIBX"), "EODHD must never export: {csv}");
    }
}
