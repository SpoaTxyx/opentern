//! Twelve Data Basic: US stocks and ETFs, daily bars only.
//!
//! Terms checked against the official pages on 2026-12-26: the
//! Basic plan is internal use (one person, their own systems).
//! Data received may be kept locally for that internal use, but
//! showing it to third parties needs a higher plan and exporting
//! or downloading prices to another system is redistribution
//! (Enterprise+). Everything stored here is therefore
//! `personal_only`, with export and redistribution off, and the UI
//! labels it internal/personal use. Credits: 1 per `time_series`
//! symbol and 1 per `symbol_search` request; Basic allows
//! 8 credits/minute and 800/day (reset at midnight UTC). The
//! per-host pacing in `limits` keeps requests under 8/minute and
//! a persistent daily ledger in `history.db` stops at 800.
//!
//! Symbols live under a `TD:` prefix (`TD:SPY`) so provenance and
//! licence never mix with Yahoo/Alpaca bars for the same ticker.
//! SPY/QQQ/DIA/IWM and the global/regional shortcuts (VT, ACWI,
//! VXUS, EFA, EEM, VGK, EWJ, EWY, MCHI, INDA, EWZ, ILF) are
//! US-listed ETFs tracking indices, never the official indices
//! themselves, and are labelled as such everywhere. The global
//! shortcuts spend no credit until opened (search is local);
//! opening one is one daily `time_series` credit, like any TD:
//! symbol, in USD on the US listing — not a local-market price
//! in local currency, and no MSCI/FTSE index licence is claimed.

use std::time::Duration;

use opentern_core::{AssetKind, Bar, Symbol, Timeframe, Unit};
use rusqlite::params;
use serde_json::Value;

use crate::history::History;
use crate::provider::{self, Error, Live, Provider, Result as ProviderResult, Shared, now_ms};

pub const SOURCE_ID: &str = "twelvedata";
pub const DAILY_CREDIT_LIMIT: u32 = 800;
const CREDIT_META_KEY: &str = "twelvedata_credits_utc";
const API: &str = "https://api.twelvedata.com";

/// The index ETFs of this cut: (ticker, name, index it tracks).
/// Always labelled ETF, never the official index.
pub const INDEX_ETFS: &[(&str, &str, &str)] = &[
    ("SPY", "SPDR S&P 500 ETF Trust", "S&P 500"),
    ("QQQ", "Invesco QQQ Trust", "Nasdaq-100"),
    (
        "DIA",
        "SPDR Dow Jones Industrial Average ETF Trust",
        "Dow Jones Industrial Average",
    ),
    ("IWM", "iShares Russell 2000 ETF", "Russell 2000"),
    // Global / regional markets (piece 32): US-listed ETFs as the
    // honest free proxy for world and regional equity markets.
    // Same TD: daily bars, USD, personal_only; not official
    // MSCI/FTSE indices and not local listings.
    ("VT", "Vanguard Total World Stock ETF", "FTSE Global All Cap (world)"),
    ("ACWI", "iShares MSCI ACWI ETF", "MSCI ACWI (world)"),
    (
        "VXUS",
        "Vanguard Total International Stock ETF",
        "FTSE Global All Cap ex US (world ex-US)",
    ),
    ("EFA", "iShares MSCI EAFE ETF", "MSCI EAFE (developed ex-US)"),
    ("EEM", "iShares MSCI Emerging Markets ETF", "MSCI Emerging Markets"),
    ("VGK", "Vanguard FTSE Europe ETF", "FTSE Developed Europe (Europe)"),
    ("EWJ", "iShares MSCI Japan ETF", "MSCI Japan"),
    ("EWY", "iShares MSCI South Korea ETF", "MSCI South Korea"),
    ("MCHI", "iShares MSCI China ETF", "MSCI China"),
    ("INDA", "iShares MSCI India ETF", "MSCI India"),
    ("EWZ", "iShares MSCI Brazil ETF", "MSCI Brazil"),
    ("ILF", "iShares Latin America 40 ETF", "S&P Latin America 40"),
];

pub fn etf_symbol(ticker: &str) -> Symbol {
    let mut sym = Symbol::bare(&format!("TD:{ticker}"));
    sym.description = etf_description(ticker).unwrap_or_default();
    sym.kind = AssetKind::Fund;
    sym.currency = "USD".into();
    sym.timezone = "America/New_York".into();
    sym
}

/// Display name for a `TD:` symbol when it is one of the index
/// ETFs; the word ETF is always present.
pub fn etf_description(ticker: &str) -> Option<String> {
    INDEX_ETFS
        .iter()
        .find(|(t, _, _)| *t == ticker)
        .map(|(_, name, index)| format!("{name} (ETF tracking the {index}; not the official index)"))
}

/// One `symbol_search` hit that passed the US stock/ETF filter.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub ticker: String,
    pub name: String,
    pub exchange: String,
    pub mic: String,
    pub country: String,
    pub currency: String,
    pub kind: String,
}

impl Found {
    pub fn symbol(&self) -> Symbol {
        let mut sym = Symbol::bare(&format!("TD:{}", self.ticker));
        sym.description = if self.is_etf() {
            etf_description(&self.ticker).unwrap_or_else(|| format!("{} (ETF)", self.name))
        } else {
            self.name.clone()
        };
        sym.kind = if self.is_etf() {
            AssetKind::Fund
        } else {
            AssetKind::Stock
        };
        sym.currency = "USD".into();
        sym.timezone = "America/New_York".into();
        sym
    }
    pub fn is_etf(&self) -> bool {
        self.kind.eq_ignore_ascii_case("ETF")
    }
}

/// Instrument types this cut accepts. Everything else (forex,
/// crypto, bonds, warrants, …) is filtered out even if the API
/// returns it.
fn accepted_type(kind: &str) -> bool {
    matches!(
        kind,
        "Common Stock"
            | "ETF"
            | "American Depositary Receipt"
            | "Depositary Receipt"
            | "Preferred Stock"
            | "REIT"
            | "Closed-end Fund"
            | "Exchange-Traded Note"
            | "Limited Partnership"
            | "Trust"
            | "Unit"
    )
}

fn api_error(v: &Value) -> Option<String> {
    if v.get("status").and_then(Value::as_str) == Some("error") {
        let msg = v.get("message").and_then(Value::as_str).unwrap_or("unknown error");
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(0);
        return Some(format!("Twelve Data error {code}: {msg}"));
    }
    None
}

/// Parses a `symbol_search` response, keeping only United States
/// stocks/ETFs in USD. Pure: fixture-tested without network.
pub fn parse_symbol_search(v: &Value) -> Result<Vec<Found>, String> {
    if let Some(e) = api_error(v) {
        return Err(e);
    }
    let data = v
        .get("data")
        .and_then(Value::as_array)
        .ok_or("Twelve Data symbol search returned no data list.")?;
    let mut out = Vec::new();
    for row in data {
        let get = |k: &str| {
            row.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let found = Found {
            ticker: get("symbol").to_uppercase(),
            name: get("instrument_name"),
            exchange: get("exchange"),
            mic: get("mic_code"),
            country: get("country"),
            currency: get("currency"),
            kind: get("instrument_type"),
        };
        if found.ticker.is_empty()
            || found.country != "United States"
            || found.currency != "USD"
            || !accepted_type(&found.kind)
        {
            continue;
        }
        if !out.iter().any(|f: &Found| f.ticker == found.ticker) {
            out.push(found);
        }
    }
    Ok(out)
}

/// Parses a daily `time_series` response into ascending bars.
/// Datetimes are exchange-local dates (`YYYY-MM-DD`); the bar time
/// is that date at 00:00 UTC, matching how other daily sources in
/// the app stamp daily bars. Prices are split-adjusted (the API
/// default, requested explicitly). Pure: fixture-tested.
pub fn parse_time_series(v: &Value) -> Result<Vec<Bar>, String> {
    if let Some(e) = api_error(v) {
        return Err(e);
    }
    let values = v
        .get("values")
        .and_then(Value::as_array)
        .ok_or("Twelve Data time series returned no values list.")?;
    let num = |row: &Value, k: &str| -> Option<f64> {
        row.get(k)
            .and_then(|x| x.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| x.as_f64()))
            .filter(|x| x.is_finite())
    };
    let mut bars = Vec::new();
    for row in values {
        let date = row.get("datetime").and_then(Value::as_str).unwrap_or_default();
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
        return Err("Twelve Data returned no usable daily bars for this symbol.".into());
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
    // Days from civil (Howard Hinnant's algorithm).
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

/// Credits spent today (UTC) according to the persistent ledger.
pub fn credits_used_today() -> u32 {
    let Ok(h) = History::open() else { return 0 };
    credits_used_in(&h, now_ms())
}

fn credits_used_in(h: &History, now: i64) -> u32 {
    let Some(raw) = h.meta_get(CREDIT_META_KEY) else {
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

/// Reserves one credit before a billable request. Fails closed at
/// the Basic daily limit so the app never burns past 800/day; the
/// reservation is kept even if the request then fails, because
/// the API may still have counted it.
fn reserve_credit() -> Result<u32, String> {
    let mut h = History::open().map_err(|e| e.to_string())?;
    reserve_credit_in(&mut h, now_ms())
}

fn reserve_credit_in(h: &mut History, now: i64) -> Result<u32, String> {
    let used = credits_used_in(h, now);
    if used >= DAILY_CREDIT_LIMIT {
        return Err(
            "Twelve Data daily credit limit reached (800/day on Basic, resets at midnight UTC). Stored daily bars remain available offline."
                .into(),
        );
    }
    let next = used + 1;
    h.meta_set(CREDIT_META_KEY, &format!("{}:{next}", today_utc(now)));
    Ok(next)
}

fn record(ok: bool, error: Option<&str>) {
    if let Ok(mut h) = History::open() {
        h.record_sync(SOURCE_ID, ok, error);
    }
}

fn get(key: &str, url: &str) -> Result<Value, String> {
    // Key in the Authorization header only: never in the URL, so
    // it cannot land in logs or error messages.
    let auth = format!("apikey {key}");
    provider::get_json_with(&Shared, url, &[("Authorization", &auth)]).map_err(|e| e.to_string())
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

/// Explicit US symbol search (1 credit). Called only when the user
/// asks for it, never per keystroke.
pub fn search_us(key: &str, query: &str) -> Result<Vec<Found>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Type a ticker or company name to search Twelve Data.".into());
    }
    reserve_credit()?;
    let url = format!("{API}/symbol_search?symbol={}&outputsize=120&show_plan=true", enc(q));
    let result = get(key, &url).and_then(|v| parse_symbol_search(&v));
    match &result {
        Ok(_) => record(true, None),
        Err(e) => record(false, Some(e)),
    }
    result
}

/// Fetches up to `outputsize` daily bars for one ticker (1 credit),
/// stores them in `history.db`/`od_bar` as personal-only and
/// returns them ascending. `end_date` pages backwards.
pub(crate) fn fetch_daily(
    key: &str,
    ticker: &str,
    outputsize: usize,
    end_date: Option<&str>,
) -> Result<Vec<Bar>, String> {
    reserve_credit()?;
    let mut url = format!(
        "{API}/time_series?symbol={}&interval=1day&outputsize={}&order=asc&adjust=splits&country=United%20States",
        enc(ticker),
        outputsize.clamp(1, 5000)
    );
    if let Some(end) = end_date {
        url.push_str(&format!("&end_date={}", enc(end)));
    }
    let result = get(key, &url).and_then(|v| {
        // Refuse anything that is not a US USD instrument, so a
        // same-ticker foreign listing can never slip in.
        let meta = v.get("meta").cloned().unwrap_or(Value::Null);
        let currency = meta.get("currency").and_then(Value::as_str).unwrap_or("");
        if !currency.is_empty() && currency != "USD" {
            return Err(format!(
                "Twelve Data returned {ticker} in {currency}, not USD; this cut only loads US listings."
            ));
        }
        parse_time_series(&v)
    });
    match &result {
        Ok(bars) => {
            store_bars(ticker, bars);
            record(true, None);
        }
        Err(e) => record(false, Some(e)),
    }
    result
}

/// Registers the Twelve Data source/terms/dataset/series rows and
/// upserts daily bars into `od_bar`, personal-only, no export, no
/// redistribution. Best-effort: the chart cache (`bars.db`) is
/// filled by the hub regardless; this is the licence/provenance
/// record and the offline fallback.
fn store_bars(ticker: &str, bars: &[Bar]) {
    let Ok(mut h) = History::open() else { return };
    let _ = store_bars_in(&mut h, ticker, bars, now_ms());
}

fn store_bars_in(h: &mut History, ticker: &str, bars: &[Bar], now: i64) -> Result<(), String> {
    let tx = h.conn_mut().transaction().map_err(|e| e.to_string())?;
    let stamp = iso_utc(now);
    tx.execute_batch(
        "INSERT OR IGNORE INTO od_source
            (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
             cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
             created_at, updated_at)
         VALUES
            ('twelvedata', 'Twelve Data Basic', 'Twelve Data', 'api_free_key',
             'https://twelvedata.com', 'api_key_personal', 1, 'free', 'active',
             NULL, 'twelvedata', 'twelvedata',
             'Acciones y ETF de EE. UU., velas diarias TD:<ticker>; clave gratuita solo en el llavero. SPY/QQQ/DIA/IWM son ETF, no indices oficiales.',
             '2026-12-26T00:00:00Z', '2026-12-26T00:00:00Z');",
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR IGNORE INTO od_source_terms
            (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
             personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
             redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
             retention_note, notes)
         SELECT id, 'Twelve Data Basic internal use (comprobado 2026-12-26)',
                'https://support.twelvedata.com/en/articles/18932660-how-you-can-use-the-data',
                NULL, '2026-12-26T00:00:00Z', 'personal_only', 1, 1, 1, 1, 0, 0, 0, NULL,
                'Twelve Data Basic, uso interno/personal.',
                'solo_base_local_personal',
                'Basic = uso interno de una persona y sus sistemas. Guardar en local para uso interno permitido; mostrar a terceros exige plan superior; exportar/descargar precios o enviarlos a otro sistema es redistribucion (Enterprise+). Creditos: 8/min y 800/dia UTC.'
         FROM od_source WHERE code = 'twelvedata'",
        [],
    )
    .map_err(|e| e.to_string())?;
    let source_id: i64 = tx
        .query_row("SELECT id FROM od_source WHERE code = 'twelvedata'", [], |r| r.get(0))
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
         VALUES (?1, 'twelvedata_us_daily', 'Twelve Data US daily bars',
                 'Velas diarias OHLCV de acciones y ETF de EE. UU. (time_series 1day, ajuste por splits, hasta 5000 por peticion). Uso interno/personal; sin exportar ni redistribuir.',
                 'United States', '8 creditos/min y 800/dia UTC en Basic.', 'active')",
        params![source_id],
    )
    .map_err(|e| e.to_string())?;
    let dataset_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM od_dataset WHERE code = 'twelvedata_us_daily'",
            [],
            |r| r.get(0),
        )
        .ok();
    tx.execute(
        "INSERT OR IGNORE INTO od_metric (code, name, default_unit, description)
         VALUES ('ohlcv_daily', 'Velas OHLCV diarias', NULL,
                 'Vela diaria: apertura, maximo, minimo, cierre y volumen.')",
        [],
    )
    .map_err(|e| e.to_string())?;
    let name = etf_description(ticker).unwrap_or_else(|| format!("{ticker} (US stock/ETF, daily)"));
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
                 ?3, ?4, ?5, ?6, 'daily', 86400, 'America/New_York', 'USD', 'USD',
                 'other', 'personal_only', 1, 1, 1, 1, 0, 0,
                 'Twelve Data Basic, uso interno/personal.',
                 (SELECT id FROM od_retention_policy WHERE code = 'daily_long'),
                 'active',
                 'Serie diaria TD: uso interno/personal, sin exportar ni redistribuir. Semanal/mensual derivados en local.',
                 ?7, ?7)
         ON CONFLICT(code) DO UPDATE SET
            name = excluded.name, dataset_id = excluded.dataset_id,
            terms_id = excluded.terms_id, status = 'active',
            personal_only = 1, export_allowed = 0, redistribute_allowed = 0,
            updated_at = excluded.updated_at",
        params![
            format!("TD:{ticker}"),
            name,
            dataset_id,
            source_id,
            terms_id,
            ticker,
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
         VALUES (?1, ?2, ?3, 'twelvedata', ?4, ?5, ?5, 'ok', ?6)",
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
/// fallback and quote peeks that must not spend credits).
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
         WHERE src.code = 'twelvedata' AND s.external_code = ?1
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

/// Last stored close for a ticker, without any network or credit.
pub fn stored_last_close(ticker: &str) -> Option<(i64, f64)> {
    stored_bars(ticker).last().map(|b| (b.time, b.close))
}

fn ticker_of(sym: &Symbol) -> String {
    sym.ticker().to_uppercase()
}

/// Daily-only provider. Weekly/monthly are derived locally by the
/// hub resampler from these daily bars.
pub struct TwelveData {
    key: String,
}

impl TwelveData {
    pub fn new(key: String) -> Self {
        Self { key }
    }

    fn daily(&self, sym: &Symbol, outputsize: usize, end: Option<i64>) -> Result<Vec<Bar>, String> {
        let ticker = ticker_of(sym);
        let end_date = end.map(today_utc);
        match fetch_daily(&self.key, &ticker, outputsize, end_date.as_deref()) {
            Ok(bars) => Ok(bars),
            Err(e) => {
                // Offline/quota fallback: stored bars beat an empty
                // chart, and the sync log already carries the error.
                let stored = stored_bars(&ticker);
                if stored.is_empty() { Err(e) } else { Ok(stored) }
            }
        }
    }
}

impl Provider for TwelveData {
    fn natives(&self) -> Vec<Timeframe> {
        vec![Timeframe::new(1, Unit::Day)]
    }

    fn latest(&self, sym: &Symbol, tf: Timeframe, n: usize) -> ProviderResult<Vec<Bar>> {
        daily_only(tf)?;
        self.daily(sym, n, None).map_err(Error::Bad)
    }

    fn since(&self, sym: &Symbol, tf: Timeframe, start: i64) -> ProviderResult<Vec<Bar>> {
        daily_only(tf)?;
        // One credit for the recent tail; the hub merges with cache.
        let bars = self.daily(sym, 5000, None).map_err(Error::Bad)?;
        Ok(bars.into_iter().filter(|b| b.time >= start).collect())
    }

    fn before(&self, sym: &Symbol, tf: Timeframe, end: i64, n: usize) -> ProviderResult<Vec<Bar>> {
        daily_only(tf)?;
        let bars = self.daily(sym, n, Some(end)).map_err(Error::Bad)?;
        Ok(bars.into_iter().filter(|b| b.time < end).collect())
    }

    fn stream(&self, sym: &Symbol, tf: Timeframe, sink: &mut dyn FnMut(Live) -> bool) -> ProviderResult<()> {
        daily_only(tf)?;
        // Emit the stored last bar first (no credit), then refresh
        // at most every 15 minutes: daily data does not need more
        // and the Basic budget is shared with search and charts.
        let ticker = ticker_of(sym);
        if let Some(last) = stored_bars(&ticker).last().copied()
            && !sink(Live::Bar(last))
        {
            return Ok(());
        }
        loop {
            for _ in 0..1800 {
                std::thread::sleep(Duration::from_millis(500));
                if !sink(Live::Idle) {
                    return Ok(());
                }
            }
            if let Ok(bars) = fetch_daily(&self.key, &ticker, 5, None) {
                for b in bars {
                    if !sink(Live::Bar(b)) {
                        return Ok(());
                    }
                }
            }
            // On error keep the stored bars on screen; retry next cycle.
        }
    }
}

fn daily_only(tf: Timeframe) -> ProviderResult<()> {
    if tf == Timeframe::new(1, Unit::Day) {
        Ok(())
    } else {
        Err(Error::Bad(
            "Twelve Data in OpenDesk loads daily bars only; weekly and monthly are derived locally.".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn search_keeps_only_us_stocks_and_etfs() {
        let v = json!({
            "data": [
                {"symbol":"SPY","instrument_name":"SPDR S&P 500 ETF Trust","exchange":"NYSE Arca","mic_code":"ARCX","exchange_timezone":"America/New_York","instrument_type":"ETF","country":"United States","currency":"USD"},
                {"symbol":"AAPL","instrument_name":"Apple Inc","exchange":"NASDAQ","mic_code":"XNAS","exchange_timezone":"America/New_York","instrument_type":"Common Stock","country":"United States","currency":"USD"},
                {"symbol":"SAP","instrument_name":"SAP SE","exchange":"XETRA","mic_code":"XETR","exchange_timezone":"Europe/Berlin","instrument_type":"Common Stock","country":"Germany","currency":"EUR"},
                {"symbol":"EUR/USD","instrument_name":"Euro US Dollar","exchange":"Physical Currency","mic_code":"","exchange_timezone":"UTC","instrument_type":"Physical Currency","country":"","currency":"USD"},
                {"symbol":"BTC/USD","instrument_name":"Bitcoin US Dollar","exchange":"Digital Currency","mic_code":"","exchange_timezone":"UTC","instrument_type":"Digital Currency","country":"","currency":"USD"}
            ],
            "status": "ok"
        });
        let found = parse_symbol_search(&v).unwrap();
        assert_eq!(found.len(), 2);
        assert!(found[0].is_etf());
        assert_eq!(found[0].symbol().id, "TD:SPY");
        assert_eq!(found[1].mic, "XNAS");
    }

    #[test]
    fn time_series_parses_ascending_and_dedupes() {
        let v = json!({
            "meta": {"symbol":"SPY","interval":"1day","currency":"USD","exchange_timezone":"America/New_York","exchange":"NYSE Arca","mic_code":"ARCX","type":"ETF"},
            "values": [
                {"datetime":"2026-12-23","open":"680.10","high":"682.00","low":"679.50","close":"681.25","volume":"1234567"},
                {"datetime":"2026-12-22","open":"675.00","high":"680.50","low":"674.00","close":"680.10","volume":"987654"},
                {"datetime":"2026-12-23","open":"680.10","high":"682.00","low":"679.50","close":"681.25","volume":"1234567"},
                {"datetime":"bad","open":"1","high":"1","low":"1","close":"1"}
            ],
            "status": "ok"
        });
        let bars = parse_time_series(&v).unwrap();
        assert_eq!(bars.len(), 2);
        assert!(bars[0].time < bars[1].time);
        assert_eq!(bars[1].close, 681.25);
        assert_eq!(bars[1].volume, 1_234_567.0);
    }

    #[test]
    fn api_errors_are_reported() {
        let v = json!({"code":429,"message":"API credits limit reached","status":"error"});
        assert!(parse_time_series(&v).unwrap_err().contains("429"));
        assert!(parse_symbol_search(&v).is_err());
    }

    #[test]
    fn index_etfs_are_labelled_etf_not_index() {
        for (ticker, _, _) in INDEX_ETFS {
            let d = etf_description(ticker).unwrap();
            assert!(d.contains("ETF"), "{d}");
            assert!(d.contains("not the official index"), "{d}");
        }
        assert_eq!(etf_symbol("QQQ").id, "TD:QQQ");
        // Global/regional shortcuts: unique tickers, all present.
        let mut tickers: Vec<&str> = INDEX_ETFS.iter().map(|(t, _, _)| *t).collect();
        tickers.sort_unstable();
        tickers.dedup();
        assert_eq!(tickers.len(), INDEX_ETFS.len());
        for t in ["VT", "ACWI", "VXUS", "EFA", "EEM", "VGK", "EWJ", "MCHI"] {
            assert!(etf_description(t).is_some(), "{t}");
            assert_eq!(etf_symbol(t).id, format!("TD:{t}"));
        }
    }

    #[test]
    fn credit_ledger_stops_at_daily_limit_and_resets_next_day() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        let now = date_ms("2026-12-26").unwrap() + 12 * 3_600_000;
        for _ in 0..DAILY_CREDIT_LIMIT {
            reserve_credit_in(&mut h, now).unwrap();
        }
        assert_eq!(credits_used_in(&h, now), DAILY_CREDIT_LIMIT);
        assert!(reserve_credit_in(&mut h, now).is_err());
        let tomorrow = now + 86_400_000;
        assert_eq!(credits_used_in(&h, tomorrow), 0);
        assert_eq!(reserve_credit_in(&mut h, tomorrow).unwrap(), 1);
    }

    #[test]
    fn stored_bars_are_personal_only_and_never_exportable() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        let bars = vec![Bar {
            time: date_ms("2026-12-23").unwrap(),
            open: 680.10,
            high: 682.00,
            low: 679.50,
            close: 681.25,
            volume: 1_234_567.0,
            quote_volume: None,
        }];
        store_bars_in(&mut h, "SPY", &bars, date_ms("2026-12-26").unwrap()).unwrap();
        let stored = stored_bars_in(&h, "SPY");
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].close, 681.25);
        let (personal, export, redistribute): (i64, i64, i64) = h
            .conn()
            .query_row(
                "SELECT personal_only, export_allowed, redistribute_allowed
                 FROM od_series WHERE code = 'TD:SPY'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((personal, export, redistribute), (1, 0, 0));
        let csv = h.export_csv().unwrap();
        assert!(!csv.contains("SPY"), "Twelve Data must never export: {csv}");
    }
}
