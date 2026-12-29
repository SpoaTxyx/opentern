//! Two series against each other: any two symbols, prices or macro
//! figures, by how they've changed: whether they move together, which
//! goes first and by how long, and whether that's more than chance. The
//! sums are in `opentern_engine::relate`.

use super::card;
use super::curve_page::{date_of, nice_step, year_labels};
use super::specs::{Board, Group, Row, Unit};
use crate::analysis::color;
use crate::app::App;
use crate::dialogs::{Done, Modal, SymbolSearch};
use crate::i18n::{nt, tr, trf, trm};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, Color32, Layout, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_core::{Bar, Symbol, Timeframe};
use opentern_data::{Request, world};
use opentern_engine::relate::{self, Every, Lag, Steps};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Above the portfolio's.
pub const SEQ_BASE: u64 = 3 << 42;
const KEPT: &str = "relate";
const BAR_H: f32 = 44.0;
const GAP: f32 = 12.0;
const HEAD_H: f32 = 34.0;
/// Daily bars asked for: sixty years.
const COUNT: usize = 15_000;
const RETRY: Duration = Duration::from_secs(60);
const AGAIN: Duration = Duration::from_secs(6 * 3600);

/// What of each series is compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Change {
    #[default]
    Yearly,
    Monthly,
    Weekly,
}

impl Change {
    const ALL: [Change; 3] = [Change::Yearly, Change::Monthly, Change::Weekly];

    fn label(self) -> &'static str {
        match self {
            Change::Yearly => nt!("Change in a year"),
            Change::Monthly => nt!("Change in a month"),
            Change::Weekly => nt!("Change in a week"),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Change::Yearly => "year",
            Change::Monthly => "month",
            Change::Weekly => "week",
        }
    }

    fn every(self) -> Every {
        match self {
            Change::Weekly => Every::Week,
            _ => Every::Month,
        }
    }

    fn back(self) -> i64 {
        match self {
            Change::Yearly => 12,
            _ => 1,
        }
    }

    /// The furthest lag looked at, either way.
    fn most(self) -> i64 {
        match self {
            Change::Weekly => 26,
            _ => 24,
        }
    }
}

/// Pairs worth a look, of sources that need no key.
const EXAMPLES: [(&str, &str); 6] = [
    ("AMEX:SPY", "OECD:US_CLI"),
    ("NYMEX:CL1!", "BLS:CPI"),
    ("AMEX:SPY", "BLS:UNEMPLOYMENT"),
    ("UST:2S10S", "BLS:UNEMPLOYMENT"),
    ("FX:EURUSD", "COMEX:GC1!"),
    ("NASDAQ:QQQ", "BINANCE:BTCUSDT"),
];

#[derive(Default)]
pub(super) struct Series {
    pub points: Vec<(i64, f64)>,
    pub error: Option<String>,
    pub asked: Option<Instant>,
    waiting: bool,
}

struct Work {
    /// How each has changed.
    a: Steps,
    b: Steps,
    /// Whether each change is a share, or a plain difference.
    share: [bool; 2],
    all: Vec<Lag>,
    best: Option<Lag>,
}

#[derive(Default)]
pub struct Relate {
    pub mode: Mode,
    ready: bool,
    a: String,
    b: String,
    change: Change,
    /// The lag clicked, in place of the strongest.
    lag: Option<i64>,
    pub(super) series: HashMap<String, Series>,
    seq: u64,
    pub(super) version: u64,
    work: Option<(u64, Arc<Work>)>,
}

/// The page's two ways of looking at two series.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// How they move together, and which goes first.
    #[default]
    Together,
    /// What one did after something happened to the other
    /// (`after_page.rs`).
    After,
}

/// Which of the page's series is being picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    First,
    Second,
    /// What the other page watches, and the market it follows after.
    Watched,
    Market,
    /// The person's own panel, one more.
    Panel,
}

pub struct PickSeries {
    pub(super) slot: Slot,
    pub(crate) search: SymbolSearch,
}

impl PickSeries {
    pub fn show(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) -> Done {
        let done = self.search.show(ui, app, t);
        if let Some(s) = self.search.picked.take() {
            match self.slot {
                Slot::First => app.research.relate.a = s.id,
                Slot::Second => app.research.relate.b = s.id,
                Slot::Watched => app.research.after.watch(s.id),
                Slot::Market => app.research.after.market = s.id,
                Slot::Panel => app.panel_add(s.id),
            }
            match self.slot {
                Slot::First | Slot::Second => app.relate_changed(),
                Slot::Watched | Slot::Market => app.after_changed(),
                Slot::Panel => {}
            }
            return Done::Close;
        }
        done
    }
}

/// The page's bar, in two rows when it's narrower than `one`, and what's
/// left under it.
pub(super) fn bar(ui: &mut Ui, one: f32, mut add: impl FnMut(&mut Ui, bool)) -> Rect {
    let area = ui.max_rect();
    let rows = if area.width() < one { 2 } else { 1 };
    let bar = Rect::from_min_size(area.min, vec2(area.width(), BAR_H * rows as f32));
    let row = |ui: &mut Ui, k: usize| {
        let r = Rect::from_min_size(bar.min + vec2(0.0, BAR_H * k as f32), vec2(bar.width(), BAR_H));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(bar.intersect(ui.clip_rect()));
        c
    };
    let mut c = row(ui, 0);
    add(&mut c, true);
    if rows == 2 {
        c = row(ui, 1);
    }
    add(&mut c, false);
    Rect::from_min_max(pos2(area.left() + 10.0, bar.bottom()), area.max)
}

/// A series on the macro boards, with the board and the group it's in.
pub(super) fn on_board(id: &str) -> Option<(Board, &'static Group, &'static Row)> {
    Board::ALL.into_iter().find_map(|b| {
        b.groups().iter().find_map(|g| {
            let is = |r: &&Row| r.id == id || opentern_data::board::stand_in(r.id) == Some(id);
            Some((b, g, g.rows.iter().find(is)?))
        })
    })
}

/// A series' name: the macro boards', with the place it's about (or its
/// group, where the name is the place), or its ticker.
pub(super) fn name(id: &str) -> String {
    // A yearly change is named as its series.
    let base = id.strip_suffix(".YOY").unwrap_or(id);
    let yearly = base != id;
    match on_board(base) {
        Some((b, g, r)) => {
            let place = matches!(b, Board::Us | Board::Euro | Board::Spain);
            // The board shows some by their change: the series itself has
            // the plain name.
            let mut own = tr(r.name).to_string();
            let changes = r.view != opentern_data::board::View::Level
                && (r.name.ends_with(", yearly") || r.name.ends_with(", monthly change"));
            if changes && !(yearly && r.name.ends_with(", yearly")) {
                let cut = own.rfind([',', '，', '、', '،']);
                own.truncate(cut.unwrap_or(own.len()));
                if yearly {
                    own = format!("{own}, {}", tr("Yearly").to_lowercase());
                }
            }
            format!("{own} · {}", tr(if place { b.label() } else { g.name }))
        }
        None if let Some(x) = world::LIST.iter().find(|x| x.1 == id) => tr(x.2).to_string(),
        None => id.split_once(':').map_or(id, |x| x.1).to_string(),
    }
}

/// Whether it's a rate, which moves by points: unemployment going from
/// 4 % to 5 % is 1 more, not 25 %.
pub(super) fn is_rate(id: &str) -> bool {
    use opentern_data::board::View;
    id.starts_with("UST:")
        || id.ends_with(".YOY")
        || on_board(id).is_some_and(|(_, _, r)| matches!(r.unit, Unit::Pct | Unit::Fine) && r.view != View::Yoy)
}

/// "5 months", "1 week".
fn span(change: Change, n: i64) -> String {
    match (change.every(), n) {
        (Every::Month, 1) => tr("1 month").to_string(),
        (Every::Month, n) => trf!("{} months", n),
        (Every::Week, 1) => tr("1 week").to_string(),
        (Every::Week, n) => trf!("{} weeks", n),
    }
}

pub(super) fn two(v: f64) -> String {
    let s = format!("{v:.2}");
    match s.strip_prefix('-') {
        Some("0.00") => "0.00".into(),
        Some(rest) => format!("\u{2212}{rest}"),
        None => s,
    }
}

impl Relate {
    /// `A+B`, for a still.
    pub fn still(&mut self, pair: &str) {
        if let Some((a, b)) = pair.split_once('+') {
            (self.a, self.b) = (a.to_string(), b.to_string());
        }
    }

    /// The wait for the series, or why one of them won't come.
    pub(super) fn waiting(&self, ui: &mut Ui, t: &Theme, ids: &[String; 2]) {
        let body = ui.max_rect();
        let failed = ids.iter().find_map(|id| {
            let e = self.series.get(id)?.error.as_ref()?;
            Some(if e.contains(id.as_str()) {
                trm(e).to_string()
            } else {
                format!("{}: {}", name(id), trm(e))
            })
        });
        match failed {
            Some(e) => {
                let side = ((body.width() - 560.0) / 2.0).max(10.0);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body.shrink2(vec2(side, 0.0))));
                c.add_space(body.height() * 0.3);
                w::empty_state(&mut c, t, ph::PLUGS, &e);
            }
            None => {
                let at = Rect::from_center_size(body.center(), vec2(30.0, 30.0));
                ui.put(at, egui::Spinner::new().size(22.0).color(t.text3));
            }
        }
    }

    fn work(&mut self) -> Option<Arc<Work>> {
        if let Some((v, w)) = &self.work
            && *v == self.version
        {
            return Some(w.clone());
        }
        let of = |id: &str| {
            let s = self.series.get(id).filter(|s| !s.points.is_empty())?;
            let steps = relate::steps(s.points.iter().copied(), self.change.every());
            let share = !is_rate(id) && steps.values().all(|v| *v > 0.0);
            Some((relate::changes(&steps, self.change.back(), share), share))
        };
        let ((a, sa), (b, sb)) = (of(&self.a)?, of(&self.b)?);
        let all = relate::scan(&a, &b, self.change.most());
        // With nothing clear, the strongest is only luck: as they are.
        let best = relate::best(&all)
            .filter(Lag::clear)
            .or_else(|| all.iter().min_by_key(|l| l.lag.abs()).copied());
        let w = Arc::new(Work {
            a,
            b,
            share: [sa, sb],
            all,
            best,
        });
        self.work = Some((self.version, w.clone()));
        Some(w)
    }
}

impl App {
    fn relate_load(&mut self) {
        if self.research.relate.ready {
            return;
        }
        let v: serde_json::Value = self
            .store
            .value(KEPT)
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let r = &mut self.research.relate;
        r.ready = true;
        let or = |k: &str, d: &str| v[k].as_str().unwrap_or(d).to_string();
        // Demo mode has prices for symbols, and no figures.
        let first = if self.demo { EXAMPLES[5] } else { EXAMPLES[0] };
        if r.a.is_empty() {
            (r.a, r.b) = (or("a", first.0), or("b", first.1));
            let change = or("change", "");
            r.change = Change::ALL.into_iter().find(|c| c.key() == change).unwrap_or_default();
        }
    }

    fn relate_changed(&mut self) {
        let r = &mut self.research.relate;
        r.version += 1;
        r.lag = None;
        let kept = serde_json::json!({ "a": r.a, "b": r.b, "change": r.change.key() });
        let _ = self.store.set_value(KEPT, &kept.to_string());
    }

    /// Asks for the series' whole histories, for both ways.
    pub(super) fn relate_want(&mut self, ids: impl IntoIterator<Item = String>) {
        let r = &mut self.research.relate;
        for id in ids {
            let e = r.series.entry(id.clone()).or_default();
            let wait = if e.waiting || e.points.is_empty() { RETRY } else { AGAIN };
            if e.asked.is_some_and(|at| at.elapsed() < wait) {
                continue;
            }
            e.asked = Some(Instant::now());
            e.waiting = true;
            r.seq += 1;
            self.hub.send(Request::Fetch {
                seq: SEQ_BASE + r.seq,
                symbol: Symbol::bare(&id),
                tf: Timeframe::parse("1D").expect("valid"),
                count: COUNT,
            });
        }
    }

    pub(crate) fn relate_fetched(&mut self, id: &str, result: Result<Vec<Bar>, String>) {
        let r = &mut self.research.relate;
        let e = r.series.entry(id.to_string()).or_default();
        e.waiting = false;
        match result {
            Ok(bars) if !bars.is_empty() => {
                e.error = None;
                e.points = bars.iter().map(|b| (b.time, b.close)).collect();
            }
            Ok(_) => e.error = Some(nt!("No data for it").into()),
            Err(m) => e.error = Some(m),
        }
        r.version += 1;
    }

    pub(super) fn relate_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.relate_load();
        if self.research.relate.mode == Mode::After {
            self.after_page(ui, t);
            return;
        }
        let r = &self.research.relate;
        self.relate_want([r.a.clone(), r.b.clone()]);
        let body = bar(ui, 860.0, |ui, first| {
            if first {
                self.relate_mode(ui, t);
                self.relate_examples(ui);
            } else {
                self.relate_bar(ui, t);
            }
        });
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        let r = &mut self.research.relate;
        let Some(work) = r.work() else {
            let ids = [r.a.clone(), r.b.clone()];
            r.waiting(&mut c, t, &ids);
            return;
        };
        let Some(best) = work.best else {
            c.add_space(body.height() * 0.3);
            w::empty_state(
                &mut c,
                t,
                ph::CHART_SCATTER,
                tr("Their dates overlap too little to compare them"),
            );
            return;
        };
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        egui::ScrollArea::vertical()
            .id_salt("relate")
            .auto_shrink([false; 2])
            .show(&mut c, |ui| self.relate_body(ui, t, &work, best));
    }

    /// Which of its two ways the page shows.
    pub(super) fn relate_mode(&mut self, ui: &mut Ui, t: &Theme) {
        let options = [(Mode::Together, tr("Together")), (Mode::After, tr("What came next"))];
        w::segmented(ui, t, &mut self.research.relate.mode, &options);
        ui.add_space(4.0);
    }

    fn relate_examples(&mut self, ui: &mut Ui) {
        let mut example = None;
        w::combo("relate-examples")
            .selected_text(tr("Examples"))
            .width(110.0)
            .show_ui(ui, |ui| {
                for (i, (a, b)) in EXAMPLES.iter().enumerate() {
                    w::option_value(ui, &mut example, Some(i), format!("{} · {}", name(a), name(b)));
                }
            });
        if let Some(i) = example {
            let r = &mut self.research.relate;
            (r.a, r.b) = (EXAMPLES[i].0.into(), EXAMPLES[i].1.into());
            self.relate_changed();
        }
    }

    fn relate_bar(&mut self, ui: &mut Ui, t: &Theme) {
        let r = &mut self.research.relate;
        let colors = [t.accent, color(t, 0)];
        let mut changed = false;
        let mut pick = None;
        let max = ((ui.available_width() - 250.0) / 2.0).clamp(70.0, 200.0);
        for (second, col) in [(false, colors[0]), (true, colors[1])] {
            let id = if second { &r.b } else { &r.a };
            let full = name(id);
            let shown = crate::format::elide_to(ui.painter(), &full, &theme::medium(13.0), max);
            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.0, col);
            let resp = w::secondary(ui, &shown);
            if resp.clicked() {
                pick = Some(second);
            }
            resp.on_hover_text(format!("{full}\n{id}"));
            if !second && w::tool_button(ui, t, ph::ARROWS_LEFT_RIGHT, tr("Swap them"), false, 26.0).clicked() {
                std::mem::swap(&mut r.a, &mut r.b);
                changed = true;
                break;
            }
        }
        ui.add_space(4.0);
        let was = r.change;
        w::combo("relate-change")
            .selected_text(tr(r.change.label()))
            .width(150.0)
            .show_ui(ui, |ui| {
                for c in Change::ALL {
                    w::option_value(ui, &mut r.change, c, tr(c.label()));
                }
            });
        changed |= was != r.change;
        if changed {
            self.relate_changed();
        }
        if let Some(second) = pick {
            self.modal = Some(Modal::Relate(Box::new(PickSeries {
                slot: if second { Slot::Second } else { Slot::First },
                search: SymbolSearch::for_input(),
            })));
        }
    }

    fn relate_body(&mut self, ui: &mut Ui, t: &Theme, work: &Work, best: Lag) {
        let r = &self.research.relate;
        let (na, nb) = (name(&r.a), name(&r.b));
        let change = r.change;
        let width = ui.available_width() - 10.0;
        let top = ui.cursor().min;
        let lag = r
            .lag
            .and_then(|l| work.all.iter().find(|x| x.lag == l).copied())
            .unwrap_or(best);
        let pairs = relate::pairs(&work.a, &work.b, lag.lag);
        let ahead = |l: &Lag| match l.lag {
            0 => tr("Neither, they move at once").to_string(),
            n if n > 0 => trf!("{}, by {}", na, span(change, n)),
            n => trf!("{}, by {}", nb, span(change, -n)),
        };
        let first = pairs.first().and_then(|p| date_of(change.every().day(p.0)));
        let figures: [super::Figure; 4] = [
            (
                tr("Which goes first"),
                if best.clear() {
                    ahead(&best)
                } else {
                    tr("No clear relation").to_string()
                },
                t.text,
                nt!(
                    "The gap at which they look most alike. It counts from the month each figure is about, and most are published weeks later. That one goes first doesn't mean that it causes the other"
                ),
            ),
            (
                tr("Correlation"),
                two(lag.r),
                if lag.clear() { t.text } else { t.text3 },
                nt!("1 is always together, −1 always opposite and 0 unrelated. Grey when chance alone could give it"),
            ),
            (
                tr("In the first half and in the second"),
                relate::halves(&pairs).map_or_else(|| "—".into(), |(a, b)| format!("{} / {}", two(a), two(b))),
                t.text,
                nt!("A relation that lasts is alike in both halves of the years compared"),
            ),
            (
                tr("Compared"),
                match first {
                    Some(d) => trf!("{} since {}", span(change, lag.pairs as i64), d.year()),
                    None => span(change, lag.pairs as i64),
                },
                t.text,
                "",
            ),
        ];
        let mut y = super::figures(ui, t, top, width, &figures) + GAP;

        let r = Rect::from_min_size(pos2(top.x, y), vec2(width, 260.0));
        let title = match lag.lag {
            0 => tr(change.label()).to_string(),
            n if n > 0 => trf!("{}, with {} moved {} later", tr(change.label()), na, span(change, n)),
            n => trf!("{}, with {} moved {} later", tr(change.label()), nb, span(change, -n)),
        };
        // The one that goes ahead is drawn later, on top of the other.
        let moved = |s: &Steps, by: i64| -> Vec<(i64, f64)> {
            s.iter().map(|(k, v)| (change.every().day(k + by), *v)).collect()
        };
        let lines = [
            (na.as_str(), moved(&work.a, lag.lag.max(0)), t.accent),
            (nb.as_str(), moved(&work.b, (-lag.lag).max(0)), color(t, 0)),
        ];
        both(ui, t, r, &title, &lines, work.share);
        y = r.bottom() + GAP;

        let half = width > 760.0;
        let w1 = if half { (width - GAP) / 2.0 } else { width };
        let r = Rect::from_min_size(pos2(top.x, y), vec2(w1, 250.0));
        let picked = by_lag(ui, t, r, work, lag.lag, change, [&na, &nb]);
        let r = if half {
            r.translate(vec2(w1 + GAP, 0.0))
        } else {
            r.translate(vec2(0.0, 250.0 + GAP))
        };
        scatter(ui, t, r, &pairs, [&na, &nb], work.share);
        y = r.bottom() + GAP;
        ui.allocate_rect(Rect::from_min_max(top, pos2(top.x + width, y)), Sense::hover());
        if let Some(l) = picked {
            self.research.relate.lag = (l != best.lag).then_some(l);
        }
    }
}

pub(super) fn title(ui: &Ui, t: &Theme, r: Rect, s: &str) {
    let at = pos2(r.left() + 14.0, r.top() + HEAD_H / 2.0 + 1.0);
    super::clipped(
        ui,
        at,
        Align2::LEFT_CENTER,
        s,
        theme::semibold(13.0),
        t.text,
        r.width() - 28.0,
    );
}

/// A change for reading: a percent. Rates and balances change by
/// differences, and those are percent points or plain numbers.
pub(super) fn moved_text(v: f64, share: bool) -> String {
    let v = if share { v * 100.0 } else { v };
    let s = if share && v.abs() >= 1000.0 {
        // "1,090%", not "1.09K%".
        crate::format::grouped(v, 0)
    } else if v.abs() >= 1000.0 {
        crate::format::compact(v)
    } else if v.abs() >= 10.0 || v == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    };
    let s = s.replacen('-', "\u{2212}", 1);
    if share { format!("{s}%") } else { s }
}

/// The scale's lines over the values: from, to and the step.
fn scale(v: impl Iterator<Item = f64>, n: f64) -> Option<(f64, f64, f64)> {
    let (lo, hi) = v.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
    if lo > hi {
        return None;
    }
    let step = nice_step((hi - lo).max(1e-6), n);
    let (lo, hi) = ((lo / step).floor() * step, (hi / step).ceil() * step);
    Some((lo, if hi <= lo { lo + step } else { hi }, step))
}

/// Round ends that leave four round steps between them.
pub(super) fn in_four(v: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let (lo, hi) = v.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
    if lo > hi {
        return None;
    }
    let raw = ((hi - lo) / 4.0).max(1e-6);
    let ten = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 20.0, 30.0]
        .into_iter()
        .map(|m| m * ten)
        .map(|step| (step, (lo / step).floor() * step))
        .find(|(step, from)| from + 4.0 * step >= hi)
        .map(|(step, from)| (from, from + 4.0 * step))
}

type Line<'a> = (&'a str, Vec<(i64, f64)>, Color32);

/// Both changes over time, each on its own scale.
fn both(ui: &mut Ui, t: &Theme, r: Rect, head: &str, lines: &[Line; 2], share: [bool; 2]) {
    card(ui, t, r);
    title(ui, t, r, head);
    let resp = ui.interact(r, ui.id().with("relate-both"), Sense::hover());
    let p = ui.painter().clone();
    let plot = Rect::from_min_max(
        pos2(r.left() + 54.0, r.top() + HEAD_H + 8.0),
        pos2(r.right() - 54.0, r.bottom() - 28.0),
    );
    // The years both have.
    let (Some(a), Some(b)) = (
        lines.iter().filter_map(|l| Some(l.1.first()?.0)).max(),
        lines.iter().filter_map(|l| Some(l.1.last()?.0)).min(),
    ) else {
        return;
    };
    if a >= b {
        return;
    }
    let fx = |d: i64| plot.left() + plot.width() * (d - a) as f32 / (b - a) as f32;
    let hover = resp.hover_pos().filter(|m| plot.expand(8.0).contains(*m));
    let mut tips = Vec::new();
    let mut at = None;
    for (i, (name, all, col)) in lines.iter().enumerate() {
        let v: Vec<(i64, f64)> = all.iter().copied().filter(|q| (a..=b).contains(&q.0)).collect();
        let Some((lo, hi)) = in_four(v.iter().map(|q| q.1)) else {
            continue;
        };
        let fy = |v: f64| plot.bottom() - plot.height() * ((v - lo) / (hi - lo)) as f32;
        // Both scales share the same five lines.
        for k in 0..=4 {
            let v = lo + (hi - lo) * f64::from(k) / 4.0;
            let y = fy(v);
            if i == 0 {
                p.line_segment(
                    [pos2(plot.left(), y), pos2(plot.right(), y)],
                    Stroke::new(1.0, t.border),
                );
            }
            let (x, align) = if i == 0 {
                (plot.left() - 8.0, Align2::RIGHT_CENTER)
            } else {
                (plot.right() + 8.0, Align2::LEFT_CENTER)
            };
            p.text(pos2(x, y), align, moved_text(v, share[i]), theme::regular(11.0), *col);
        }
        let pts: Vec<Pos2> = v.iter().map(|q| pos2(fx(q.0), fy(q.1))).collect();
        p.add(egui::Shape::line(pts.clone(), Stroke::new(1.6, *col)));
        if let Some(m) = hover
            && let Some(k) = (0..pts.len()).min_by(|x, y| (pts[*x].x - m.x).abs().total_cmp(&(pts[*y].x - m.x).abs()))
        {
            p.circle_filled(pts[k], 3.5, *col);
            at = Some(v[k].0);
            tips.push(format!("{name}: {}", moved_text(v[k].1, share[i])));
        }
    }
    year_labels(&p, t, plot, a, b);
    if let Some(d) = at.and_then(date_of) {
        let day = super::day(&d.to_string());
        resp.on_hover_text_at_pointer(format!("{day}\n{}", tips.join("\n")));
    }
}

/// The correlation at each lag, with the margin of chance; a click picks
/// one.
fn by_lag(ui: &mut Ui, t: &Theme, r: Rect, work: &Work, now: i64, change: Change, names: [&str; 2]) -> Option<i64> {
    card(ui, t, r);
    title(ui, t, r, tr("Correlation by how far apart"));
    let resp = ui.interact(r, ui.id().with("relate-lags"), Sense::click());
    let p = ui.painter().clone();
    let plot = Rect::from_min_max(
        pos2(r.left() + 44.0, r.top() + HEAD_H + 8.0),
        pos2(r.right() - 14.0, r.bottom() - 44.0),
    );
    let most = change.most();
    let slot = plot.width() / (2 * most + 1) as f32;
    let fx = |lag: i64| plot.left() + slot * ((lag + most) as f32 + 0.5);
    let top = work
        .all
        .iter()
        .fold(0.0f64, |m, l| m.max(l.r.abs()).max(l.chance.min(0.9)));
    let hi = if top > 0.5 { 1.0 } else { 0.5 };
    let fy = |v: f64| plot.center().y - plot.height() / 2.0 * (v / hi) as f32;
    // Chance alone stays inside this.
    for l in &work.all {
        let band = Rect::from_min_max(
            pos2(fx(l.lag) - slot / 2.0, fy(l.chance.min(hi))),
            pos2(fx(l.lag) + slot / 2.0, fy(-l.chance.min(hi))),
        );
        p.rect_filled(band, 0, t.hover_wash());
    }
    for v in [-hi, -hi / 2.0, 0.0, hi / 2.0, hi] {
        p.line_segment(
            [pos2(plot.left(), fy(v)), pos2(plot.right(), fy(v))],
            Stroke::new(1.0, if v == 0.0 { t.text3 } else { t.border }),
        );
        p.text(
            pos2(plot.left() - 8.0, fy(v)),
            Align2::RIGHT_CENTER,
            two(v),
            theme::regular(11.0),
            t.text3,
        );
    }
    let over = resp
        .hover_pos()
        .filter(|m| plot.expand(6.0).contains(*m))
        .and_then(|m| {
            let lag = ((m.x - plot.left()) / slot).floor() as i64 - most;
            work.all.iter().find(|l| l.lag == lag)
        });
    for l in &work.all {
        let x = fx(l.lag);
        let col = if l.lag == now {
            t.accent
        } else if l.clear() {
            t.text2
        } else {
            t.text3.gamma_multiply(0.5)
        };
        let half = (slot * 0.36).max(1.0);
        p.rect_filled(
            Rect::from_two_pos(pos2(x - half, fy(l.r)), pos2(x + half, fy(0.0))),
            1,
            col,
        );
    }
    let every = if most == 24 { 6 } else { 13 };
    for lag in (-most..=most).filter(|l| l % every == 0) {
        p.text(
            pos2(fx(lag), plot.bottom() + 6.0),
            Align2::CENTER_TOP,
            lag.abs().to_string(),
            theme::regular(11.0),
            t.text3,
        );
    }
    // Which side is whose.
    let y = r.bottom() - 13.0;
    let max = plot.width() / 2.0 - 10.0;
    for (x, align, n) in [
        (plot.left(), Align2::LEFT_CENTER, names[1]),
        (plot.right(), Align2::RIGHT_CENTER, names[0]),
    ] {
        let s = trf!("{} goes first", n);
        super::clipped(ui, pos2(x, y), align, &s, theme::regular(11.5), t.text2, max);
    }
    let l = over?;
    let clicked = resp.clicked().then_some(l.lag);
    let who = match l.lag {
        0 => tr("At once").to_string(),
        n if n > 0 => trf!("{}, by {}", names[0], span(change, n)),
        n => trf!("{}, by {}", names[1], span(change, -n)),
    };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text_at_pointer(format!(
            "{who}\n{}: {}\n{}",
            tr("Correlation"),
            two(l.r),
            trf!("By chance, up to {}", two(l.chance))
        ));
    clicked
}

/// Each month as a dot, and the line through them.
fn scatter(ui: &mut Ui, t: &Theme, r: Rect, pairs: &[(i64, f64, f64)], names: [&str; 2], share: [bool; 2]) {
    card(ui, t, r);
    title(ui, t, r, tr("One against the other"));
    let p = ui.painter().clone();
    let plot = Rect::from_min_max(
        pos2(r.left() + 54.0, r.top() + HEAD_H + 22.0),
        pos2(r.right() - 18.0, r.bottom() - 44.0),
    );
    let (Some(x), Some(y)) = (
        scale(pairs.iter().map(|q| q.1), 5.0),
        scale(pairs.iter().map(|q| q.2), 4.0),
    ) else {
        return;
    };
    let fx = |v: f64| plot.left() + plot.width() * ((v - x.0) / (x.1 - x.0)) as f32;
    let fy = |v: f64| plot.bottom() - plot.height() * ((v - y.0) / (y.1 - y.0)) as f32;
    let small = theme::regular(11.0);
    let mut v = y.0;
    while v <= y.1 + y.2 * 0.01 {
        let v0 = if v.abs() < y.2 * 0.01 { 0.0 } else { v };
        p.line_segment(
            [pos2(plot.left(), fy(v)), pos2(plot.right(), fy(v))],
            Stroke::new(1.0, if v0 == 0.0 { t.text3 } else { t.border }),
        );
        let at = pos2(plot.left() - 8.0, fy(v));
        p.text(
            at,
            Align2::RIGHT_CENTER,
            moved_text(v0, share[1]),
            small.clone(),
            t.text3,
        );
        v += y.2;
    }
    let mut v = x.0;
    while v <= x.1 + x.2 * 0.01 {
        let v0 = if v.abs() < x.2 * 0.01 { 0.0 } else { v };
        if v0 == 0.0 {
            p.line_segment(
                [pos2(fx(v), plot.top()), pos2(fx(v), plot.bottom())],
                Stroke::new(1.0, t.text3),
            );
        }
        let at = pos2(fx(v), plot.bottom() + 6.0);
        p.text(at, Align2::CENTER_TOP, moved_text(v0, share[0]), small.clone(), t.text3);
        v += x.2;
    }
    let col = color(t, 0).gamma_multiply(0.55);
    for q in pairs {
        p.circle_filled(pos2(fx(q.1), fy(q.2)), 2.5, col);
    }
    if let Some((slope, base)) = relate::line(pairs) {
        let ends = [x.0, x.1].map(|v| pos2(fx(v), fy(base + slope * v)));
        p.with_clip_rect(plot.intersect(ui.clip_rect()))
            .line_segment(ends, Stroke::new(1.8, t.accent));
    }
    super::clipped(
        ui,
        pos2(plot.left(), r.top() + HEAD_H + 8.0),
        Align2::LEFT_CENTER,
        names[1],
        theme::regular(11.5),
        t.text2,
        plot.width(),
    );
    super::clipped(
        ui,
        pos2(plot.right(), r.bottom() - 13.0),
        Align2::RIGHT_CENTER,
        names[0],
        theme::regular(11.5),
        t.text2,
        plot.width(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;
    use crate::research::Page;

    /// Thirty years of months: the second does what the first did three
    /// months before.
    fn bars(shift: usize) -> Vec<Bar> {
        let mut x = 88_172_645_463_325_252u64;
        let mut level = 100.0;
        let all: Vec<f64> = (0..400)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                level *= 1.0 + ((x % 1000) as f64 / 1000.0 - 0.5) / 10.0;
                level
            })
            .collect();
        (0..360)
            .map(|i| {
                let v = all[i + 10 - shift];
                Bar {
                    time: Every::Month.day(1990 * 12 + i as i64) * 86_400_000,
                    open: v,
                    high: v,
                    low: v,
                    close: v,
                    volume: 0.0,
                    quote_volume: None,
                }
            })
            .collect()
    }

    #[test]
    fn it_says_which_goes_first_and_by_how_long() {
        let mut d = Driver::new("relate-page");
        d.app.research.relate.a = "NASDAQ:AAA".into();
        d.app.research.relate.b = "NASDAQ:BBB".into();
        d.app.research.relate.change = Change::Monthly;
        // As if asked for already, or the demo's prices would come in.
        for id in ["NASDAQ:AAA", "NASDAQ:BBB"] {
            let s = d.app.research.relate.series.entry(id.into()).or_default();
            s.asked = Some(Instant::now());
        }
        d.app.open_research(Page::Relate);
        d.app.relate_fetched("NASDAQ:AAA", Ok(bars(0)));
        d.app.relate_fetched("NASDAQ:BBB", Ok(bars(3)));
        let texts = d.texts();
        for want in ["AAA, by 3 months", "1.00", "1.00 / 1.00"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        d.app.relate_fetched("NASDAQ:BBB", Ok(bars(3)[..10].to_vec()));
        assert!(
            d.texts()
                .iter()
                .any(|x| x == "Their dates overlap too little to compare them")
        );
    }

    #[test]
    fn examples_have_names() {
        for (a, b) in EXAMPLES {
            assert!(!name(a).is_empty() && name(a) != name(b));
        }
        assert_ne!(name("BLS:CPI"), "CPI", "on a macro board");
        assert!(is_rate("BLS:UNEMPLOYMENT") && !is_rate("BLS:CPI") && !is_rate("AMEX:SPY"));
        assert_eq!(in_four([-34.0, 52.0].into_iter()), Some((-60.0, 60.0)));
        assert_eq!(in_four([0.0, 4.0].into_iter()), Some((0.0, 4.0)));
    }
}
