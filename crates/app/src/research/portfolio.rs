//! The person's own portfolio, from the trades they type in: what it's
//! worth, how it has done against the same money in the S&P 500, each
//! position and its share of the risk. The sums are in
//! `opentern_engine::holdings`.
//!
//! It stays in this computer's workspace. Price sources are asked for the
//! symbols, as with a watchlist, never for the amounts.

use super::card;
use super::curve_page::{date_of, nice_step, year_labels};
use crate::app::App;
use crate::dialogs::{Done, Modal, SymbolSearch, form_row, frame};
use crate::i18n::{nt, tr, trf, trm};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, Color32, Id, Layout, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_core::{AssetKind, Bar, Symbol, Timeframe};
use opentern_data::Request;
use opentern_data::curves::day_of;
use opentern_engine::holdings::{self, Closes, Point, Position, Risk, Trade};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SEQ_BASE: u64 = 1 << 43;
const KEPT: &str = "portfolio";
const BAR_H: f32 = 44.0;
const GAP: f32 = 12.0;
const HEAD_H: f32 = 34.0;
const ROW_H: f32 = 30.0;
const DAY_MS: i64 = 86_400_000;
/// What it's compared with.
const BENCH: &str = "AMEX:SPY";
/// A failed download is tried again after this.
const RETRY: Duration = Duration::from_secs(60);
/// And a good one, for the days since.
const AGAIN: Duration = Duration::from_secs(6 * 3600);

const CURRENCIES: [&str; 11] = [
    "EUR", "USD", "GBP", "CHF", "JPY", "INR", "CAD", "AUD", "SEK", "HKD", "BRL",
];

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    base: String,
    #[serde(default)]
    trades: Vec<Trade>,
}

#[derive(Default)]
struct Series {
    closes: Option<Closes>,
    error: Option<String>,
    asked: Option<Instant>,
    waiting: bool,
}

/// One position with what today's price says of it, in the base currency.
struct Row {
    pos: Position,
    price: f64,
    value: f64,
    /// Since the previous close.
    today: Option<f64>,
    /// Its part of the whole's swings.
    risk: Option<f64>,
}

#[derive(Default)]
struct Work {
    rows: Vec<Row>,
    curve: Vec<Point>,
    value: f64,
    cost: f64,
    today: f64,
    realised: f64,
    yearly: Option<f64>,
    risk: Option<Risk>,
    beta: Option<f64>,
    /// Symbols whose prices couldn't be read, and why.
    missing: Vec<(String, String)>,
    loading: bool,
}

#[derive(Default)]
pub struct Portfolio {
    kept: Kept,
    ready: bool,
    series: HashMap<String, Series>,
    /// The trades in the positions' place.
    pub trades: bool,
    version: u64,
    work: Option<((u64, u64), Instant, Arc<Work>)>,
    seq: u64,
}

/// A currency as the exchange rates name it, and how much of it one unit
/// is: London quotes in pence, stablecoins stand for dollars.
fn money(c: &str) -> (String, f64) {
    match c {
        "GBp" | "GBX" => ("GBP".into(), 0.01),
        "ZAc" => ("ZAR".into(), 0.01),
        "ILA" => ("ILS".into(), 0.01),
        c if opentern_engine::paper::same_money(c, "USD") => ("USD".into(), 1.0),
        c => (c.to_uppercase(), 1.0),
    }
}

/// The currency of a stock known only by Yahoo's ending.
fn by_ending(id: &str) -> &'static str {
    match id.rsplit_once('.').map_or("", |(_, e)| e) {
        "MC" | "PA" | "DE" | "F" | "AS" | "MI" | "BR" | "LS" | "HE" | "IR" | "VI" | "AT" => "EUR",
        "L" => "GBp",
        "SW" => "CHF",
        "ST" => "SEK",
        "T" => "JPY",
        "HK" => "HKD",
        "TO" | "V" => "CAD",
        "AX" => "AUD",
        "SA" => "BRL",
        _ => "",
    }
}

impl Portfolio {
    /// What needs a live price: the holdings and their exchange rates.
    pub fn symbols(&self) -> Vec<Symbol> {
        if !self.ready || self.kept.trades.is_empty() {
            return Vec::new();
        }
        self.needs().into_iter().map(|(s, _)| s).collect()
    }

    /// Every series the page is worked out from, and the first day needed.
    fn needs(&self) -> Vec<(Symbol, i64)> {
        let mut out: BTreeMap<String, (Symbol, i64)> = BTreeMap::new();
        let mut add = |s: Symbol, day: i64| {
            let e = out.entry(s.id.clone()).or_insert((s, day));
            e.1 = e.1.min(day);
        };
        let rate = |c: &str| (c != self.kept.base).then(|| Symbol::bare(&format!("FX:{c}{}", self.kept.base)));
        for t in &self.kept.trades {
            add(t.symbol.clone(), t.day);
            if let Some(s) = rate(&money(&t.symbol.currency).0) {
                add(s, t.day);
            }
        }
        if let Some(first) = self.kept.trades.iter().map(|t| t.day).min() {
            add(Symbol::bare(BENCH), first);
            if let Some(s) = rate("USD") {
                add(s, first);
            }
        }
        out.into_values().collect()
    }

    /// Closes with today's live price on top.
    fn closes(&self, id: &str, quotes: &HashMap<String, (f64, f64)>, today: i64) -> Option<Closes> {
        let mut c = self.series.get(id)?.closes.clone()?;
        if let Some((last, _)) = quotes.get(id).filter(|q| q.0.is_finite() && q.0 > 0.0) {
            match c.last_mut() {
                Some(l) if l.0 >= today => l.1 = *last,
                _ => c.push((today, *last)),
            }
        }
        Some(c)
    }

    fn compute(&self, quotes: &HashMap<String, (f64, f64)>, today: i64) -> Work {
        let mut out = Work::default();
        let mut all: HashMap<String, Closes> = HashMap::new();
        for (s, _) in self.needs() {
            match self.closes(&s.id, quotes, today) {
                Some(c) if !c.is_empty() => {
                    all.insert(s.id, c);
                }
                _ => match self.series.get(&s.id).and_then(|x| x.error.clone()) {
                    Some(e) => out.missing.push((s.id, e)),
                    None => out.loading = true,
                },
            }
        }
        let base = &self.kept.base;
        let rate = |c: &str, day: i64| -> Option<f64> {
            let (c, part) = money(c);
            if c == *base {
                return Some(part);
            }
            let r = all.get(&format!("FX:{c}{base}"))?;
            // A trade from before the rates start has the first one.
            Some(part * holdings::at(r, day).or_else(|| r.first().map(|x| x.1))?)
        };
        // A symbol without prices is left out and named, and the rest
        // still adds up.
        let trades: Vec<Trade> = self
            .kept
            .trades
            .iter()
            .filter(|t| all.contains_key(&t.symbol.id) && rate(&t.symbol.currency, t.day).is_some())
            .cloned()
            .collect();
        let bench: Option<Closes> = all.get(BENCH).and_then(|c| {
            c.iter()
                .map(|(d, p)| Some((*d, p * rate("USD", *d)?)))
                .collect::<Option<Closes>>()
        });
        for pos in holdings::positions(&trades, &rate).unwrap_or_default() {
            out.realised += pos.realised;
            let Some(price) = all.get(&pos.symbol.id).and_then(|c| c.last()).map(|x| x.1) else {
                continue;
            };
            let fx = rate(&pos.symbol.currency, today).unwrap_or(0.0);
            if pos.qty <= 0.0 {
                continue;
            }
            let value = pos.qty * price * fx;
            let moved = quotes
                .get(&pos.symbol.id)
                .filter(|q| q.0.is_finite() && q.1.is_finite() && q.1 > 0.0)
                .map(|q| pos.qty * (q.0 - q.1) * fx);
            out.value += value;
            out.cost += pos.cost;
            out.today += moved.unwrap_or(0.0);
            out.rows.push(Row {
                pos,
                price,
                value,
                today: moved,
                risk: None,
            });
        }
        out.rows.sort_by(|a, b| b.value.total_cmp(&a.value));
        let held: Vec<(f64, Closes)> = out
            .rows
            .iter()
            .filter_map(|r| {
                let c = all.get(&r.pos.symbol.id)?;
                let c = c
                    .iter()
                    .filter(|x| x.0 >= today - 400)
                    .map(|(d, p)| Some((*d, p * rate(&r.pos.symbol.currency, *d)?)))
                    .collect::<Option<Closes>>()?;
                Some((r.value, c))
            })
            .collect();
        if held.len() == out.rows.len()
            && let Some((shares, beta)) = holdings::shares(&held, bench.as_ref(), today)
        {
            for (r, s) in out.rows.iter_mut().zip(shares) {
                r.risk = Some(s);
            }
            out.beta = beta;
        }
        out.curve = holdings::curve(&trades, &all, &rate, bench.as_ref()).unwrap_or_default();
        out.risk = holdings::risk(&out.curve);
        let flows: Vec<(i64, f64)> = out
            .curve
            .iter()
            .scan(0.0, |before, p| {
                let f = p.put_in - *before;
                *before = p.put_in;
                Some((p.day, f))
            })
            .filter(|f| f.1 != 0.0)
            .collect();
        out.yearly = holdings::yearly(&flows, out.value, today);
        out
    }
}

fn today() -> i64 {
    crate::alerts::now_ms().div_euclid(DAY_MS)
}

fn day_text(day: i64) -> String {
    date_of(day).map_or_else(String::new, |d| super::macro_page::day(&d.to_string()))
}

fn minus(s: String) -> String {
    s.replacen('-', "\u{2212}", 1)
}

/// "€1,234.50"; cents only while they matter.
fn cash(v: f64, base: &str) -> String {
    let sign = match base {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "JPY" => "¥",
        "INR" => "₹",
        _ => "",
    };
    let n = crate::format::grouped(v.abs(), if v.abs() < 100_000.0 { 2 } else { 0 });
    let m = if v < 0.0 && n.chars().any(|c| ('1'..='9').contains(&c)) {
        "\u{2212}"
    } else {
        ""
    };
    if sign.is_empty() {
        format!("{m}{n} {base}")
    } else {
        format!("{m}{sign}{n}")
    }
}

fn signed(v: f64, base: &str) -> String {
    let s = cash(v, base);
    if v > 0.0 { format!("+{s}") } else { s }
}

fn percent(v: f64) -> String {
    minus(format!("{:.1}%", v * 100.0))
}

fn signed_percent(v: f64) -> String {
    let s = percent(v);
    if v > 0.0 { format!("+{s}") } else { s }
}

/// A quantity or a price without needless zeros.
fn plain(v: f64) -> String {
    let d = if v.abs() >= 1000.0 {
        2
    } else if v.abs() >= 1.0 {
        4
    } else {
        8
    };
    let s = crate::format::grouped(v, d);
    match s.contains('.') {
        true => s.trim_end_matches('0').trim_end_matches('.').to_string(),
        false => s,
    }
}

fn kind_text(k: AssetKind) -> &'static str {
    match k {
        AssetKind::Crypto => nt!("Crypto"),
        AssetKind::Stock => nt!("Stocks"),
        AssetKind::Fund => nt!("Funds"),
        AssetKind::Index => nt!("Indices"),
        AssetKind::Forex => nt!("Forex"),
        AssetKind::Futures | AssetKind::Commodity => nt!("Futures"),
    }
}

impl App {
    fn portfolio_load(&mut self) {
        if self.research.portfolio.ready {
            return;
        }
        let p = &mut self.research.portfolio;
        p.ready = true;
        p.kept = self
            .store
            .value(KEPT)
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if p.kept.base.is_empty() {
            use crate::i18n::Lang;
            let euro = matches!(crate::i18n::current(), Lang::Spanish | Lang::German | Lang::French);
            p.kept.base = if euro { "EUR" } else { "USD" }.into();
        }
        if !p.kept.trades.is_empty() {
            self.subscribe_quotes();
        }
    }

    fn portfolio_changed(&mut self) {
        self.research.portfolio.version += 1;
        if let Ok(s) = serde_json::to_string(&self.research.portfolio.kept) {
            let _ = self.store.set_value(KEPT, &s);
        }
        self.subscribe_quotes();
    }

    /// Asks for the daily closes that aren't here yet.
    fn portfolio_want(&mut self) {
        let today = today();
        for (s, first) in self.research.portfolio.needs() {
            let p = &mut self.research.portfolio;
            let e = p.series.entry(s.id.clone()).or_default();
            let covers = e.closes.is_some();
            let due = match e.asked {
                None => true,
                Some(at) if e.waiting => at.elapsed() > RETRY,
                Some(at) => at.elapsed() > if covers { AGAIN } else { RETRY },
            };
            if !due {
                continue;
            }
            e.asked = Some(Instant::now());
            e.waiting = true;
            p.seq += 1;
            let seq = SEQ_BASE + p.seq;
            self.hub.send(Request::Fetch {
                seq,
                symbol: s,
                tf: Timeframe::parse("1D").expect("valid"),
                // A year at least, for the risk.
                count: (today - first + 30).clamp(420, 15_000) as usize,
            });
        }
    }

    pub(crate) fn portfolio_fetched(&mut self, id: &str, result: Result<Vec<Bar>, String>) {
        let p = &mut self.research.portfolio;
        let e = p.series.entry(id.to_string()).or_default();
        e.waiting = false;
        match result {
            Ok(bars) if !bars.is_empty() => {
                e.error = None;
                e.closes = Some(
                    bars.iter()
                        .filter(|b| b.close.is_finite() && b.close > 0.0)
                        .map(|b| (b.time.div_euclid(DAY_MS), b.close))
                        .collect(),
                );
            }
            Ok(_) => e.error = Some(nt!("No daily prices for it").into()),
            Err(m) => e.error = Some(m),
        }
        p.version += 1;
    }

    /// The figures, worked out again when a trade, the history or a price
    /// changes, at most once a second.
    fn portfolio_work(&mut self) -> Arc<Work> {
        use std::hash::{Hash, Hasher};
        let today = today();
        let p = &self.research.portfolio;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        today.hash(&mut h);
        for (s, _) in p.needs() {
            if let Some(q) = self.quotes.get(&s.id) {
                (q.0.to_bits(), q.1.to_bits()).hash(&mut h);
            }
        }
        let key = (p.version, h.finish());
        if let Some((k, at, w)) = &p.work
            && (*k == key || (k.0 == key.0 && at.elapsed() < Duration::from_secs(1)))
        {
            return w.clone();
        }
        let w = Arc::new(p.compute(&self.quotes, today));
        self.research.portfolio.work = Some((key, Instant::now(), w.clone()));
        w
    }

    pub(crate) fn open_trade_form(&mut self, of: Option<Trade>) {
        let form = TradeForm::new(of);
        self.modal = Some(Modal::Holding(Box::new(form)));
    }

    pub(super) fn portfolio_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.portfolio_load();
        self.portfolio_want();
        let area = ui.max_rect();
        if self.research.portfolio.kept.trades.is_empty() {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area));
            c.add_space(area.height() * 0.3);
            w::empty_state(&mut c, t, ph::WALLET, tr("Add what you own to see how it does"));
            c.add_space(10.0);
            c.vertical_centered(|ui| {
                if w::primary(ui, tr("Add a trade")).clicked() {
                    self.open_trade_form(None);
                }
            });
            return;
        }
        let work = self.portfolio_work();
        let bar = Rect::from_min_size(area.min, vec2(area.width(), BAR_H));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(bar.intersect(ui.clip_rect()));
        self.portfolio_bar(&mut c, t, &work);
        let body = Rect::from_min_max(pos2(area.left() + 10.0, bar.bottom()), area.max);
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        egui::ScrollArea::vertical()
            .id_salt("portfolio")
            .auto_shrink([false; 2])
            .show(&mut c, |ui| self.portfolio_body(ui, t, &work));
    }

    fn portfolio_bar(&mut self, ui: &mut Ui, t: &Theme, work: &Work) {
        let p = &mut self.research.portfolio;
        let views = [(false, tr("Positions")), (true, tr("Trades"))];
        w::segmented(ui, t, &mut p.trades, &views);
        ui.add_space(4.0);
        let mut base = p.kept.base.clone();
        w::combo("portfolio-base")
            .selected_text(base.clone())
            .width(80.0)
            .show_ui(ui, |ui| {
                for c in CURRENCIES {
                    w::option_value(ui, &mut base, c.to_string(), c);
                }
            });
        let rebased = base != p.kept.base;
        p.kept.base = base;
        if rebased {
            self.portfolio_changed();
        }
        if w::bar_button(ui, t, Some(ph::PLUS), tr("Add a trade"), "", false).clicked() {
            self.open_trade_form(None);
        }
        if work.loading {
            ui.add(egui::Spinner::new().size(14.0).color(t.text3));
        }
        if !work.missing.is_empty() {
            let names: Vec<&str> = work
                .missing
                .iter()
                .map(|(id, _)| id.split_once(':').map_or(id.as_str(), |x| x.1))
                .collect();
            let why: Vec<String> = work.missing.iter().map(|(id, e)| format!("{id}: {}", trm(e))).collect();
            ui.label(
                egui::RichText::new(trf!("Not counted: {}", names.join(", ")))
                    .font(theme::regular(12.5))
                    .color(t.warn),
            )
            .on_hover_text(why.join("\n"));
        }
    }

    fn portfolio_body(&mut self, ui: &mut Ui, t: &Theme, work: &Work) {
        let base = self.research.portfolio.kept.base.clone();
        let width = ui.available_width() - 10.0;
        let top = ui.cursor().min;
        let mut y = top.y;
        let gain = work.value - work.cost;
        let whole = work.curve.last().map(|p| p.index - 1.0);
        let dash = || "—".to_string();
        let up = crate::strategy::tone;
        let figures: [(&str, String, Color32, &str); 8] = [
            (tr("Value"), cash(work.value, &base), t.text, ""),
            (tr("Today"), signed(work.today, &base), up(t, work.today), ""),
            (
                tr("Unrealised gain"),
                format!(
                    "{} ({})",
                    signed(gain, &base),
                    signed_percent(if work.cost > 0.0 { gain / work.cost } else { 0.0 })
                ),
                up(t, gain),
                "",
            ),
            (
                tr("Realised gain"),
                signed(work.realised, &base),
                up(t, work.realised),
                nt!("What was sold, the oldest units first"),
            ),
            (
                tr("Return"),
                whole.map_or_else(dash, signed_percent),
                up(t, whole.unwrap_or(0.0)),
                nt!(
                    "Since the first trade, without counting money put in or taken out as a gain. Dividends aren't included."
                ),
            ),
            (
                tr("Yearly return on your money"),
                work.yearly.map_or_else(dash, signed_percent),
                up(t, work.yearly.unwrap_or(0.0)),
                nt!("Counts when each amount went in and out"),
            ),
            (
                tr("Volatility"),
                work.risk.map_or_else(dash, |r| percent(r.volatility)),
                t.text,
                nt!("How much the return swings in a year"),
            ),
            (
                tr("Deepest fall"),
                work.risk.map_or_else(dash, |r| percent(-r.fall)),
                t.text,
                nt!("From a high to the low after it"),
            ),
        ];
        let cols = if width > 1200.0 { 8 } else { 4 };
        let r = Rect::from_min_size(pos2(top.x, y), vec2(width, 58.0 * (8 / cols) as f32));
        card(ui, t, r);
        let w1 = r.width() / cols as f32;
        for (i, (label, value, col, tip)) in figures.iter().enumerate() {
            let at = Rect::from_min_size(
                pos2(r.left() + (i % cols) as f32 * w1, r.top() + (i / cols) as f32 * 56.0),
                vec2(w1, 58.0),
            );
            let resp = ui.interact(at, ui.id().with(("figure", i)), Sense::hover());
            let line = |ui: &Ui, dy: f32, s: &str, font, col| {
                super::clipped(
                    ui,
                    pos2(at.left() + 14.0, at.top() + dy),
                    Align2::LEFT_CENTER,
                    s,
                    font,
                    col,
                    w1 - 18.0,
                )
            };
            let cut = line(ui, 18.0, label, theme::regular(11.5), t.text3);
            let cut = line(ui, 39.0, value, theme::semibold(14.0), *col) || cut;
            let mut tips = Vec::new();
            if cut {
                tips.push(format!("{label}: {value}"));
            }
            if !tip.is_empty() {
                tips.push(tr(tip).to_string());
            }
            if !tips.is_empty() {
                resp.on_hover_text(tips.join("\n"));
            }
        }
        y = r.bottom() + GAP;

        // How it went, and what it's made of.
        let side = width > 900.0;
        let mix_w = if side { 280.0 } else { width };
        let chart_w = if side { width - mix_w - GAP } else { width };
        let r = Rect::from_min_size(pos2(top.x, y), vec2(chart_w, 250.0));
        chart(ui, t, r, &work.curve, &base);
        if side {
            let at = pos2(r.right() + GAP, y);
            mix(ui, t, Rect::from_min_size(at, vec2(mix_w, 250.0)), work);
        }
        y = r.bottom() + GAP;

        let mut edit = None;
        let mut open = None;
        if self.research.portfolio.trades {
            y = self.trades_table(ui, t, pos2(top.x, y), width, &mut edit);
        } else {
            y = positions_table(ui, t, pos2(top.x, y), width, work, &base, &mut open);
        }
        if !side {
            let r = Rect::from_min_size(pos2(top.x, y + GAP), vec2(mix_w, mix_height(work)));
            mix(ui, t, r, work);
            y = r.bottom();
        }
        ui.allocate_rect(Rect::from_min_max(top, pos2(top.x + width, y + 10.0)), Sense::hover());
        if let Some(e) = edit {
            self.open_trade_form(Some(e));
        }
        if let Some(s) = open {
            self.open_symbol_synced(s);
        }
    }

    /// Every trade, newest first; a click edits one.
    fn trades_table(&mut self, ui: &mut Ui, t: &Theme, at: Pos2, width: f32, edit: &mut Option<Trade>) -> f32 {
        let p = &self.research.portfolio;
        let mut all: Vec<&Trade> = p.kept.trades.iter().collect();
        all.sort_by_key(|x| (-x.day, std::cmp::Reverse(x.id)));
        let r = Rect::from_min_size(at, vec2(width, HEAD_H + all.len() as f32 * ROW_H + 8.0));
        card(ui, t, r);
        let painter = ui.painter().clone();
        let right = r.right() - 14.0;
        let step = ((width - 330.0) / 4.0).clamp(80.0, 150.0);
        let x = |i: usize| right - step * (3 - i) as f32;
        let heads = [tr("Units"), tr("Price"), tr("Commission"), tr("Amount")];
        let y = r.top() + HEAD_H / 2.0;
        painter.text(
            pos2(r.left() + 14.0, y),
            Align2::LEFT_CENTER,
            tr("Date"),
            theme::regular(11.5),
            t.text3,
        );
        for (i, h) in heads.iter().enumerate() {
            painter.text(pos2(x(i), y), Align2::RIGHT_CENTER, *h, theme::regular(11.5), t.text3);
        }
        for (k, tr_) in all.iter().enumerate() {
            let line = Rect::from_min_size(
                pos2(r.left() + 1.0, r.top() + HEAD_H + k as f32 * ROW_H),
                vec2(width - 2.0, ROW_H),
            );
            let mut resp = ui
                .interact(line, ui.id().with(("trade", tr_.id)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.hovered() {
                painter.rect_filled(line, 0, t.hover_wash());
            }
            let y = line.center().y;
            let text = |x: f32, align, s: String, font, col| painter.text(pos2(x, y), align, s, font, col);
            text(
                line.left() + 13.0,
                Align2::LEFT_CENTER,
                day_text(tr_.day),
                theme::regular(12.5),
                t.text2,
            );
            let buy = tr_.qty > 0.0;
            text(
                line.left() + 113.0,
                Align2::LEFT_CENTER,
                if buy { tr("Buy") } else { tr("Sell") }.to_string(),
                theme::medium(12.5),
                if buy { t.pos } else { t.neg },
            );
            super::clipped(
                ui,
                pos2(line.left() + 175.0, y),
                Align2::LEFT_CENTER,
                tr_.symbol.ticker(),
                theme::semibold(12.5),
                t.text,
                x(0) - 70.0 - line.left() - 175.0,
            );
            // Typed before a split, the closes (split-adjusted) are far off.
            let close = p
                .series
                .get(&tr_.symbol.id)
                .and_then(|s| holdings::at(s.closes.as_ref()?, tr_.day));
            let odd = close.filter(|c| !(0.7..1.4).contains(&(tr_.price / c)));
            let g = text(
                x(1),
                Align2::RIGHT_CENTER,
                format!("{} {}", plain(tr_.price), tr_.symbol.currency),
                theme::regular(12.5),
                t.text,
            );
            if let Some(c) = odd {
                w::paint_icon(&painter, pos2(g.left() - 14.0, y), ph::WARNING, 13.0, t.warn);
                resp = resp.on_hover_text(trf!(
                    "It closed at {} that day. If it has split since, type the units and the price as they'd be after the split.",
                    plain(c)
                ));
            }
            let own = tr_.qty.abs() * tr_.price;
            text(
                x(0),
                Align2::RIGHT_CENTER,
                plain(tr_.qty.abs()),
                theme::regular(12.5),
                t.text,
            );
            text(
                x(2),
                Align2::RIGHT_CENTER,
                plain(tr_.fee),
                theme::regular(12.5),
                t.text2,
            );
            text(
                x(3),
                Align2::RIGHT_CENTER,
                crate::format::grouped(own, 2),
                theme::regular(12.5),
                t.text,
            );
            if resp.clicked() {
                *edit = Some((*tr_).clone());
            }
        }
        r.bottom()
    }
}

/// The value day by day, what was put in, and the same money in the
/// S&P 500.
fn chart(ui: &mut Ui, t: &Theme, r: Rect, c: &[Point], base: &str) {
    card(ui, t, r);
    let resp = ui.interact(r, ui.id().with("portfolio-chart"), Sense::hover());
    let p = ui.painter().clone();
    let blue = theme::rgb(0x5B8DEF);
    let bench = c.iter().any(|q| q.bench.is_some());
    type Of = fn(&Point) -> Option<f64>;
    let mut lines: Vec<(&str, Color32, Of)> = vec![
        (tr("Value"), t.accent, |q| Some(q.value)),
        (tr("Put in"), t.text3, |q| Some(q.put_in)),
    ];
    if bench {
        lines.push((tr("The same money in the S&P 500"), blue, |q| q.bench));
    }
    let ly = r.top() + HEAD_H / 2.0 + 1.0;
    let mut x = r.left() + 14.0;
    for (name, col, _) in &lines {
        p.line_segment([pos2(x, ly), pos2(x + 14.0, ly)], Stroke::new(2.0, *col));
        x = p
            .text(
                pos2(x + 20.0, ly),
                Align2::LEFT_CENTER,
                *name,
                theme::medium(12.0),
                t.text2,
            )
            .right()
            + 18.0;
    }
    let plot = Rect::from_min_max(
        pos2(r.left() + 62.0, r.top() + HEAD_H + 6.0),
        pos2(r.right() - 16.0, r.bottom() - 28.0),
    );
    let (Some(first), Some(last)) = (c.first(), c.last()) else {
        return;
    };
    if first.day == last.day {
        p.text(
            plot.center(),
            Align2::CENTER_CENTER,
            tr("The line starts tomorrow"),
            theme::regular(12.5),
            t.text3,
        );
        return;
    }
    let (lo, hi) = c
        .iter()
        .flat_map(|q| lines.iter().filter_map(move |l| (l.2)(q)))
        .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let step = nice_step((hi - lo).max(hi.abs() * 0.01).max(1.0), 4.0);
    let (lo, hi) = ((lo / step).floor() * step, (hi / step).ceil() * step);
    let hi = if hi <= lo { lo + step } else { hi };
    let fx = |d: i64| plot.left() + plot.width() * (d - first.day) as f32 / (last.day - first.day) as f32;
    let fy = |v: f64| plot.bottom() - plot.height() * ((v - lo) / (hi - lo)) as f32;
    let mut v = lo;
    while v <= hi + step * 0.01 {
        p.line_segment(
            [pos2(plot.left(), fy(v)), pos2(plot.right(), fy(v))],
            Stroke::new(1.0, t.border),
        );
        p.text(
            pos2(plot.left() - 8.0, fy(v)),
            Align2::RIGHT_CENTER,
            minus(crate::format::compact(v)),
            theme::regular(11.0),
            t.text3,
        );
        v += step;
    }
    if last.day - first.day > 500 {
        year_labels(&p, t, plot, first.day, last.day);
    } else {
        for (k, align) in [
            (0.0, Align2::LEFT_TOP),
            (0.5, Align2::CENTER_TOP),
            (1.0, Align2::RIGHT_TOP),
        ] {
            let d = first.day + ((last.day - first.day) as f64 * k) as i64;
            p.text(
                pos2(fx(d), plot.bottom() + 6.0),
                align,
                day_text(d),
                theme::regular(11.0),
                t.text3,
            );
        }
    }
    // One point per pixel is enough; the last always.
    let every = (c.len() / plot.width().max(1.0) as usize).max(1);
    for (i, (_, col, of)) in lines.iter().enumerate().rev() {
        let pts: Vec<Pos2> = c
            .iter()
            .enumerate()
            .filter(|(k, _)| k % every == 0 || k + 1 == c.len())
            .filter_map(|(_, q)| Some(pos2(fx(q.day), fy(of(q)?))))
            .collect();
        p.add(egui::Shape::line(
            pts,
            Stroke::new(if i == 0 { 2.0 } else { 1.4 }, *col),
        ));
    }
    let Some(at) = resp.hover_pos().filter(|q| plot.expand(8.0).contains(*q)) else {
        return;
    };
    let day = first.day + ((at.x - plot.left()) / plot.width() * (last.day - first.day) as f32).round() as i64;
    let i = c.partition_point(|q| q.day <= day).saturating_sub(1);
    let q = c[i];
    p.line_segment(
        [pos2(fx(q.day), plot.top()), pos2(fx(q.day), plot.bottom())],
        Stroke::new(1.0, t.text3),
    );
    resp.on_hover_ui_at_pointer(|ui| {
        ui.label(
            egui::RichText::new(day_text(q.day))
                .font(theme::medium(13.0))
                .color(t.text),
        );
        for (name, col, of) in &lines {
            if let Some(v) = of(&q) {
                ui.label(
                    egui::RichText::new(format!("{name}  {}", cash(v, base)))
                        .font(theme::regular(12.0))
                        .color(*col),
                );
            }
        }
        ui.label(
            egui::RichText::new(format!("{}  {}", tr("Return"), signed_percent(q.index - 1.0)))
                .font(theme::regular(12.0))
                .color(t.text2),
        );
    });
}

/// Shares of the whole by what each thing is and by its currency, and how
/// it moves with the S&P 500.
fn slices(work: &Work) -> Vec<(&'static str, Vec<(String, f64)>)> {
    let by = |of: &dyn Fn(&Row) -> String| -> Vec<(String, f64)> {
        let mut m: BTreeMap<String, f64> = BTreeMap::new();
        for r in &work.rows {
            *m.entry(of(r)).or_default() += r.value / work.value.max(f64::MIN_POSITIVE);
        }
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(4);
        v
    };
    vec![
        (nt!("By type"), by(&|r| tr(kind_text(r.pos.symbol.kind)).to_string())),
        (nt!("By currency"), by(&|r| money(&r.pos.symbol.currency).0)),
    ]
}

fn mix_height(work: &Work) -> f32 {
    let rows: usize = slices(work).iter().map(|s| s.1.len()).sum();
    2.0 * 26.0 + rows as f32 * 19.0 + 44.0
}

fn mix(ui: &mut Ui, t: &Theme, r: Rect, work: &Work) {
    card(ui, t, r);
    let p = ui.painter().clone();
    let (left, right) = (r.left() + 14.0, r.right() - 14.0);
    let mut y = r.top() + 8.0;
    for (title, rows) in slices(work) {
        p.text(
            pos2(left, y + 10.0),
            Align2::LEFT_CENTER,
            tr(title),
            theme::semibold(12.5),
            t.text,
        );
        y += 24.0;
        for (name, share) in rows {
            let c = y + 8.0;
            super::clipped(
                ui,
                pos2(left, c),
                Align2::LEFT_CENTER,
                &name,
                theme::regular(12.0),
                t.text2,
                84.0,
            );
            let track = Rect::from_min_max(pos2(left + 92.0, c - 2.5), pos2(right - 52.0, c + 2.5));
            p.rect_filled(track, 2.5, t.border);
            let mut fill = track;
            fill.set_width(track.width() * share.clamp(0.0, 1.0) as f32);
            p.rect_filled(fill, 2.5, t.accent);
            p.text(
                pos2(right, c),
                Align2::RIGHT_CENTER,
                percent(share),
                theme::regular(12.0),
                t.text,
            );
            y += 19.0;
        }
        y += 4.0;
    }
    if let Some(b) = work.beta {
        let line = Rect::from_min_max(pos2(left, r.bottom() - 30.0), pos2(right, r.bottom() - 8.0));
        let resp = ui.interact(line, ui.id().with("beta"), Sense::hover());
        p.text(
            line.left_center(),
            Align2::LEFT_CENTER,
            tr("Beta to the S&P 500"),
            theme::regular(12.0),
            t.text2,
        );
        p.text(
            line.right_center(),
            Align2::RIGHT_CENTER,
            minus(format!("{b:.2}")),
            theme::semibold(12.5),
            t.text,
        );
        resp.on_hover_text(tr(
            "How far today's holdings have moved for each 1% of the index, over the last year",
        ));
    }
}

/// What's held, biggest first. The columns that don't fit are left out
/// from the least needed.
fn positions_table(
    ui: &mut Ui,
    t: &Theme,
    at: Pos2,
    width: f32,
    work: &Work,
    base: &str,
    open: &mut Option<Symbol>,
) -> f32 {
    #[derive(Clone, Copy, PartialEq)]
    enum Col {
        Units,
        Paid,
        Price,
        Value,
        Weight,
        Today,
        Gain,
        Percent,
        Risk,
    }
    let all = [
        (Col::Units, tr("Units"), 5),
        (Col::Paid, tr("Average paid"), 6),
        (Col::Price, tr("Price"), 3),
        (Col::Value, tr("Value"), 0),
        (Col::Weight, tr("Weight"), 2),
        (Col::Today, tr("Today"), 7),
        (Col::Gain, tr("Gain"), 1),
        (Col::Percent, tr("Gain %"), 4),
        (Col::Risk, tr("Share of the risk"), 8),
    ];
    let fit = (((width - 150.0) / 98.0).floor() as usize).clamp(3, all.len());
    let cols: Vec<_> = all.iter().filter(|c| c.2 < fit).collect();
    let step = ((width - 164.0) / cols.len() as f32).min(130.0);
    let r = Rect::from_min_size(at, vec2(width, HEAD_H + work.rows.len() as f32 * ROW_H + 8.0));
    card(ui, t, r);
    let p = ui.painter().clone();
    let right = r.right() - 14.0;
    let x = |i: usize| right - step * (cols.len() - 1 - i) as f32;
    let y = r.top() + HEAD_H / 2.0;
    for (i, (_, name, _)) in cols.iter().enumerate() {
        super::clipped(
            ui,
            pos2(x(i), y),
            Align2::RIGHT_CENTER,
            name,
            theme::regular(11.5),
            t.text3,
            step - 8.0,
        );
    }
    let up = crate::strategy::tone;
    for (k, row) in work.rows.iter().enumerate() {
        let line = Rect::from_min_size(
            pos2(r.left() + 1.0, r.top() + HEAD_H + k as f32 * ROW_H),
            vec2(width - 2.0, ROW_H),
        );
        let s = &row.pos.symbol;
        let resp = ui
            .interact(line, ui.id().with(("position", &s.id)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            p.rect_filled(line, 0, t.hover_wash());
        }
        let y = line.center().y;
        super::clipped(
            ui,
            pos2(line.left() + 13.0, y),
            Align2::LEFT_CENTER,
            s.ticker(),
            theme::semibold(13.0),
            t.text,
            x(0) - step - line.left() + 10.0,
        );
        let gain = row.value - row.pos.cost;
        for (i, (c, ..)) in cols.iter().enumerate() {
            let (text, col) = match c {
                Col::Units => (plain(row.pos.qty), t.text),
                Col::Paid => (plain(row.pos.avg), t.text2),
                Col::Price => (plain(row.price), t.text),
                Col::Value => (cash(row.value, base), t.text),
                Col::Weight => (percent(row.value / work.value.max(f64::MIN_POSITIVE)), t.text2),
                Col::Today => (
                    row.today.map_or("—".into(), |v| signed(v, base)),
                    up(t, row.today.unwrap_or(0.0)),
                ),
                Col::Gain => (signed(gain, base), up(t, gain)),
                Col::Percent => (
                    signed_percent(if row.pos.cost > 0.0 { gain / row.pos.cost } else { 0.0 }),
                    up(t, gain),
                ),
                Col::Risk => (row.risk.map_or("—".into(), percent), t.text2),
            };
            p.text(pos2(x(i), y), Align2::RIGHT_CENTER, text, theme::regular(12.5), col);
        }
        let name = if s.description.is_empty() {
            &s.id
        } else {
            &s.description
        };
        if resp
            .on_hover_text(format!("{name}\n{}", trf!("Units and prices in {}", s.currency)))
            .clicked()
        {
            *open = Some(s.clone());
        }
    }
    r.bottom()
}

/// "Add a trade", or an old one to change.
pub struct TradeForm {
    /// The one being changed.
    id: Option<u64>,
    pub symbol: Option<Symbol>,
    currency: String,
    sell: bool,
    date: String,
    pub qty: f64,
    pub price: f64,
    fee: f64,
    picking: Option<Box<SymbolSearch>>,
}

impl TradeForm {
    fn new(of: Option<Trade>) -> TradeForm {
        let date = |d: i64| date_of(d).map_or_else(String::new, |d| d.to_string());
        match of {
            Some(t) => TradeForm {
                id: Some(t.id),
                currency: t.symbol.currency.clone(),
                symbol: Some(t.symbol),
                sell: t.qty < 0.0,
                date: date(t.day),
                qty: t.qty.abs(),
                price: t.price,
                fee: t.fee,
                picking: None,
            },
            None => TradeForm {
                id: None,
                symbol: None,
                currency: String::new(),
                sell: false,
                date: date(today()),
                qty: 0.0,
                price: 0.0,
                fee: 0.0,
                picking: Some(Box::new(SymbolSearch::for_input())),
            },
        }
    }

    pub fn show(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) -> Done {
        if let Some(search) = &mut self.picking {
            let back = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            let done = search.show(ui, app, t);
            if let Some(s) = search.picked.take() {
                self.picking = None;
                self.take_symbol(app, s);
            } else if back || matches!(done, Done::Close) {
                self.picking = None;
                if self.symbol.is_none() {
                    return Done::Close;
                }
            }
            return Done::Keep;
        }
        let mut done = Done::Keep;
        let title = if self.id.is_some() {
            tr("Edit trade")
        } else {
            tr("Add a trade")
        };
        if frame(ui, t, title, 420.0, |ui| {
            form_row(ui, t, tr("Symbol"), |ui| {
                let name = self.symbol.as_ref().map_or("—", |s| s.ticker()).to_string();
                if w::secondary(ui, &name).clicked() {
                    self.picking = Some(Box::new(SymbolSearch::for_input()));
                }
            });
            form_row(ui, t, tr("Side"), |ui| {
                w::segmented(ui, t, &mut self.sell, &[(false, tr("Buy")), (true, tr("Sell"))]);
            });
            form_row(ui, t, tr("Date"), |ui| {
                ui.add(w::field(&mut self.date).desired_width(110.0).hint_text("2026-01-31"));
                let now = self.date.trim().parse().ok();
                if let Some(d) = w::date_picker(ui, t, Id::new("trade-date"), now) {
                    self.date = d.to_string();
                }
            });
            let number = |ui: &mut Ui, v: &mut f64, places: usize| {
                ui.add(
                    egui::DragValue::new(v)
                        .speed(0.1)
                        .range(0.0..=1e12)
                        .max_decimals(places)
                        .custom_parser(|s| w::typed_number(s, None)),
                );
            };
            form_row(ui, t, tr("Units"), |ui| number(ui, &mut self.qty, 8));
            form_row(ui, t, tr("Price"), |ui| {
                number(ui, &mut self.price, 8);
                w::combo("trade-currency")
                    .selected_text(self.currency.clone())
                    .width(80.0)
                    .show_ui(ui, |ui| {
                        for c in CURRENCIES.into_iter().chain(["GBp", "USDT"]) {
                            w::option_value(ui, &mut self.currency, c.to_string(), c);
                        }
                    });
            });
            form_row(ui, t, tr("Commission"), |ui| number(ui, &mut self.fee, 4));
            let trade = self.trade();
            let sold = trade.as_ref().is_some_and(|x| app.would_oversell(x));
            if sold {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(tr("That's more than you held on that day."))
                        .color(t.warn)
                        .size(12.0),
                );
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if let Some(id) = self.id
                    && w::button(ui, w::Kind::Danger, true, None, tr("Delete")).clicked()
                {
                    app.research.portfolio.kept.trades.retain(|x| x.id != id);
                    app.portfolio_changed();
                    done = Done::Close;
                }
                ui.add_space((ui.available_width() - 170.0).max(0.0));
                if w::secondary(ui, tr("Cancel")).clicked() {
                    done = Done::Close;
                }
                let ok = trade.is_some() && !sold;
                if w::button(ui, w::Kind::Primary, ok, None, tr("Save")).clicked()
                    && let Some(x) = trade
                {
                    app.keep_trade(x);
                    done = Done::Close;
                }
            });
        }) {
            done = Done::Close;
        }
        done
    }

    fn take_symbol(&mut self, app: &App, s: Symbol) {
        let known = [s.currency.clone(), app.currency_of(&s.id), by_ending(&s.id).to_string()];
        self.currency = known
            .into_iter()
            .find(|c| !c.is_empty())
            .unwrap_or_else(|| app.research.portfolio.kept.base.clone());
        if self.price == 0.0
            && let Some(p) = app.last_price(&s.id)
        {
            self.price = p;
        }
        self.symbol = Some(s);
    }

    /// What's typed, when it's all there.
    fn trade(&self) -> Option<Trade> {
        let day = day_of(self.date.trim()).filter(|d| *d <= today() && *d > 0)?;
        let mut symbol = self.symbol.clone()?;
        symbol.currency = self.currency.clone();
        (self.qty > 0.0 && self.price > 0.0).then(|| Trade {
            id: self.id.unwrap_or(0),
            symbol,
            day,
            qty: if self.sell { -self.qty } else { self.qty },
            price: self.price,
            fee: self.fee,
        })
    }
}

impl App {
    /// The trades with this one in, or in the place of the one it changes.
    fn with_trade(&self, t: &Trade) -> Vec<Trade> {
        let mut all = self.research.portfolio.kept.trades.clone();
        match all.iter_mut().find(|x| x.id == t.id) {
            Some(x) => *x = t.clone(),
            None => all.push(t.clone()),
        }
        all
    }

    fn would_oversell(&self, t: &Trade) -> bool {
        holdings::oversold(&self.with_trade(t))
    }

    pub(crate) fn keep_trade(&mut self, mut t: Trade) {
        self.portfolio_load();
        if t.id == 0 {
            t.id = self
                .research
                .portfolio
                .kept
                .trades
                .iter()
                .map(|x| x.id)
                .max()
                .unwrap_or(0)
                + 1;
        }
        self.research.portfolio.kept.trades = self.with_trade(&t);
        self.portfolio_changed();
    }
}

/// Made-up holdings for screenshots (demo data only).
pub(crate) fn sample(app: &mut App) {
    app.portfolio_load();
    // Its made-up rates are far from real ones.
    app.research.portfolio.kept.base = "USD".into();
    let list = [
        ("AMEX:SPY", AssetKind::Fund, "USD", 700, 12.0, 0.9),
        ("NASDAQ:AAPL", AssetKind::Stock, "USD", 620, 20.0, 0.8),
        ("BINANCE:BTCUSDT", AssetKind::Crypto, "USDT", 500, 0.08, 0.7),
        ("NASDAQ:NVDA", AssetKind::Stock, "USD", 410, 30.0, 1.1),
        ("FX:EURUSD", AssetKind::Forex, "USD", 300, 900.0, 1.0),
        ("NASDAQ:AAPL", AssetKind::Stock, "USD", 90, -8.0, 1.05),
    ];
    for (id, kind, currency, back, qty, part) in list {
        let mut symbol = Symbol::bare(id);
        symbol.kind = kind;
        symbol.currency = currency.into();
        let start = opentern_core::starter_watchlist().iter().any(|s| s.id == id);
        let price = if start { 200.0 } else { 100.0 } * part;
        app.keep_trade(Trade {
            id: 0,
            symbol,
            day: today() - back,
            qty,
            price: match id {
                "BINANCE:BTCUSDT" => 60_000.0 * part,
                "FX:EURUSD" => 1.1,
                _ => price,
            },
            fee: 1.0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;
    use crate::research::Page;

    #[test]
    fn amounts_read_as_people_write_them() {
        assert_eq!(cash(1234.5, "EUR"), "€1,234.50");
        assert_eq!(cash(-1234.5, "CHF"), "\u{2212}1,234.50 CHF");
        assert_eq!(cash(-0.001, "USD"), "$0.00");
        assert_eq!(cash(250_000.4, "USD"), "$250,000");
        assert_eq!((plain(10.0), plain(0.015)), ("10".into(), "0.015".into()));
        assert_eq!(money("GBp"), ("GBP".to_string(), 0.01));
        assert_eq!(money("USDT").0, "USD");
        assert_eq!((by_ending("YAHOO:ITX.MC"), by_ending("NASDAQ:AAPL")), ("EUR", ""));
    }

    #[test]
    fn trades_make_a_portfolio_that_is_kept() {
        let mut d = Driver::new("portfolio-page");
        d.app.open_research(Page::Portfolio);
        assert!(d.texts().iter().any(|x| x == "Add what you own to see how it does"));
        let mut s = Symbol::bare("NASDAQ:AAPL");
        s.currency = "USD".into();
        let trade = |id, back: i64, qty: f64| Trade {
            id,
            symbol: s.clone(),
            day: today() - back,
            qty,
            price: 100.0,
            fee: 1.0,
        };
        d.app.keep_trade(trade(0, 200, 10.0));
        d.app.keep_trade(trade(0, 100, -4.0));
        assert!(d.app.would_oversell(&trade(0, 150, -7.0)));
        d.texts();
        d.wait(|a| {
            let w = a.research.portfolio.work.as_ref();
            w.is_some_and(|w| w.2.curve.len() > 100 && w.2.rows.len() == 1)
        });
        let w = d.app.research.portfolio.work.as_ref().unwrap().2.clone();
        assert!(
            (w.rows[0].pos.qty - 6.0).abs() < 1e-9 && w.missing.is_empty(),
            "{:?}",
            w.missing
        );
        assert!(w.risk.is_some() && w.beta.is_some());
        let texts = d.texts();
        for want in ["AAPL", "Value", "Deepest fall", "By currency", "100.0%"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        d.app.research.portfolio.trades = true;
        assert!(d.texts().iter().any(|x| x == "Sell"));
        let kept: Kept = serde_json::from_str(&d.app.store.value(KEPT).unwrap()).unwrap();
        assert_eq!(kept.trades.len(), 2);
    }
}
