//! The external watcher: mobile alerts while the computer is off.
//!
//! OpenDesk syncs only the minimal rule for each mobile alert that a
//! public source can watch without the user's keys (Binance/Coinbase
//! spot, ECB/Eurostat, Coin Metrics Community, and scheduled macro
//! events, whose public title, source and instants are all the
//! watcher needs) to the user's own
//! Cloudflare Worker (`watcher/` in the project), and gives it a sign
//! of life every minute while this computer is awake. While the sign
//! of life arrives the watcher stays quiet; after about three minutes
//! without one it takes over, and when the computer returns it hands
//! back what fired so nothing is announced twice.
//!
//! What leaves this computer: the rule (asset or series, condition,
//! level, timing, priority), the ntfy channel the watcher must send
//! to, for series the last public reading as a starting point, and
//! for a scheduled event its public title, source, timezone and the
//! next occurrence instants with the notice offset. A FRED calendar
//! release syncs only the dates already downloaded here; the FRED
//! key itself never leaves, and a reschedule while the computer is
//! off is only seen when it returns.
//! Never portfolio, balances, addresses, provider keys, position
//! size, the alert's own name/message, watchlists or studies. The
//! shared secret is made here and kept in the OS keychain; the user
//! copies it once into Cloudflare as a Worker secret.

use crate::alerts::{Fired, now_ms};
use crate::i18n::nt;
use crossbeam_channel::{Receiver, unbounded};
use opentern_engine::alerts::{Alert, Condition, Coverage, Dir, Freq, Op, Priority, SeriesWatch, Watch};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The shared secret, in the OS keychain.
pub const SECRET: &str = "watcher-secret";
/// Settings keys: on/off, the Worker URL, the last event handed back
/// and acknowledged, the last sync outcome, and a pending clear.
pub const ENABLED: &str = "watcher_enabled";
pub const URL: &str = "watcher_url";
pub const ACK: &str = "watcher_ack";
pub const LAST_SYNC: &str = "watcher_last_sync";
pub const CLEAR_PENDING: &str = "watcher_clear_pending";

const HEARTBEAT_MS: i64 = 60_000;
const CHECK_MS: i64 = 5_000;
const GATE_MS: i64 = 20_000;
const MAX_RULES: usize = 100;

pub fn enabled(store: &opentern_core::Store) -> bool {
    store.value(ENABLED).as_deref() == Some("1")
}

/// The Worker base URL as saved, normalised, if it is usable.
pub fn url(store: &opentern_core::Store) -> Option<String> {
    store.value(URL).and_then(|u| normalize_url(&u))
}

/// A base URL the watcher can be reached at: HTTPS anywhere, HTTP
/// only on this machine (for `wrangler dev`). No credentials, query
/// or fragment; a trailing `/sync` is accepted and trimmed.
pub fn normalize_url(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_end_matches('/');
    if raw.is_empty() || raw.chars().any(char::is_whitespace) || raw.contains(['?', '#', '@']) {
        return None;
    }
    let (scheme, rest) = raw.split_once("://")?;
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() {
        return None;
    }
    let local = host.starts_with("localhost") || host.starts_with("127.0.0.1") || host.starts_with("[::1]");
    match scheme {
        "https" if host.contains('.') || local => {}
        "http" if local => {}
        _ => return None,
    }
    Some(raw.strip_suffix("/sync").unwrap_or(raw).to_string())
}

pub fn valid_secret(secret: &str) -> bool {
    secret.len() >= 32
        && secret.len() <= 128
        && secret
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A fresh shared secret: made on this computer, kept in the
/// keychain, copied once into Cloudflare by the user.
pub fn new_secret() -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut bytes = [0u8; 44];
    if getrandom::fill(&mut bytes).is_err() {
        let seed = now_ms() as u64;
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (seed >> (i % 8 * 8)) as u8 ^ (i as u8).wrapping_mul(167);
        }
    }
    let tail: String = bytes
        .iter()
        .map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char)
        .collect();
    format!("odw_{tail}")
}

/// Whether sync can run: switched on, mobile set up, URL and secret
/// present. Anything missing is shown in Settings, never guessed.
pub fn configured(store: &opentern_core::Store) -> bool {
    enabled(store)
        && crate::mobile::ready(store)
        && url(store).is_some()
        && opentern_core::secrets::get(SECRET).is_some_and(|s| valid_secret(&s))
}

// ------------------------------------------------------------ coverage

/// Series the watcher can read from a public source without the
/// user's keys. Keep in step with `watcher/src/index.js`: FRED and
/// BGeometrics need the user's key, DeFiLlama's whole-history
/// replies are too large for the free Worker CPU budget.
pub fn series_watchable(series: &str) -> bool {
    const CSV: [&str; 13] = [
        "ECB:DFR",
        "ECB:MRO",
        "ECB:ESTR",
        "ECB:EURUSD",
        "ECB:AAA2Y",
        "ECB:AAA10Y",
        "ECB:AAA30Y",
        "ESTAT:HICP_EA",
        "ESTAT:HICP_ES",
        "ESTAT:GDP_EA",
        "ESTAT:GDP_ES",
        "ESTAT:UNEMP_EA",
        "ESTAT:UNEMP_ES",
    ];
    if CSV.contains(&series) {
        return true;
    }
    let Some(rest) = series.strip_prefix("CM:") else {
        return false;
    };
    let Some((asset, field)) = rest.split_once('_') else {
        return false;
    };
    matches!(asset, "BTC" | "ETH")
        && matches!(
            field,
            "PRICE"
                | "MVRV"
                | "REALIZED_PRICE"
                | "NUPL"
                | "ADR_ACT"
                | "TX_CNT"
                | "HASHRATE"
                | "FLOW_IN_EX"
                | "FLOW_OUT_EX"
                | "SUPPLY_EX"
                | "MKTCAP"
        )
        && !(asset == "ETH" && field == "HASHRATE")
}

pub fn series_coverage(series: &str) -> Coverage {
    if series_watchable(series) {
        Coverage::WatcherReady
    } else {
        Coverage::PcOnly
    }
}

/// The public source and product for a symbol the watcher can read:
/// Binance and Coinbase spot only. Perpetuals, stocks and indices
/// have no suitable free public source for this use and stay
/// computer-only rather than being promised.
pub fn source_product(symbol: &str) -> Option<(&'static str, String)> {
    if let Some(ticker) = symbol.strip_prefix("BINANCE:") {
        let product = ticker.to_ascii_uppercase();
        if product.ends_with(".P") || product.len() < 5 || !product.chars().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        return Some(("binance", product));
    }
    if let Some(ticker) = symbol.strip_prefix("COINBASE:") {
        let ticker = ticker.to_ascii_uppercase();
        if ticker.contains('-') {
            let (base, quote) = ticker.split_once('-')?;
            if base.is_empty() || quote.is_empty() || !ticker.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                return None;
            }
            return Some(("coinbase", ticker));
        }
        for quote in ["USDC", "USDT", "USD", "EUR", "GBP"] {
            if let Some(base) = ticker.strip_suffix(quote)
                && !base.is_empty()
                && base.chars().all(|c| c.is_ascii_alphanumeric())
            {
                return Some(("coinbase", format!("{base}-{quote}")));
            }
        }
    }
    None
}

fn tf_supported(source: &str, tf: &str, move_rule: bool) -> bool {
    if !move_rule {
        // A price level only needs the bar bucket for its frequency.
        let split = tf.find(|c: char| !c.is_ascii_digit()).unwrap_or(tf.len());
        let (digits, unit) = tf.split_at(split);
        return !digits.is_empty() && matches!(unit, "m" | "h" | "D" | "W" | "M");
    }
    match source {
        "binance" => matches!(
            tf,
            "1m" | "3m" | "5m" | "15m" | "30m" | "1h" | "2h" | "4h" | "6h" | "8h" | "12h" | "1D" | "3D" | "1W" | "1M"
        ),
        "coinbase" => matches!(tf, "1m" | "5m" | "15m" | "1h" | "6h" | "1D"),
        _ => false,
    }
}

/// The honest coverage of one alert on one symbol, as the dialog
/// shows it. A negative offset (before the event) is only possible
/// for a scheduled event, whose time is known in advance; a price
/// or series crossing cannot be announced before it happens.
pub fn coverage_for(a: &Alert, symbol: &str) -> Coverage {
    if a.offset_mins < 0 && !a.condition.on_event() {
        return Coverage::PcOnly;
    }
    match &a.condition {
        Condition::Price { .. } => match source_product(symbol) {
            Some((source, _)) if tf_supported(source, &a.tf, false) => Coverage::WatcherReady,
            _ => Coverage::PcOnly,
        },
        Condition::Move { .. } => match source_product(symbol) {
            Some((source, _)) if tf_supported(source, &a.tf, true) => Coverage::WatcherReady,
            _ => Coverage::PcOnly,
        },
        Condition::Series { series, .. } | Condition::NewValue { series, .. } | Condition::Stale { series, .. } => {
            series_coverage(series)
        }
        // The watcher needs no source at all for a scheduled event:
        // the instants sync with the rule.
        Condition::Event { .. } => Coverage::WatcherReady,
        Condition::Line { .. } | Condition::Plot { .. } | Condition::Script { .. } => Coverage::PcOnly,
    }
}

// ------------------------------------------------------------ rules

fn op_key(op: Op) -> &'static str {
    match op {
        Op::Crossing => "crossing",
        Op::CrossingUp => "crossing_up",
        Op::CrossingDown => "crossing_down",
        Op::GreaterThan => "greater",
        Op::LessThan => "less",
    }
}

fn freq_key(freq: Freq) -> &'static str {
    match freq {
        Freq::Once => "once",
        Freq::OncePerBar => "once_per_bar",
        Freq::OncePerBarClose => "once_per_bar_close",
        Freq::EveryTime => "every_time",
    }
}

fn priority_key(priority: Priority) -> &'static str {
    match priority {
        Priority::Low => "low",
        Priority::Normal => "normal",
        Priority::High => "high",
        Priority::Urgent => "urgent",
    }
}

fn ticker_of(symbol: &str) -> &str {
    symbol.rsplit(':').next().unwrap_or(symbol)
}

/// The minimal rules for every active mobile alert the watcher can
/// cover, one per symbol for a watchlist alert. Built field by
/// field so nothing else about the alert can leak into the payload:
/// no name, message, webhook, list, study or failures.
pub fn rules<'a>(alerts: impl Iterator<Item = &'a Alert>, now: i64) -> Vec<Value> {
    let mut out = Vec::new();
    for a in alerts {
        if !a.active || !a.mobile || a.expired(now) || (a.offset_mins < 0 && !a.condition.on_event()) {
            continue;
        }
        let base = |id: String, title: String, category: &str| {
            let body = format!("{title} — {}", crate::alerts::condition(&a.condition));
            json!({
                "id": id,
                "alert_id": a.id,
                "title": title,
                "body": body,
                "category": category,
                "priority": priority_key(a.priority),
                "freq": freq_key(a.freq),
                "tf": a.tf,
                "cooldown_mins": a.cooldown_mins,
                "offset_mins": a.offset_mins,
                "expires": a.expires,
                "last_fired": a.last_fired,
                "generation": a.fired,
            })
        };
        match &a.condition {
            Condition::Price { .. } | Condition::Move { .. } => {
                let symbols: Vec<&str> = match &a.list {
                    Some(list) => list.symbols.iter().map(|s| s.id.as_str()).collect(),
                    None => vec![a.symbol.as_str()],
                };
                for symbol in symbols {
                    if coverage_for(a, symbol) != Coverage::WatcherReady {
                        continue;
                    }
                    let Some((source, product)) = source_product(symbol) else {
                        continue;
                    };
                    let mut rule = base(format!("{}:{symbol}", a.id), ticker_of(symbol).to_string(), "Crypto");
                    rule["source"] = json!(source);
                    rule["product"] = json!(product);
                    rule["symbol"] = json!(symbol);
                    match &a.condition {
                        Condition::Price { op, value } => {
                            rule["kind"] = json!("price");
                            rule["op"] = json!(op_key(*op));
                            rule["value"] = json!(value);
                        }
                        Condition::Move { dir, pct, bars } => {
                            rule["kind"] = json!("move");
                            rule["dir"] = json!(match dir {
                                Dir::Up => "up",
                                Dir::Down => "down",
                                Dir::Either => "either",
                            });
                            rule["pct"] = json!(pct);
                            rule["bars"] = json!(bars);
                        }
                        _ => unreachable!(),
                    }
                    out.push(rule);
                }
            }
            Condition::Series {
                series,
                label,
                op,
                value,
                ..
            } => {
                if series_watchable(series) {
                    let mut rule = base(format!("{}:{series}", a.id), label.clone(), crate::mobile::category(a));
                    rule["kind"] = json!("series");
                    rule["series"] = json!(series);
                    rule["label"] = json!(label);
                    rule["op"] = json!(op_key(*op));
                    rule["value"] = json!(value);
                    out.push(rule);
                }
            }
            Condition::NewValue { series, label, .. } => {
                if series_watchable(series) {
                    let mut rule = base(format!("{}:{series}", a.id), label.clone(), crate::mobile::category(a));
                    rule["kind"] = json!("new_value");
                    rule["series"] = json!(series);
                    rule["label"] = json!(label);
                    out.push(rule);
                }
            }
            Condition::Stale {
                series, label, hours, ..
            } => {
                if series_watchable(series) {
                    let mut rule = base(format!("{}:{series}", a.id), label.clone(), crate::mobile::category(a));
                    rule["kind"] = json!("stale");
                    rule["series"] = json!(series);
                    rule["label"] = json!(label);
                    rule["hours"] = json!(hours);
                    out.push(rule);
                }
            }
            Condition::Event {
                event, label, source, ..
            } => {
                // The next occurrences, public schedule facts only:
                // title, source, timezone and instants. The relative
                // wording goes in the interface's language, with {m}
                // for the minutes, so the phone reads naturally
                // whenever the watcher sends it.
                let occurrences: Vec<Value> = crate::macro_events::occurrences(event)
                    .into_iter()
                    .filter(|o| {
                        opentern_engine::alerts::due_at(o.at_ms, a.offset_mins) + opentern_engine::events::GRACE_MS
                            >= now
                    })
                    .take(8)
                    .map(|o| {
                        json!({
                            "id": o.id,
                            "at": o.at_ms,
                            "date_only": o.date_only,
                        })
                    })
                    .collect();
                if !occurrences.is_empty() {
                    // The phone's title, in the interface's language.
                    let shown = crate::macro_events::label_text(event, label);
                    let mut rule = base(format!("{}:{event}", a.id), shown.clone(), "Macro");
                    rule["kind"] = json!("event");
                    rule["event"] = json!(event);
                    rule["label"] = json!(shown);
                    rule["source"] = json!(source);
                    rule["tz"] = json!(crate::macro_events::system_tz_name());
                    rule["occurrences"] = json!(occurrences);
                    rule["last_event"] = json!(a.last_event);
                    rule["created"] = json!(a.created);
                    rule["rel_before"] = json!(crate::i18n::tr("in {m} min"));
                    rule["rel_now"] = json!(crate::i18n::tr("now"));
                    rule["rel_after"] = json!(crate::i18n::tr("{m} min ago"));
                    rule["date_only_text"] = json!(crate::i18n::tr("date only, no hour given"));
                    out.push(rule);
                }
            }
            Condition::Line { .. } | Condition::Plot { .. } | Condition::Script { .. } => {}
        }
        if out.len() >= MAX_RULES {
            out.truncate(MAX_RULES);
            break;
        }
    }
    out
}

/// Adds each series rule's last public reading as its starting
/// point, so a first check outside never counts as a new value.
fn add_baselines(rules: &mut [Value]) {
    if !rules.iter().any(|r| r.get("series").is_some()) {
        return;
    }
    let Ok(history) = opentern_data::history::History::open() else {
        return;
    };
    for rule in rules.iter_mut() {
        let Some(series) = rule["series"].as_str().map(str::to_string) else {
            continue;
        };
        if let Some(latest) = history.latest(&series) {
            rule["baseline"] = json!({
                "value": latest.value,
                "period": latest.date,
                "updated_ms": history.updated_at(&series),
            });
        }
    }
}

fn payload(store: &opentern_core::Store, rules: Vec<Value>, clearing: bool) -> Option<Value> {
    // A clear still needs a well-formed topic for the Worker; with
    // mobile already off, a dummy one empties the rules and receives
    // nothing.
    let topic = opentern_core::secrets::get(crate::mobile::NTFY_TOPIC)
        .filter(|t| crate::mobile::valid_topic(t))
        .or_else(|| clearing.then(|| "opendesk-clear-000000000000000000".to_string()))?;
    Some(json!({
        "version": 1,
        "ntfy_topic": topic,
        "ack": store.value(ACK).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0),
        "rules": rules,
    }))
}

// ------------------------------------------------------------ sync

#[derive(Clone, Debug)]
pub struct ExternalEvent {
    pub id: i64,
    pub alert_id: i64,
    pub rule_id: String,
    pub fired_at: i64,
    pub value: Option<f64>,
    /// For a scheduled event, the occurrence announced
    /// (`FED:FOMC@2027-01-27`); a series' period otherwise.
    pub period: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SyncReply {
    pub events: Vec<ExternalEvent>,
    pub held: Vec<(i64, i64)>,
    pub rules: usize,
}

fn post_sync(url: &str, secret: &str, body: &Value) -> Result<SyncReply, String> {
    let endpoint = format!("{url}/sync");
    let r = opentern_core::net::agent()
        .post(&endpoint)
        .header("Content-Type", "application/json")
        .header("X-OpenDesk-Secret", secret)
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .build()
        .send(body.to_string());
    let mut resp = match r {
        Ok(resp) => resp,
        Err(e) => {
            // Never log the URL or the secret.
            crate::diag::crumb(format!("watcher sync failed: {}", e.to_string().replace(secret, "…")));
            return Err(crate::alerts::http_reason(&e));
        }
    };
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}"));
    }
    let v: Value = serde_json::from_str(&text).map_err(|_| nt!("Unexpected reply from the watcher").to_string())?;
    if v["ok"].as_bool() != Some(true) {
        return Err(nt!("Unexpected reply from the watcher").into());
    }
    let events = v["events"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some(ExternalEvent {
                        id: row["id"].as_i64()?,
                        alert_id: row["alert_id"].as_i64()?,
                        rule_id: row["rule_id"].as_str().unwrap_or_default().to_string(),
                        fired_at: row["fired_at"].as_i64().unwrap_or_else(now_ms),
                        value: row["value"].as_f64().filter(|x| x.is_finite()),
                        period: row["period"].as_str().map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let held = v["held"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| Some((row["alert_id"].as_i64()?, row["due"].as_i64()?)))
                .collect()
        })
        .unwrap_or_default();
    Ok(SyncReply {
        events,
        held,
        rules: v["rules"].as_u64().unwrap_or(0) as usize,
    })
}

/// The sync state one process (window or background helper) keeps.
/// While the first sync after starting is still out, alert firing
/// is held back briefly: the watcher may hand back an alert that
/// already fired outside, and the computer must not announce it
/// again before that answer lands.
#[derive(Default)]
pub struct ExternalSync {
    rx: Option<Receiver<Result<SyncReply, String>>>,
    in_flight: bool,
    last_attempt_ms: i64,
    last_check_ms: i64,
    last_hash: String,
    gate_until_ms: i64,
    retry_after_ms: i64,
    held: HashMap<i64, i64>,
}

impl ExternalSync {
    /// Starts the first sync straight away when the watcher is set
    /// up, so the hand-back lands before local evaluation settles.
    pub fn start(store: &opentern_core::Store, alerts: &[Alert]) -> ExternalSync {
        let mut sync = ExternalSync::default();
        if configured(store) && !crate::app::headless() {
            sync.gate_until_ms = now_ms() + GATE_MS;
            sync.maybe_spawn(store, alerts, true);
        }
        sync
    }

    /// Whether local firing of this alert waits: the opening
    /// hand-back, or a notice the watcher has already held for its
    /// offset and will send itself.
    /// The opening hand-back is still out: local evaluation waits
    /// rather than feeding values it might have to un-fire.
    pub fn gated(&self, now: i64) -> bool {
        now < self.gate_until_ms
    }

    pub fn suppressed(&self, alert_id: i64, now: i64) -> bool {
        now < self.gate_until_ms || self.held.get(&alert_id).is_some_and(|until| now < *until)
    }

    fn spawn(&mut self, url: String, secret: String, body: Value, hash: String) {
        let (tx, rx) = unbounded();
        let spawned = std::thread::Builder::new().name("watcher-sync".into()).spawn(move || {
            let _ = tx.send(post_sync(&url, &secret, &body));
        });
        if spawned.is_ok() {
            self.rx = Some(rx);
            self.in_flight = true;
            self.last_attempt_ms = now_ms();
            self.last_hash = hash;
        }
    }

    fn maybe_spawn(&mut self, store: &opentern_core::Store, alerts: &[Alert], force: bool) {
        if self.in_flight || crate::app::headless() || std::env::var_os("OPENTERN_DEMO").is_some() {
            return;
        }
        let now = now_ms();
        let clearing = !enabled(store) && store.value(CLEAR_PENDING).as_deref() == Some("1");
        if !configured(store) && !clearing {
            return;
        }
        let Some(url) = url(store) else { return };
        let Some(secret) = opentern_core::secrets::get(SECRET).filter(|s| valid_secret(s)) else {
            return;
        };
        let mut rule_values = if clearing {
            Vec::new()
        } else {
            rules(alerts.iter(), now)
        };
        let Some(mut body) = payload(store, rule_values.clone(), clearing) else {
            return;
        };
        // The hash covers what would change the watcher's mind, so
        // an unchanged minute is only the heartbeat.
        let hash = format!("{url}|{}", body);
        let due = force
            || (now >= self.retry_after_ms && (hash != self.last_hash || now - self.last_attempt_ms >= HEARTBEAT_MS));
        if !due {
            return;
        }
        if !clearing {
            add_baselines(&mut rule_values);
            body["rules"] = json!(rule_values);
        }
        self.spawn(url, secret, body, hash);
    }

    /// One logic pass: collect a finished sync (applying what fired
    /// outside), then send the next heartbeat or changed rules when
    /// due. Returns what fired outside, for the window to show.
    pub fn poll(
        &mut self,
        store: &mut opentern_core::Store,
        list: &mut [(Alert, Watch)],
        series_watches: &mut HashMap<i64, SeriesWatch>,
        log: &mut Vec<Fired>,
    ) -> Vec<Fired> {
        let mut fired_outside = Vec::new();
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.rx = None;
                    self.in_flight = false;
                    self.gate_until_ms = 0;
                    match result {
                        Ok(reply) => {
                            let _ = store.set_value(LAST_SYNC, &format!("ok|{}|{}", now_ms(), reply.rules));
                            if store.value(CLEAR_PENDING).as_deref() == Some("1") && !enabled(store) {
                                let _ = store.set_value(CLEAR_PENDING, "0");
                            }
                            self.held = reply.held.iter().map(|(id, due)| (*id, due + 120_000)).collect();
                            for event in reply.events {
                                if let Some(f) = apply_event(store, list, series_watches, log, &event) {
                                    fired_outside.push(f);
                                }
                                self.held.remove(&event.alert_id);
                                let ack = store.value(ACK).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                                if event.id > ack {
                                    let _ = store.set_value(ACK, &event.id.to_string());
                                }
                            }
                        }
                        Err(reason) => {
                            let _ = store.set_value(LAST_SYNC, &format!("err|{}|{reason}", now_ms()));
                            // Try again on the heartbeat, not every pass.
                            self.retry_after_ms = now_ms() + HEARTBEAT_MS;
                        }
                    }
                }
                Err(crossbeam_channel::TryRecvError::Empty) => {}
                Err(crossbeam_channel::TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.in_flight = false;
                    self.gate_until_ms = 0;
                }
            }
        }
        let now = now_ms();
        if now - self.last_check_ms >= CHECK_MS {
            self.last_check_ms = now;
            let alerts: Vec<Alert> = list.iter().map(|(a, _)| a.clone()).collect();
            self.maybe_spawn(store, &alerts, false);
        }
        fired_outside
    }
}

/// Records one alert the watcher fired: count, last time, off if
/// it was once-only, a log entry, and the local watch memory marked
/// so the same event cannot fire again here.
fn apply_event(
    store: &mut opentern_core::Store,
    list: &mut [(Alert, Watch)],
    series_watches: &mut HashMap<i64, SeriesWatch>,
    log: &mut Vec<Fired>,
    event: &ExternalEvent,
) -> Option<Fired> {
    let ack = store.value(ACK).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    if event.id <= ack {
        return None;
    }
    let (a, watch) = list.iter_mut().find(|(a, _)| a.id == event.alert_id)?;
    a.fired = a.fired.saturating_add(1);
    a.last_fired = Some(event.fired_at);
    if a.condition.on_event() {
        // The occurrence the watcher announced: recorded here so
        // this computer never announces the same event again.
        a.last_event = event.period.clone();
    }
    if a.freq == Freq::Once {
        a.active = false;
    }
    a.failures.retain(|f| f.channel != "Mobile");
    let symbol = event
        .rule_id
        .split_once(':')
        .map(|(_, rest)| rest.to_string())
        .unwrap_or_else(|| a.symbol.clone());
    let title = match &a.condition {
        Condition::Series { label, .. }
        | Condition::NewValue { label, .. }
        | Condition::Stale { label, .. }
        | Condition::Event { label, .. } => label.clone(),
        _ => ticker_of(&symbol).to_string(),
    };
    let name = if a.name.is_empty() {
        title.clone()
    } else {
        a.name.clone()
    };
    let mut message = format!("{title} — {}", a.condition.summary());
    if let Some(value) = event.value {
        message = format!("{message} ({value})");
    }
    let fired = Fired {
        alert_id: a.id,
        name,
        symbol,
        time: event.fired_at,
        message,
    };
    match &a.condition {
        Condition::Price { value: level, .. } => {
            watch.mark_external(event.fired_at, event.value.map(|v| (v, *level)));
        }
        Condition::Series { .. } | Condition::NewValue { .. } | Condition::Stale { .. } => {
            let stale = matches!(a.condition, Condition::Stale { .. });
            series_watches
                .entry(a.id)
                .or_default()
                .mark_external(event.value, event.fired_at, stale);
        }
        _ => watch.mark_external(event.fired_at, None),
    }
    if let Ok(json) = serde_json::to_string(&*a) {
        let _ = store.save_alert(a.id, &json);
    }
    if let Ok(json) = serde_json::to_string(&fired) {
        let _ = store.log_alert(a.id, event.fired_at, &json);
    }
    log.insert(0, fired.clone());
    log.truncate(500);
    Some(fired)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alert(condition: Condition, symbol: &str) -> Alert {
        Alert {
            id: 7,
            name: "my private name".into(),
            symbol: symbol.into(),
            condition,
            mobile: true,
            message: "my private message".into(),
            webhook: "https://example.invalid/secret".into(),
            ..Alert::default()
        }
    }

    #[test]
    fn urls_and_secrets_are_checked() {
        assert_eq!(
            normalize_url("https://opendesk-watcher.example.workers.dev/").as_deref(),
            Some("https://opendesk-watcher.example.workers.dev")
        );
        assert_eq!(
            normalize_url("https://opendesk-watcher.example.workers.dev/sync").as_deref(),
            Some("https://opendesk-watcher.example.workers.dev")
        );
        assert_eq!(normalize_url("http://example.com"), None);
        assert_eq!(
            normalize_url("http://127.0.0.1:8787").as_deref(),
            Some("http://127.0.0.1:8787")
        );
        assert_eq!(normalize_url("https://user:pass@example.com"), None);
        assert!(valid_secret(&new_secret()));
        assert!(!valid_secret("short"));
    }

    #[test]
    fn coverage_is_honest_about_sources() {
        let price = alert(
            Condition::Price {
                op: Op::CrossingUp,
                value: 100000.0,
            },
            "BINANCE:BTCUSDT",
        );
        assert_eq!(coverage_for(&price, "BINANCE:BTCUSDT"), Coverage::WatcherReady);
        assert_eq!(coverage_for(&price, "BINANCE:BTCUSDT.P"), Coverage::PcOnly);
        assert_eq!(coverage_for(&price, "NASDAQ:AAPL"), Coverage::PcOnly);
        assert_eq!(coverage_for(&price, "COINBASE:BTCUSD"), Coverage::WatcherReady);
        assert_eq!(source_product("COINBASE:BTCUSD").unwrap().1, "BTC-USD");
        assert_eq!(series_coverage("ECB:DFR"), Coverage::WatcherReady);
        assert_eq!(series_coverage("CM:BTC_MVRV"), Coverage::WatcherReady);
        assert_eq!(series_coverage("CM:ETH_HASHRATE"), Coverage::PcOnly);
        assert_eq!(series_coverage("FRED:DGS10"), Coverage::PcOnly);
        assert_eq!(series_coverage("BGEO:BTC_SOPR"), Coverage::PcOnly);
        assert_eq!(series_coverage("LLAMA:TVL"), Coverage::PcOnly);
        let mut before = price.clone();
        before.offset_mins = -30;
        assert_eq!(coverage_for(&before, "BINANCE:BTCUSDT"), Coverage::PcOnly);
    }

    #[test]
    fn rules_carry_nothing_sensitive() {
        let price = alert(
            Condition::Price {
                op: Op::CrossingUp,
                value: 100000.0,
            },
            "BINANCE:BTCUSDT",
        );
        let stock = alert(
            Condition::Price {
                op: Op::CrossingUp,
                value: 200.0,
            },
            "NASDAQ:AAPL",
        );
        let fred = alert(
            Condition::NewValue {
                series: "FRED:DGS10".into(),
                label: "US 10Y".into(),
                coverage: Coverage::PcOnly,
            },
            "",
        );
        let out = rules([price, stock, fred].iter(), now_ms());
        assert_eq!(out.len(), 1);
        let text = out[0].to_string();
        for forbidden in ["private", "webhook", "example.invalid", "message", "list", "study"] {
            assert!(!text.contains(forbidden), "{forbidden} in {text}");
        }
        assert_eq!(out[0]["product"], "BTCUSDT");
        assert_eq!(out[0]["kind"], "price");
    }

    #[test]
    fn event_rules_sync_public_schedule_only() {
        let mut event = alert(
            Condition::Event {
                event: "FED:FOMC".into(),
                label: "Fed rate decision (FOMC)".into(),
                source: "Federal Reserve".into(),
                coverage: Coverage::WatcherReady,
            },
            "",
        );
        event.offset_mins = -30;
        // Before is honest for a scheduled event, unlike a crossing.
        assert_eq!(coverage_for(&event, ""), Coverage::WatcherReady);
        // 2027-01-01T00:00:00Z.
        let out = rules([event].iter(), 1_798_761_600_000);
        assert_eq!(out.len(), 1);
        let rule = &out[0];
        assert_eq!(rule["kind"], "event");
        assert_eq!(rule["offset_mins"], -30);
        assert_eq!(rule["category"], "Macro");
        let occurrences = rule["occurrences"].as_array().unwrap();
        assert!(!occurrences.is_empty() && occurrences.len() <= 8);
        assert_eq!(occurrences[0]["id"], "FED:FOMC@2027-01-27");
        assert_eq!(occurrences[0]["date_only"], false);
        let text = rule.to_string();
        for forbidden in ["private", "webhook", "example.invalid", "message", "list", "study"] {
            assert!(!text.contains(forbidden), "{forbidden} in {text}");
        }
    }
}
