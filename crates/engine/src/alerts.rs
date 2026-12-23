//! Alerts: what to watch, and when it fires. The app feeds each alert the
//! watched value and the level it's compared with (a price, a line's price
//! now, another plot) as prices arrive; [`Watch::feed`] decides, following
//! TradingView's trigger options. Script alerts (`alert()`,
//! `alertcondition`) are events from the script and don't go through here.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Crossing,
    CrossingUp,
    CrossingDown,
    GreaterThan,
    LessThan,
}

impl Op {
    pub const ALL: [Op; 5] = [
        Op::Crossing,
        Op::CrossingUp,
        Op::CrossingDown,
        Op::GreaterThan,
        Op::LessThan,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Op::Crossing => "Crossing",
            Op::CrossingUp => "Crossing up",
            Op::CrossingDown => "Crossing down",
            Op::GreaterThan => "Greater than",
            Op::LessThan => "Less than",
        }
    }

    /// Whether the condition holds, given the previous and the current
    /// (value, level) pair. Crossings need a previous pair.
    pub fn test(self, prev: Option<(f64, f64)>, now: (f64, f64)) -> bool {
        let (v, l) = now;
        if v.is_nan() || l.is_nan() {
            return false;
        }
        match self {
            Op::GreaterThan => v > l,
            Op::LessThan => v < l,
            _ => {
                let Some((pv, pl)) = prev else { return false };
                if pv.is_nan() || pl.is_nan() {
                    return false;
                }
                let up = pv <= pl && v > l;
                let down = pv >= pl && v < l;
                match self {
                    Op::CrossingUp => up,
                    Op::CrossingDown => down,
                    _ => up || down,
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Freq {
    /// Fires once, then turns itself off.
    #[default]
    Once,
    OncePerBar,
    /// Checked only when a bar closes, on its closing values.
    OncePerBarClose,
    /// Every time it holds (at most once a second).
    EveryTime,
}

impl Freq {
    pub const ALL: [Freq; 4] = [Freq::Once, Freq::OncePerBar, Freq::OncePerBarClose, Freq::EveryTime];

    pub fn name(self) -> &'static str {
        match self {
            Freq::Once => "Only once",
            Freq::OncePerBar => "Once per bar",
            Freq::OncePerBarClose => "Once per bar close",
            Freq::EveryTime => "Every time",
        }
    }
}

/// How loudly a mobile notification should arrive. The delivery channel
/// maps it to its own scale (ntfy priorities 2–5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
    Urgent,
}

impl Priority {
    pub const ALL: [Priority; 4] = [Priority::Low, Priority::Normal, Priority::High, Priority::Urgent];

    pub fn name(self) -> &'static str {
        match self {
            Priority::Low => "Low",
            Priority::Normal => "Normal",
            Priority::High => "High",
            Priority::Urgent => "Urgent",
        }
    }
}

/// Whether an alert can also be watched while the computer is off, once
/// the external watcher exists. Declared per series source, never
/// guessed: a source that needs the user's own key or a local
/// calculation is `PcOnly`, so the interface never promises coverage it
/// cannot give.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Coverage {
    #[default]
    PcOnly,
    /// A public source the watcher can read without the user's keys.
    WatcherReady,
}

impl Coverage {
    pub fn name(self) -> &'static str {
        match self {
            Coverage::PcOnly => "Only with the computer on",
            Coverage::WatcherReady => "Also with the computer off",
        }
    }
}

/// Which way a percentage move counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dir {
    Up,
    Down,
    Either,
}

impl Dir {
    pub const ALL: [Dir; 3] = [Dir::Up, Dir::Down, Dir::Either];

    pub fn name(self) -> &'static str {
        match self {
            Dir::Up => "Moving up",
            Dir::Down => "Moving down",
            Dir::Either => "Moving up or down",
        }
    }
}

/// What an alert compares.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Condition {
    /// The symbol's price against a fixed level.
    Price { op: Op, value: f64 },
    /// The price against a drawn line (its price at each moment, by time).
    Line {
        op: Op,
        t1: i64,
        p1: f64,
        t2: i64,
        p2: f64,
        /// Rays and extended lines go on past their ends.
        extend: bool,
        /// The drawing, to follow it if it moves.
        drawing: Option<u64>,
    },
    /// A study's plot against a level or the price.
    Plot {
        uid: u64,
        study: String,
        plot: usize,
        title: String,
        op: Op,
        /// `None` compares with the price.
        value: Option<f64>,
    },
    /// A script's `alertcondition` (by title) or any `alert()` call.
    Script {
        uid: u64,
        study: String,
        title: Option<String>,
    },
    /// The price moving by `pct` percent from the close `bars` bars of the
    /// alert's interval back (1 bar on 1D: since the last day's close).
    Move { dir: Dir, pct: f64, bars: u32 },
    /// Any named series in the terminal (a macro series, an on-chain
    /// metric, a ratio…) against a fixed level. `series` is its stable
    /// identity (`FRED:DGS10`, `ECB:DFR`, …); `label` is what people
    /// read. New data sources join by giving their series an identity,
    /// not by adding alert code.
    Series {
        series: String,
        label: String,
        op: Op,
        value: f64,
        coverage: Coverage,
    },
    /// A new reading of a named series arrives (a macro release, a new
    /// on-chain value…).
    NewValue {
        series: String,
        label: String,
        coverage: Coverage,
    },
    /// A named series has had no new reading for `hours`: the data, or
    /// the source behind it, may have stopped.
    Stale {
        series: String,
        label: String,
        hours: u32,
        coverage: Coverage,
    },
    /// A scheduled macro event (a central-bank decision, a big
    /// release): the notice is due at the event's published time
    /// shifted by the alert's `offset_mins` — before it, at it (the
    /// default) or after it. `event` is the kind's stable identity
    /// (`FED:FOMC`, `ECB:DECISION`, `BLS:CPI`, or `FRED:<release>`
    /// for a date-only FRED calendar release); occurrences come from
    /// [`crate::events`] or, for FRED, the local release calendar.
    Event {
        event: String,
        label: String,
        source: String,
        coverage: Coverage,
    },
}

impl Condition {
    pub fn summary(&self) -> String {
        match self {
            Condition::Price { op, value } => format!("Price {} {}", op.name().to_lowercase(), trim(*value)),
            Condition::Line { op, .. } => format!("Price {} the line", op.name().to_lowercase()),
            Condition::Plot { title, op, value, .. } => match value {
                Some(v) => format!("{title} {} {}", op.name().to_lowercase(), trim(*v)),
                None => format!("{title} {} the price", op.name().to_lowercase()),
            },
            Condition::Script { study, title, .. } => match title {
                Some(t) => format!("{study}: {t}"),
                None => format!("{study}: any alert() call"),
            },
            Condition::Move { dir, pct, bars } => {
                let p = trim(*pct);
                match (dir, *bars) {
                    (Dir::Up, 1) => format!("Moving up {}% in 1 bar", p),
                    (Dir::Up, bars) => format!("Moving up {}% in {bars} bars", p),
                    (Dir::Down, 1) => format!("Moving down {}% in 1 bar", p),
                    (Dir::Down, bars) => format!("Moving down {}% in {bars} bars", p),
                    (Dir::Either, 1) => format!("Moving up or down {}% in 1 bar", p),
                    (Dir::Either, bars) => format!("Moving up or down {}% in {bars} bars", p),
                }
            }
            Condition::Series { label, op, value, .. } => {
                format!("{label} {} {}", op.name().to_lowercase(), trim(*value))
            }
            Condition::NewValue { label, .. } => format!("{label}: new value"),
            Condition::Stale { label, hours, .. } => {
                format!("{label}: no new value for {hours} hours")
            }
            Condition::Event { label, .. } => format!("{label}: scheduled event"),
        }
    }

    /// The named series this condition watches, if it is a series alert.
    pub fn series_id(&self) -> Option<&str> {
        match self {
            Condition::Series { series, .. } | Condition::NewValue { series, .. } | Condition::Stale { series, .. } => {
                Some(series)
            }
            _ => None,
        }
    }

    /// Whether this alert is checked against a named series' readings
    /// rather than a symbol's bars.
    pub fn on_series(&self) -> bool {
        self.series_id().is_some()
    }

    /// A scheduled macro event, checked against the calendar rather
    /// than a symbol's bars or a series' readings.
    pub fn on_event(&self) -> bool {
        matches!(self, Condition::Event { .. })
    }

    /// The off-computer coverage this condition can honestly offer.
    /// A price or move can be watcher-ready on a public spot source
    /// (the app checks the symbol; this alone does not promise it);
    /// a drawn line, a study plot and a script are local calculations
    /// and live on this computer.
    pub fn coverage(&self) -> Coverage {
        match self {
            Condition::Series { coverage, .. }
            | Condition::NewValue { coverage, .. }
            | Condition::Stale { coverage, .. }
            | Condition::Event { coverage, .. } => *coverage,
            Condition::Price { .. } | Condition::Move { .. } => Coverage::WatcherReady,
            Condition::Line { .. } | Condition::Plot { .. } | Condition::Script { .. } => Coverage::PcOnly,
        }
    }

    /// A study's plot or a script's alert: what it sees depends on its
    /// interval's bars (RSI on 5 minutes isn't RSI on 1 hour).
    pub fn on_study(&self) -> bool {
        matches!(self, Condition::Plot { .. } | Condition::Script { .. })
    }

    /// The comparison [`Watch::feed`] makes (none for script alerts).
    pub fn op(&self) -> Option<Op> {
        match self {
            Condition::Price { op, .. } | Condition::Line { op, .. } | Condition::Plot { op, .. } => Some(*op),
            Condition::Move { dir: Dir::Down, .. } => Some(Op::LessThan),
            Condition::Move { .. } => Some(Op::GreaterThan),
            Condition::Series { op, .. } => Some(*op),
            Condition::Script { .. }
            | Condition::NewValue { .. }
            | Condition::Stale { .. }
            | Condition::Event { .. } => None,
        }
    }

    /// A move's (value, level) for [`Watch::feed`], from the closes now and
    /// `bars` bars back.
    pub fn move_values(&self, now: f64, then: f64) -> Option<(f64, f64)> {
        let Condition::Move { dir, pct, .. } = self else {
            return None;
        };
        if !(now.is_finite() && then.is_finite() && then != 0.0) {
            return None;
        }
        let change = (now / then - 1.0) * 100.0;
        Some(match dir {
            Dir::Up => (change, *pct),
            Dir::Down => (change, -pct),
            Dir::Either => (change.abs(), *pct),
        })
    }

    /// How many bars back a move looks (0 for other conditions).
    pub fn move_bars(&self) -> usize {
        match self {
            Condition::Move { bars, .. } => *bars as usize,
            _ => 0,
        }
    }

    /// A move's reference: the close `bars` bars before the last one.
    pub fn move_from(&self, closes: &[f64]) -> Option<(f64, f64)> {
        let Condition::Move { bars, .. } = self else {
            return None;
        };
        let n = closes.len();
        let k = *bars as usize;
        if k == 0 || n <= k {
            return None;
        }
        self.move_values(closes[n - 1], closes[n - 1 - k])
    }

    /// A line's price at time `t` (`None` outside a segment's ends).
    pub fn line_price(&self, t: i64) -> Option<f64> {
        let Condition::Line {
            t1, p1, t2, p2, extend, ..
        } = self
        else {
            return None;
        };
        if t1 == t2 {
            return Some(*p2);
        }
        let (a, b) = if t1 < t2 {
            ((t1, p1), (t2, p2))
        } else {
            ((t2, p2), (t1, p1))
        };
        if !extend && (t < *a.0 || t > *b.0) {
            return None;
        }
        let k = (t - a.0) as f64 / (b.0 - a.0) as f64;
        Some(a.1 + (b.1 - a.1) * k)
    }
}

fn trim(v: f64) -> String {
    let s = format!("{v:.8}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alert {
    pub id: i64,
    pub name: String,
    /// Symbol id (`BINANCE:BTCUSDT`).
    pub symbol: String,
    /// The interval bars are counted on (once per bar, bar close).
    pub tf: String,
    pub condition: Condition,
    pub freq: Freq,
    /// Off after this time (ms), if set.
    pub expires: Option<i64>,
    /// The message; `{{close}}`, `{{ticker}}`, … are filled in.
    pub message: String,
    pub active: bool,
    pub notify: bool,
    pub sound: bool,
    /// This alert's own tone (a key such as `chime`), else the one set in
    /// Settings → Notifications.
    pub tone: Option<String>,
    /// How many times its tone plays (0: until the person stops it), else
    /// as set in Settings → Notifications.
    pub repeat: Option<u32>,
    pub webhook: String,
    pub telegram: bool,
    pub email: bool,
    /// Also send it to the phone, through the mobile channel set up in
    /// Settings → Notifications (ntfy first; the channel is swappable).
    pub mobile: bool,
    /// How loudly the mobile notification arrives.
    pub priority: Priority,
    /// Quiet minutes after firing before it may fire again (0: none).
    /// Applies on top of the frequency, so a recurrent alert on a jumpy
    /// value cannot flood the phone.
    pub cooldown_mins: u32,
    /// Minutes to shift the notice around the event: negative before a
    /// scheduled event, 0 when it happens (the default), positive after
    /// (to see the reaction first). For a series or price alert a
    /// positive offset holds the notice and sends it when its time
    /// comes; for a scheduled-event alert the whole notice moves.
    pub offset_mins: i32,
    pub created: i64,
    pub fired: u32,
    pub last_fired: Option<i64>,
    /// Event alerts: the last occurrence already announced
    /// (`FED:FOMC@2027-01-27`), here or by the external watcher, so
    /// the same event is never announced twice.
    pub last_event: Option<String>,
    /// The symbol's details, so it can be watched with no chart open.
    pub sym: Option<opentern_core::Symbol>,
    /// Plot and script alerts: the study to run when it isn't on a chart.
    pub study_spec: Option<StudySpec>,
    /// A watchlist alert: the condition is checked on every symbol in the
    /// list, each on its own (`symbol` is then empty).
    pub list: Option<ListTarget>,
    /// The last time each way of telling the person failed, if it hasn't
    /// worked since (issue #44): shown on the alert's row.
    pub failures: Vec<Failure>,
}

/// A way of telling the person that didn't work.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Failure {
    /// "Notification", "Sound", "Webhook", "Telegram" or "Email".
    pub channel: String,
    /// Short and plain ("HTTP 502", "Connection refused"), never holding a
    /// URL, token or password.
    pub reason: String,
    /// When (ms).
    pub time: i64,
}

/// The watchlist an alert covers, with its symbols as they were last
/// seen (so the background process can watch them with no window).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ListTarget {
    pub name: String,
    pub symbols: Vec<opentern_core::Symbol>,
}

/// A study as an alert remembers it: a built-in's id (`rsi`) or a
/// script's (`pine:file.pine`), and its inputs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudySpec {
    pub id: String,
    pub inputs: serde_json::Value,
}

impl Default for Alert {
    fn default() -> Self {
        Alert {
            id: 0,
            name: String::new(),
            symbol: String::new(),
            tf: "1m".into(),
            condition: Condition::Price {
                op: Op::Crossing,
                value: 0.0,
            },
            freq: Freq::Once,
            expires: None,
            message: String::new(),
            active: true,
            notify: true,
            sound: true,
            tone: None,
            repeat: None,
            webhook: String::new(),
            telegram: false,
            email: false,
            mobile: false,
            priority: Priority::Normal,
            cooldown_mins: 0,
            offset_mins: 0,
            created: 0,
            fired: 0,
            last_fired: None,
            last_event: None,
            sym: None,
            study_spec: None,
            list: None,
            failures: Vec::new(),
        }
    }
}

impl Alert {
    pub fn expired(&self, now: i64) -> bool {
        self.expires.is_some_and(|e| now >= e)
    }

    /// The symbols it watches: its own, or every one in its watchlist.
    pub fn symbol_ids(&self) -> Vec<&str> {
        match &self.list {
            Some(l) => l.symbols.iter().map(|s| s.id.as_str()).collect(),
            None => vec![self.symbol.as_str()],
        }
    }
}

/// An alert's memory between prices (not saved: it starts fresh).
#[derive(Clone, Debug, Default)]
pub struct Watch {
    prev: Option<(f64, f64)>,
    bucket: i64,
    last_in_bucket: Option<(f64, f64)>,
    prev_close: Option<(f64, f64)>,
    fired_bucket: Option<i64>,
    last_fire: Option<i64>,
}

impl Watch {
    /// Feeds the current (value, level) at time `now`, in bar `bucket`
    /// (the open time of the alert's interval bar). Returns whether the
    /// alert fires. Turning a fired `Once` alert off is the caller's job.
    pub fn feed(&mut self, a: &Alert, value: f64, level: f64, now: i64, bucket: i64) -> bool {
        if !a.active || a.expired(now) {
            return false;
        }
        let Some(op) = a.condition.op() else {
            return false;
        };
        let cur = (value, level);
        let mut fire = false;
        if a.freq == Freq::OncePerBarClose {
            // A new bar: the previous one closed on its last values.
            if bucket != self.bucket
                && let Some(closed) = self.last_in_bucket
            {
                fire = op.test(self.prev_close, closed);
                self.prev_close = Some(closed);
            }
        } else {
            let hit = op.test(self.prev, cur);
            fire = match a.freq {
                Freq::Once => hit,
                Freq::OncePerBar => hit && self.fired_bucket != Some(bucket),
                Freq::EveryTime => hit && self.last_fire.is_none_or(|t| now - t >= 1000),
                Freq::OncePerBarClose => false,
            };
        }
        // The cooldown quiets repeats without forgetting the values, so
        // a crossing inside it is still seen as a crossing afterwards.
        if fire
            && a.cooldown_mins > 0
            && self
                .last_fire
                .is_some_and(|t| now - t < a.cooldown_mins as i64 * 60_000)
        {
            fire = false;
        }
        self.prev = Some(cur);
        self.bucket = bucket;
        self.last_in_bucket = Some(cur);
        if fire {
            self.fired_bucket = Some(bucket);
            self.last_fire = Some(now);
        }
        fire
    }
}

impl Watch {
    /// Marks an alert the external watcher already fired, so this
    /// computer does not announce the same event again: the last
    /// fire time (for cooldown) and, when known, the value it fired
    /// on as the previous pair.
    pub fn mark_external(&mut self, fired_at: i64, prev: Option<(f64, f64)>) {
        self.last_fire = Some(fired_at);
        if prev.is_some() {
            self.prev = prev;
            self.last_in_bucket = prev;
        }
    }
}

/// When a notice about an event at `event_ms` is due, with the alert's
/// offset: before it, at it, or after it.
pub fn due_at(event_ms: i64, offset_mins: i32) -> i64 {
    event_ms + offset_mins as i64 * 60_000
}

/// A series alert's memory between readings (not saved: it starts
/// fresh, and the first reading it sees never fires a new-value alert —
/// only readings that arrive while it watches do).
#[derive(Clone, Debug, Default)]
pub struct SeriesWatch {
    prev: Option<f64>,
    period: Option<String>,
    /// The period a stale alert already fired for, so it says it once
    /// per stopped stretch, not on every check.
    stale_for: Option<String>,
    last_fire: Option<i64>,
    /// A notice held for its offset: due at this time.
    pending: Option<i64>,
}

impl SeriesWatch {
    /// Feeds the series' latest reading: its value, the period it
    /// belongs to (`2026-11`, `2026-12-22`, … with its vintage), and
    /// when the local database last took a reading in. Returns whether
    /// the alert fires now. Call it on a timer as well as on new data,
    /// so stale and delayed notices come due.
    pub fn feed(&mut self, a: &Alert, value: f64, period: &str, updated_ms: i64, now: i64) -> bool {
        if !a.active || a.expired(now) {
            self.pending = None;
            return false;
        }
        // A held notice whose time has come.
        if let Some(due) = self.pending
            && now >= due
        {
            self.pending = None;
            self.prev = Some(value);
            self.period = Some(period.to_string());
            self.last_fire = Some(now);
            return true;
        }
        let new_period = self.period.as_deref() != Some(period);
        let first = self.period.is_none();
        if new_period && !first {
            // Fresh data again: a later stop is a new stretch.
            self.stale_for = None;
        }
        let hit = match &a.condition {
            Condition::Series { op, value: level, .. } => {
                // Only a changed reading is judged, so a recurrent
                // level alert doesn't repeat on every timer tick.
                (new_period || self.prev != Some(value)) && op.test(self.prev.map(|p| (p, *level)), (value, *level))
            }
            Condition::NewValue { .. } => new_period && !first,
            Condition::Stale { hours, .. } => {
                updated_ms > 0
                    && now - updated_ms >= *hours as i64 * 3_600_000
                    && self.stale_for.as_deref() != Some(period)
            }
            _ => false,
        };
        if matches!(a.condition, Condition::Stale { .. }) && hit {
            self.stale_for = Some(period.to_string());
        }
        self.prev = Some(value);
        self.period = Some(period.to_string());
        if !hit {
            return false;
        }
        if a.cooldown_mins > 0
            && self
                .last_fire
                .is_some_and(|t| now - t < a.cooldown_mins as i64 * 60_000)
        {
            return false;
        }
        if a.offset_mins > 0 {
            // Held, not dropped: the timer feed sends it when due. A
            // second hit while one is held doesn't queue another.
            if self.pending.is_none() {
                self.pending = Some(due_at(now, a.offset_mins));
            }
            return false;
        }
        self.last_fire = Some(now);
        true
    }
}

impl SeriesWatch {
    /// Marks a series alert the external watcher already fired, so
    /// this computer does not announce the same reading again.
    pub fn mark_external(&mut self, value: Option<f64>, fired_at: i64, stale: bool) {
        self.last_fire = Some(fired_at);
        self.pending = None;
        if value.is_some() {
            self.prev = value;
        }
        if stale {
            self.stale_for = self.period.clone();
        }
    }
}

/// Fills `{{…}}` placeholders in an alert message.
pub fn fill_message(msg: &str, ticker: &str, exchange: &str, interval: &str, close: f64, time: &str) -> String {
    msg.replace("{{ticker}}", ticker)
        .replace("{{exchange}}", exchange)
        .replace("{{interval}}", interval)
        .replace("{{close}}", &trim(close))
        .replace("{{time}}", time)
        .replace("{{timenow}}", time)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn price_alert(op: Op, freq: Freq, value: f64) -> Alert {
        Alert {
            condition: Condition::Price { op, value },
            freq,
            ..Alert::default()
        }
    }

    #[test]
    fn crossings_need_a_previous_value() {
        assert!(!Op::Crossing.test(None, (11.0, 10.0)));
        assert!(Op::CrossingUp.test(Some((9.0, 10.0)), (11.0, 10.0)));
        assert!(!Op::CrossingDown.test(Some((9.0, 10.0)), (11.0, 10.0)));
        assert!(Op::Crossing.test(Some((11.0, 10.0)), (9.0, 10.0)));
        // Touching the level and leaving on the same side isn't a cross.
        assert!(!Op::Crossing.test(Some((10.0, 10.0)), (10.0, 10.0)));
        assert!(Op::GreaterThan.test(None, (11.0, 10.0)));
        assert!(!Op::LessThan.test(None, (f64::NAN, 10.0)));
    }

    #[test]
    fn once_per_bar_fires_once_in_each_bar() {
        let a = price_alert(Op::GreaterThan, Freq::OncePerBar, 10.0);
        let mut w = Watch::default();
        let fires: Vec<bool> = [(11.0, 0, 0), (12.0, 1, 0), (13.0, 2, 60), (9.0, 3, 120), (14.0, 4, 120)]
            .iter()
            .map(|&(v, t, b)| w.feed(&a, v, 10.0, t, b))
            .collect();
        assert_eq!(fires, vec![true, false, true, false, true]);
    }

    #[test]
    fn bar_close_uses_the_closing_values() {
        let a = price_alert(Op::CrossingUp, Freq::OncePerBarClose, 10.0);
        let mut w = Watch::default();
        // Bar 0 closes at 9, bar 1 pokes above 10 but closes at 9.5, bar 2
        // closes at 11: only bar 2's close crosses.
        let ticks = [(9.0, 0), (10.5, 60), (9.5, 60), (10.2, 120), (11.0, 120), (11.0, 180)];
        let fires: Vec<bool> = ticks
            .iter()
            .enumerate()
            .map(|(i, &(v, b))| w.feed(&a, v, 10.0, i as i64, b))
            .collect();
        assert_eq!(fires, vec![false, false, false, false, false, true]);
    }

    #[test]
    fn every_time_is_throttled_and_expiry_and_pause_stop_it() {
        let mut a = price_alert(Op::GreaterThan, Freq::EveryTime, 10.0);
        let mut w = Watch::default();
        assert!(w.feed(&a, 11.0, 10.0, 0, 0));
        assert!(!w.feed(&a, 11.0, 10.0, 500, 0));
        assert!(w.feed(&a, 11.0, 10.0, 1500, 0));
        a.expires = Some(2000);
        assert!(!w.feed(&a, 11.0, 10.0, 3000, 0));
        a.expires = None;
        a.active = false;
        assert!(!w.feed(&a, 11.0, 10.0, 5000, 0));
    }

    #[test]
    fn line_prices_and_messages() {
        let c = Condition::Line {
            op: Op::Crossing,
            t1: 0,
            p1: 10.0,
            t2: 100,
            p2: 20.0,
            extend: false,
            drawing: None,
        };
        assert_eq!(c.line_price(50), Some(15.0));
        assert_eq!(c.line_price(150), None);
        let ext = Condition::Line {
            op: Op::Crossing,
            t1: 0,
            p1: 10.0,
            t2: 100,
            p2: 20.0,
            extend: true,
            drawing: None,
        };
        assert_eq!(ext.line_price(200), Some(30.0));
        assert_eq!(
            fill_message("{{ticker}} at {{close}}", "BTCUSDT", "BINANCE", "1h", 64210.5, "t"),
            "BTCUSDT at 64210.5"
        );
        assert_eq!(
            Condition::Price {
                op: Op::CrossingUp,
                value: 100.0
            }
            .summary(),
            "Price crossing up 100"
        );
    }

    #[test]
    fn moves_compare_with_the_close_bars_back() {
        let up = Condition::Move {
            dir: Dir::Up,
            pct: 5.0,
            bars: 2,
        };
        // 100 two bars back, 106 now: up 6%.
        let (v, l) = up.move_from(&[90.0, 100.0, 103.0, 106.0]).unwrap();
        assert!((v - 6.0).abs() < 1e-9 && l == 5.0);
        assert!(up.op().unwrap().test(None, (v, l)));
        // Too little history, or no bars back: nothing to compare.
        assert_eq!(up.move_from(&[100.0, 106.0]), None);
        let down = Condition::Move {
            dir: Dir::Down,
            pct: 5.0,
            bars: 1,
        };
        let (v, l) = down.move_from(&[100.0, 94.0]).unwrap();
        assert!(down.op().unwrap().test(None, (v, l)), "down 6% is a 5% fall");
        let (v, l) = down.move_from(&[100.0, 106.0]).unwrap();
        assert!(!down.op().unwrap().test(None, (v, l)), "a rise isn't a fall");
        let either = Condition::Move {
            dir: Dir::Either,
            pct: 5.0,
            bars: 1,
        };
        for to in [94.0, 106.0] {
            let (v, l) = either.move_from(&[100.0, to]).unwrap();
            assert!(either.op().unwrap().test(None, (v, l)), "{to}");
        }
        assert_eq!(either.summary(), "Moving up or down 5% in 1 bar");
        // Fed through a Watch like any alert: once per bar.
        let a = Alert {
            condition: up.clone(),
            freq: Freq::OncePerBar,
            ..Alert::default()
        };
        let mut w = Watch::default();
        assert!(w.feed(&a, 6.0, 5.0, 0, 0));
        assert!(!w.feed(&a, 7.0, 5.0, 1, 0));
        assert!(w.feed(&a, 6.5, 5.0, 2, 60));
    }

    fn series_alert(condition: Condition) -> Alert {
        Alert {
            condition,
            freq: Freq::OncePerBar,
            ..Alert::default()
        }
    }

    #[test]
    fn series_levels_cross_and_do_not_repeat_on_the_same_reading() {
        let a = series_alert(Condition::Series {
            series: "FRED:DGS10".into(),
            label: "US 10-year yield".into(),
            op: Op::CrossingUp,
            value: 4.5,
            coverage: Coverage::PcOnly,
        });
        let mut w = SeriesWatch::default();
        assert!(!w.feed(&a, 4.4, "2026-12-21", 0, 0));
        assert!(w.feed(&a, 4.6, "2026-12-22", 0, 60_000));
        // The same reading on the timer doesn't fire again.
        assert!(!w.feed(&a, 4.6, "2026-12-22", 0, 120_000));
        assert_eq!(a.condition.coverage(), Coverage::PcOnly);
        assert_eq!(a.condition.series_id(), Some("FRED:DGS10"));
    }

    #[test]
    fn new_values_fire_only_for_readings_that_arrive_while_watching() {
        let a = series_alert(Condition::NewValue {
            series: "ECB:DFR".into(),
            label: "ECB deposit facility rate".into(),
            coverage: Coverage::WatcherReady,
        });
        let mut w = SeriesWatch::default();
        assert!(!w.feed(&a, 2.0, "2026-12-01", 0, 0), "the first reading is history");
        assert!(!w.feed(&a, 2.0, "2026-12-01", 0, 60_000));
        assert!(w.feed(&a, 1.75, "2026-12-18", 0, 120_000), "a decision landed");
        assert_eq!(a.condition.coverage(), Coverage::WatcherReady);
    }

    #[test]
    fn stale_data_says_it_once_per_stopped_stretch() {
        let a = series_alert(Condition::Stale {
            series: "ESTAT:HICP_ES".into(),
            label: "Spain inflation".into(),
            hours: 48,
            coverage: Coverage::WatcherReady,
        });
        let mut w = SeriesWatch::default();
        let day = 86_400_000;
        assert!(!w.feed(&a, 2.1, "2026-11", 0, day), "never updated: not judged");
        assert!(!w.feed(&a, 2.1, "2026-11", day, day + 3_600_000));
        assert!(w.feed(&a, 2.1, "2026-11", day, day * 4), "three days without data");
        assert!(!w.feed(&a, 2.1, "2026-11", day, day * 5), "said once");
        assert!(!w.feed(&a, 2.3, "2026-12", day * 5, day * 5), "fresh data");
        assert!(w.feed(&a, 2.3, "2026-12", day * 5, day * 8), "stopped again");
    }

    #[test]
    fn cooldown_quiets_repeats_and_offset_holds_the_notice() {
        let mut a = price_alert(Op::GreaterThan, Freq::EveryTime, 10.0);
        a.cooldown_mins = 30;
        let mut w = Watch::default();
        assert!(w.feed(&a, 11.0, 10.0, 0, 0));
        assert!(!w.feed(&a, 12.0, 10.0, 10 * 60_000, 0), "inside the cooldown");
        assert!(w.feed(&a, 12.0, 10.0, 31 * 60_000, 0));

        // Half an hour before, at it, an hour after.
        assert_eq!(due_at(3_600_000, -30), 1_800_000);
        assert_eq!(due_at(3_600_000, 0), 3_600_000);
        assert_eq!(due_at(3_600_000, 60), 7_200_000);

        let mut a = series_alert(Condition::NewValue {
            series: "FRED:UNRATE".into(),
            label: "US unemployment rate".into(),
            coverage: Coverage::PcOnly,
        });
        a.offset_mins = 60;
        let mut w = SeriesWatch::default();
        assert!(!w.feed(&a, 4.1, "2026-11", 0, 0));
        assert!(!w.feed(&a, 4.2, "2026-12", 0, 60_000), "held for an hour");
        assert!(!w.feed(&a, 4.2, "2026-12", 0, 30 * 60_000));
        assert!(w.feed(&a, 4.2, "2026-12", 0, 61 * 60_000), "due now");
        assert!(!w.feed(&a, 4.2, "2026-12", 0, 62 * 60_000), "and only once");
    }

    #[test]
    fn old_alerts_load_without_a_list() {
        let json = r#"{"id":3,"symbol":"BINANCE:BTCUSDT","condition":{"Price":{"op":"Crossing","value":1.0}}}"#;
        let a: Alert = serde_json::from_str(json).unwrap();
        assert_eq!(a.list, None);
        assert_eq!(a.symbol_ids(), ["BINANCE:BTCUSDT"]);
        // Alerts saved before mobile notifications keep working, quiet.
        assert!(!a.mobile && a.priority == Priority::Normal);
        assert_eq!((a.cooldown_mins, a.offset_mins), (0, 0));
    }
}
