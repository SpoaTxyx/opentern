//! Research's front page and its tables: what matters at a glance, before
//! the heatmap.
//!
//! - **Summary**: a row of the world's main prices, the day's facts in
//!   plain words, the stock markets against each other, sectors, movers,
//!   how broad the move is, and the main assets side by side.
//! - **World**: every index, rate, currency, commodity and coin on the
//!   world board (`opentern_data::world`), as a table or as charts.
//! - **Table**: a market's sectors, or its stocks, with every period at
//!   once; any column sorts.
//!
//! Everything is worked out here from two boards the app already has (the
//! market's and the world's): nothing is stored, and nothing is said that
//! the numbers don't say.

use crate::analysis::{self, Chart, ChartState, Item, Set};
use crate::app::App;
use crate::changes::{Changes, Line, Open};
use crate::i18n::{nt, tr, trf, trm};
use crate::icons::ph;
use crate::motion::{self, lerp_color, with_alpha};
use crate::overview::{fill, ink, money, price, sectors, short, weighted};
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, Color32, CornerRadius, CursorIcon, Id, Layout, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_core::Symbol;
use opentern_data::overview::{Board, Breadth, Market, Member, PERIODS, Period, Sizing};
use opentern_data::world::{Class, Row, World, year_place};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often an open page asks for the world board again, and after a
/// failure.
const REFRESH: Duration = Duration::from_secs(180);
const RETRY: Duration = Duration::from_secs(30);

/// Names on the world board that read differently in other languages
/// (the rest are proper names).
#[allow(dead_code)]
const WORDS: &[&str] = &[
    nt!("Spanish Markets"),
    nt!("European Markets"),
    nt!("Shanghai"),
    nt!("Taiwan"),
    nt!("US 3 months"),
    nt!("US 5 years"),
    nt!("US 10 years"),
    nt!("US 30 years"),
    nt!("Dollar index"),
    nt!("Gold"),
    nt!("Silver"),
    nt!("Copper"),
    nt!("Platinum"),
    nt!("Natural gas"),
    nt!("Wheat"),
    nt!("Corn"),
];

/// The sectors (`opentern_data::overview` names them in English, which is
/// also their key).
#[allow(dead_code)]
const SECTORS: &[&str] = &[
    nt!("Technology"),
    nt!("Communication"),
    nt!("Consumer cyclical"),
    nt!("Consumer staples"),
    nt!("Finance"),
    nt!("Health care"),
    nt!("Industrials"),
    nt!("Energy"),
    nt!("Utilities"),
    nt!("Materials"),
    nt!("Real estate"),
    nt!("Automobiles"),
    nt!("Healthcare"),
    nt!("Chemicals"),
    nt!("Power"),
    nt!("Realty"),
    nt!("Construction"),
    nt!("Telecommunication"),
    nt!("Textiles"),
    nt!("Services"),
    nt!("Oil and gas"),
    nt!("Metals and mining"),
    nt!("Media"),
    nt!("Construction materials"),
    nt!("Consumer services"),
    nt!("Consumer durables"),
    nt!("Capital goods"),
    nt!("Bitcoin and payments"),
    nt!("Layer 1"),
    nt!("Layer 2"),
    nt!("Exchange tokens"),
    nt!("Infrastructure"),
    nt!("Memes"),
    nt!("Gaming and metaverse"),
    nt!("Other"),
];

/// The prices along the top, in order (as many as fit).
const TILES: [&str; 10] = [
    "SP:SPX",
    "NASDAQ:NDX",
    "TVC:SX5E",
    "YAHOO:^IBEX",
    "TVC:US10Y",
    "CBOE:VIX",
    "FX:EURUSD",
    "COMEX:GC1!",
    "ICEEUR:BRN1!",
    "BINANCE:BTCUSDT",
];
/// The markets drawn against each other.
const MARKETS: [&str; 8] = [
    "SP:SPX",
    "NASDAQ:NDX",
    "TVC:SX5E",
    "YAHOO:^IBEX",
    "XETR:DAX",
    "TVC:UKX",
    "TVC:NI225",
    "TVC:HSI",
];
/// One of each kind of asset, compared.
const ASSETS: [&str; 10] = [
    "SP:SPX",
    "TVC:SX5E",
    "TVC:NI225",
    "TVC:DXY",
    "FX:EURUSD",
    "COMEX:GC1!",
    "COMEX:HG1!",
    "ICEEUR:BRN1!",
    "BINANCE:BTCUSDT",
    "BINANCE:ETHUSDT",
];

/// Which movers the card lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Movers {
    /// The biggest changes.
    #[default]
    Change,
    /// The ones that moved the whole market the most.
    Weight,
}

/// A table's column to sort by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Col {
    Name,
    Line,
    Last,
    Size,
    Up,
    Change(Period),
    Range,
    Best,
    Worst,
}

#[derive(Default)]
pub struct Front {
    pub world: Option<World>,
    pub error: Option<String>,
    failed: Option<Instant>,
    asked: Option<(u64, Instant)>,
    seq: u64,
    movers: Movers,
    /// World: the kind shown (None = all), and a chart in the table's place.
    pub class: Option<Class>,
    pub chart: Option<Chart>,
    charts: ChartState,
    /// Table: every stock instead of the sectors.
    pub stocks: bool,
    /// Column and whether it's biggest first.
    sort: Option<(Col, bool)>,
    world_sort: Option<(Col, bool)>,
    /// What was worked out from the market's board, on what it came from.
    digest: Option<(u64, Arc<Digest>)>,
    /// What has changed, on what it came from.
    changes: Option<(ChangesKey, Arc<Changes>)>,
    /// Where last frame drew what a click opens (tests click them).
    pub(crate) drawn: Vec<(String, Rect)>,
}

/// When the world board dates from, the market's prices (as its digest's
/// key), when the readings date from, and the language.
type ChangesKey = (i64, Option<u64>, (i64, i64), &'static str);

/// A market's numbers for one period, kept until its prices change.
pub(crate) struct Digest {
    breadth: Breadth,
    /// (sector, change), best first.
    sectors: Vec<(String, f64)>,
    /// Best first.
    movers: Vec<Mover>,
    /// Members by how much they moved, in `BINS` steps.
    bins: [usize; BINS],
    sector_rows: Vec<TRow>,
    stock_rows: Vec<TRow>,
}

const BINS: usize = 11;

#[derive(Clone)]
struct Mover {
    symbol: Symbol,
    name: String,
    change: f64,
    /// Percentage points it put on the whole market's change.
    points: f64,
}

/// One row of a table.
#[derive(Clone)]
struct TRow {
    key: String,
    name: String,
    note: String,
    symbol: Option<Symbol>,
    last: f64,
    last_text: String,
    size: f64,
    size_text: String,
    change: [f64; PERIODS],
    /// The changes as shown, when not in percent (yields: basis points).
    text: Option<Box<[String; PERIODS]>>,
    line: Vec<f32>,
    /// Share of members up, 0 to 1.
    up: f64,
    range: Option<f64>,
    best: Option<(String, f64)>,
    worst: Option<(String, f64)>,
}

/// What a click on the page opens.
pub(crate) enum Go {
    Symbol(Symbol),
    Sector(String),
    Table(bool),
    World(Option<Class>),
    Charts(Chart),
    News,
    /// A stored series' chart.
    Series(String),
    Link(String),
}

// ------------------------------------------------------------ numbers

/// A world row's price as people quote it.
fn last_text(r: &Row) -> String {
    match r.class {
        _ if r.is_yield() => format!("{:.2}%", r.last),
        Class::Currencies if r.last < 20.0 => format!("{:.4}", r.last),
        _ => price(r.last),
    }
}

/// Its change: percent, or basis points for a yield.
pub(crate) fn change_text(r: &Row, p: Period) -> String {
    if r.is_yield() {
        crate::format::bp(r.points(p))
    } else {
        analysis::pct(r.change(p))
    }
}

/// The closes from the period's start (a month at least, or a line has
/// nothing to show).
fn line_of(history: &[(i64, f32)], p: Period) -> Vec<f32> {
    let p = if p.index() < Period::Month.index() {
        Period::Month
    } else {
        p
    };
    let from = analysis::base_time(p, analysis::now());
    let k = history.partition_point(|x| x.0 <= from).saturating_sub(1);
    history[k..].iter().map(|x| x.1).collect()
}

/// Which bin a change falls in, for the period's colour scale.
fn bin(change: f64, p: Period) -> usize {
    let half = (BINS / 2) as f64;
    let k = change / crate::overview::scale(p) * half;
    (k.round() + half).clamp(0.0, (BINS - 1) as f64) as usize
}

/// Everything the pages show about a market, for one period.
fn digest(board: &Board, p: Period) -> Digest {
    let groups = sectors(board, None);
    let mut by_sector: Vec<(String, f64)> = groups
        .iter()
        .map(|g| (g.0.clone(), weighted(&g.2, p, board.sizing)))
        .filter(|x| x.1.is_finite())
        .collect();
    by_sector.sort_by(|a, b| b.1.total_cmp(&a.1));
    // A member's points: its change by its share of the market at the
    // period's start, so they add up to the market's own change.
    let start = |m: &Member, wt: f64| match board.sizing {
        Sizing::MarketCap => wt / (1.0 + m.change(p) / 100.0),
        _ => wt,
    };
    let counted: Vec<(&Member, f64)> = groups
        .iter()
        .flat_map(|g| g.2.iter().copied())
        .filter(|(m, _)| m.change(p).is_finite() && m.change(p) > -100.0)
        .collect();
    let total: f64 = counted.iter().map(|(m, wt)| start(m, *wt)).sum();
    let mut movers: Vec<Mover> = counted
        .iter()
        .map(|(m, wt)| Mover {
            symbol: m.symbol.clone(),
            name: m.name.clone(),
            change: m.change(p),
            points: m.change(p) * start(m, *wt) / total.max(f64::MIN_POSITIVE),
        })
        .collect();
    movers.sort_by(|a, b| b.change.total_cmp(&a.change));
    let mut bins = [0; BINS];
    for m in &movers {
        bins[bin(m.change, p)] += 1;
    }
    let size_text = |v: f64| match board.sizing {
        Sizing::Equal => "—".to_string(),
        _ => money(v, &board.currency, board.market),
    };
    let sector_rows = groups
        .iter()
        .map(|(name, size, members)| {
            let mut change = [f64::NAN; PERIODS];
            for q in Period::ALL {
                change[q.index()] = weighted(members, q, board.sizing);
            }
            let known: Vec<&Member> = members
                .iter()
                .map(|x| x.0)
                .filter(|m| m.change(p).is_finite())
                .collect();
            let up = known.iter().filter(|m| m.change(p) > 0.0).count();
            let by = |a: &&&Member, b: &&&Member| a.change(p).total_cmp(&b.change(p));
            let named = |m: &&Member| (short(m), m.change(p));
            TRow {
                key: name.clone(),
                name: tr(name).to_string(),
                note: String::new(),
                symbol: None,
                last: f64::NAN,
                last_text: String::new(),
                size: *size,
                size_text: size_text(*size),
                change,
                text: None,
                line: Vec::new(),
                up: up as f64 / known.len().max(1) as f64,
                range: None,
                best: known.iter().max_by(by).map(named),
                worst: known.iter().min_by(by).map(named),
            }
        })
        .collect();
    let stock_rows = groups
        .iter()
        .flat_map(|g| g.2.iter())
        .map(|(m, _)| TRow {
            key: m.symbol.id.clone(),
            name: short(m),
            note: if m.name == short(m) {
                String::new()
            } else {
                m.name.clone()
            },
            symbol: Some(m.symbol.clone()),
            last: m.price,
            last_text: price(m.price),
            size: m.cap,
            size_text: size_text(m.cap),
            change: m.change,
            text: None,
            line: line_of(&m.history, p),
            up: f64::NAN,
            range: year_place(&m.history, m.price),
            best: None,
            worst: None,
        })
        .collect();
    Digest {
        breadth: board.breadth(p),
        sectors: by_sector,
        movers,
        bins,
        sector_rows,
        stock_rows,
    }
}

/// The world's rows as a chart's set.
fn world_set(id: &str, rows: &[&Row]) -> Set {
    let now = analysis::now();
    Set {
        id: id.to_string(),
        items: rows
            .iter()
            .map(|r| Item {
                key: r.symbol.id.clone(),
                name: tr(r.name).to_string(),
                size: f64::NAN,
                change: r.change,
                history: analysis::with_now(r.history.iter().map(|(d, c)| (*d, *c as f64)).collect(), r.last, now),
                ..Default::default()
            })
            .collect(),
        bench: None,
        parts: false,
        size_label: "",
        from_last: false,
    }
}

fn picked<'a>(world: &'a World, ids: &[&str]) -> Vec<&'a Row> {
    ids.iter().filter_map(|id| world.row(id)).collect()
}

// ------------------------------------------------------------ drawing

/// A small line of closes.
fn spark(p: &egui::Painter, r: Rect, v: &[f32], c: Color32) {
    if v.len() < 2 || r.width() < 8.0 {
        return;
    }
    let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
    let span = (hi - lo).max(f32::MIN_POSITIVE);
    let pts: Vec<Pos2> = v
        .iter()
        .enumerate()
        .map(|(i, x)| {
            pos2(
                r.left() + r.width() * i as f32 / (v.len() - 1) as f32,
                r.bottom() - (x - lo) / span * r.height(),
            )
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.4, c)));
}

/// A card's surface and title; gives back the room inside. `open` draws
/// the corner arrow of a card whose title opens its page.
fn card(ui: &mut Ui, t: &Theme, r: Rect, title: &str, note: &str, open: bool) -> (Rect, bool) {
    let pr = ui.painter().clone();
    let head = Rect::from_min_size(r.min, vec2(r.width(), 36.0));
    let resp = open.then(|| ui.interact(head, Id::new(("front-card", title)), Sense::click()));
    let hover = resp.as_ref().map_or(0.0, motion::hover);
    pr.rect(
        r,
        CornerRadius::same(12),
        t.card,
        Stroke::new(1.0, lerp_color(t.border.gamma_multiply(0.7), t.text3, hover * 0.7)),
        egui::StrokeKind::Inside,
    );
    let at = pr.text(
        r.left_top() + vec2(14.0, 12.0),
        Align2::LEFT_TOP,
        title,
        theme::semibold(13.0),
        t.text,
    );
    // The note only where all of it fits.
    let f = theme::regular(12.0);
    let end = r.right() - if open { 34.0 } else { 14.0 };
    if !note.is_empty() && at.right() + 8.0 + w::widest(ui, f.clone(), [note]) <= end {
        pr.text(
            at.right_center() + vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            note,
            f,
            t.text3,
        );
    }
    let mut clicked = false;
    if let Some(resp) = resp {
        pr.text(
            r.right_top() + vec2(-14.0, 12.0),
            Align2::RIGHT_TOP,
            ph::ARROWS_OUT_SIMPLE,
            theme::regular(13.0),
            with_alpha(t.text3, 0.45 + 0.55 * hover),
        );
        clicked = resp.on_hover_cursor(CursorIcon::PointingHand).clicked();
    }
    (
        Rect::from_min_max(r.min + vec2(12.0, 38.0), r.max - vec2(12.0, 10.0)),
        clicked,
    )
}

/// A full-width row inside a card that a click opens.
fn row_button(ui: &mut Ui, t: &Theme, r: Rect, id: Id) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    ui.painter().rect_filled(
        r.expand2(vec2(4.0, 0.0)),
        CornerRadius::same(6),
        with_alpha(t.hover_wash(), motion::hover(&resp)),
    );
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// One fact: what it's about, what it is, and how it moved.
struct Fact {
    label: String,
    what: String,
    value: String,
    /// Its sign colours the value; NaN keeps it plain.
    sign: f64,
    go: Go,
}

/// The period's facts, worked out from what's loaded.
fn facts(d: Option<&Digest>, world: Option<&World>, p: Period) -> Vec<Fact> {
    let mut out = Vec::new();
    if let Some(d) = d {
        let b = &d.breadth;
        if b.counted > 0 {
            out.push(Fact {
                label: tr("Rising").into(),
                what: trf!("{} of {}", b.advancers, b.counted),
                value: format!("{:.0}%", b.pct_advancing()),
                sign: b.advancers as f64 - b.decliners as f64,
                go: Go::Table(true),
            });
        }
        if d.sectors.len() > 1 {
            for (label, s) in [
                (tr("Best sector"), d.sectors.first()),
                (tr("Worst sector"), d.sectors.last()),
            ] {
                let Some((name, c)) = s else { continue };
                out.push(Fact {
                    label: label.into(),
                    what: tr(name).into(),
                    value: analysis::pct(*c),
                    sign: *c,
                    go: Go::Sector(name.clone()),
                });
            }
        }
        let by = |a: &&Mover, b: &&Mover| a.points.total_cmp(&b.points);
        for (label, m, up) in [
            (tr("Pushed it up most"), d.movers.iter().max_by(by), true),
            (tr("Held it back most"), d.movers.iter().min_by(by), false),
        ] {
            let Some(m) = m.filter(|m| (m.points > 0.0) == up && m.points != 0.0) else {
                continue;
            };
            out.push(Fact {
                label: label.into(),
                what: m.name.clone(),
                value: trf!("{:+.2} pts", m.points),
                sign: m.points,
                go: Go::Symbol(m.symbol.clone()),
            });
        }
    }
    if let Some(world) = world {
        let mut stocks: Vec<&Row> = world
            .rows
            .iter()
            .filter(|r| r.class == Class::Stocks && r.change(p).is_finite())
            .collect();
        stocks.sort_by(|a, b| b.change(p).total_cmp(&a.change(p)));
        if stocks.len() > 1 {
            for (label, r) in [
                (tr("Best stock market"), stocks[0]),
                (tr("Worst stock market"), stocks[stocks.len() - 1]),
            ] {
                out.push(Fact {
                    label: label.into(),
                    what: tr(r.name).into(),
                    value: change_text(r, p),
                    sign: r.change(p),
                    go: Go::Symbol(r.symbol.clone()),
                });
            }
        }
        // Whatever else moved the most, against its own usual size.
        let calm = |r: &&Row| {
            let s = match r.class {
                Class::Currencies => 0.3,
                Class::Crypto => 2.0,
                _ => 1.0,
            };
            r.change(p).abs() / s
        };
        if let Some(r) = world
            .rows
            .iter()
            .filter(|r| matches!(r.class, Class::Currencies | Class::Commodities) && r.change(p).is_finite())
            .max_by(|a, b| calm(a).total_cmp(&calm(b)))
        {
            out.push(Fact {
                label: tr("Biggest move elsewhere").into(),
                what: tr(r.name).into(),
                value: change_text(r, p),
                sign: r.change(p),
                go: Go::Symbol(r.symbol.clone()),
            });
        }
    }
    if let Some(d) = d
        && d.breadth.extremes_counted > 0
    {
        let b = &d.breadth;
        out.push(Fact {
            label: tr("At a 52-week high / low").into(),
            what: String::new(),
            value: format!("{} / {}", b.new_highs, b.new_lows),
            sign: f64::NAN,
            go: Go::Table(true),
        });
    }
    out
}

fn sign_color(t: &Theme, v: f64) -> Color32 {
    if v.is_finite() { analysis::up_down(t, v) } else { t.text }
}

fn draw_facts(ui: &mut Ui, t: &Theme, r: Rect, facts: Vec<Fact>, drawn: &mut Vec<(String, Rect)>) -> Option<Go> {
    let mut go = None;
    let fit = (r.height() / 24.0).floor().max(1.0) as usize;
    let n = facts.len().min(fit);
    let h = (r.height() / n.max(1) as f32).min(32.0);
    for (k, f) in facts.into_iter().take(n).enumerate() {
        let row = Rect::from_min_size(pos2(r.left(), r.top() + k as f32 * h), vec2(r.width(), h));
        if row_button(ui, t, row, Id::new(("front-fact", k))) {
            go = Some(f.go);
        }
        let pr = ui.painter();
        let y = row.center().y;
        let v = pr.text(
            pos2(row.right(), y),
            Align2::RIGHT_CENTER,
            &f.value,
            theme::medium(12.5),
            sign_color(t, f.sign),
        );
        let (lf, wf) = (theme::regular(12.0), theme::medium(12.5));
        let what_w = if f.what.is_empty() { 0.0 } else { row.width() * 0.36 };
        let room = v.left() - 10.0 - row.left();
        let label = crate::format::elide_to(pr, &f.label, &lf, room - what_w);
        let l = pr.text(pos2(row.left(), y), Align2::LEFT_CENTER, label, lf, t.text2);
        let what = crate::format::elide_to(pr, &f.what, &wf, v.left() - 20.0 - l.right());
        pr.text(pos2(v.left() - 10.0, y), Align2::RIGHT_CENTER, what, wf, t.text);
        drawn.push((format!("fact:{}", f.label), row));
    }
    go
}

/// In "What has changed": a column's title, a line, the gap between
/// columns.
const CHANGE_HEAD: f32 = 24.0;
const CHANGE_ROW: f32 = 38.0;
const CHANGE_GAP: f32 = 28.0;

fn change_parts(c: &Changes) -> Vec<(&str, &[Line])> {
    [
        (tr("Unusual moves"), &c.moves[..]),
        (tr("New data"), &c.data[..]),
        (tr("At an extreme"), &c.extremes[..]),
    ]
    .into_iter()
    .filter(|p| !p.1.is_empty())
    .collect()
}

/// Columns side by side in `width`, and how many are one under another.
fn change_grid(parts: usize, width: f32) -> (usize, usize) {
    let fit = ((width + CHANGE_GAP) / (250.0 + CHANGE_GAP)) as usize;
    let cols = fit.clamp(1, parts.max(1));
    (cols, parts.div_ceil(cols))
}

/// The card's height with every line shown.
fn changes_height(c: &Changes, width: f32) -> f32 {
    let parts = change_parts(c);
    let most = parts.iter().map(|p| p.1.len()).max().unwrap_or(1) as f32;
    let deep = change_grid(parts.len(), width).1.max(1) as f32;
    // The card's own margins, title included, and a hair for rounding.
    49.0 + deep * (CHANGE_HEAD + most * CHANGE_ROW)
}

/// What has changed, a column each for prices, new readings and series
/// at an edge; one with nothing to say leaves its room to the others.
fn draw_changes(
    ui: &mut Ui,
    t: &Theme,
    r: Rect,
    c: &Changes,
    waiting: bool,
    drawn: &mut Vec<(String, Rect)>,
) -> Option<Go> {
    let parts = change_parts(c);
    if parts.is_empty() {
        if waiting {
            let s = Rect::from_center_size(r.center(), vec2(20.0, 20.0));
            ui.put(s, egui::Spinner::new().size(18.0).color(t.text3));
        } else {
            let text = tr("Nothing out of the ordinary.");
            let f = theme::regular(12.5);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, text, f, t.text3);
        }
        return None;
    }
    // Side by side where they fit, one under another where they don't.
    let (cols, deep) = change_grid(parts.len(), r.width());
    let wd = (r.width() - CHANGE_GAP * (cols as f32 - 1.0)) / cols as f32;
    let h = r.height() / deep as f32;
    let mut go = None;
    for (k, (title, lines)) in parts.iter().enumerate() {
        let at = r.min + vec2((k % cols) as f32 * (wd + CHANGE_GAP), (k / cols) as f32 * h);
        let title_f = theme::regular(12.0);
        ui.painter().text(at, Align2::LEFT_TOP, *title, title_f, t.text3);
        let fit = (((h - CHANGE_HEAD) / CHANGE_ROW) as usize).max(1);
        for (n, line) in lines.iter().take(fit).enumerate() {
            let row = Rect::from_min_size(
                at + vec2(0.0, CHANGE_HEAD + n as f32 * CHANGE_ROW),
                vec2(wd, CHANGE_ROW),
            );
            if row_button(ui, t, row, Id::new(("front-change", k, n))) {
                go = Some(match &line.open {
                    Open::Symbol(s) => Go::Symbol(s.clone()),
                    Open::Series(s) => Go::Series(opentern_data::board::chart_symbol(s.id, s.view)),
                });
            }
            let pr = ui.painter();
            let (nf, wf) = (theme::medium(12.5), theme::regular(11.5));
            let v = pr.text(
                pos2(row.right(), row.top() + 11.0),
                Align2::RIGHT_CENTER,
                &line.value,
                nf.clone(),
                sign_color(t, line.sign),
            );
            let name = crate::format::elide_to(pr, &line.name, &nf, v.left() - 12.0 - row.left());
            let n = pr.text(
                pos2(row.left(), row.top() + 11.0),
                Align2::LEFT_CENTER,
                name,
                nf,
                t.text,
            );
            let room = v.left() - 12.0 - n.right() - 8.0;
            if !line.place.is_empty() && room > 40.0 {
                let place = crate::format::elide_to(pr, &line.place, &wf, room);
                let at = pos2(n.right() + 8.0, row.top() + 11.5);
                pr.text(at, Align2::LEFT_CENTER, place, wf.clone(), t.text3);
            }
            let what = crate::format::elide_to(pr, &line.what, &wf, row.width());
            pr.text(
                pos2(row.left(), row.top() + 27.0),
                Align2::LEFT_CENTER,
                what,
                wf,
                t.text2,
            );
            drawn.push((format!("change:{}", line.name), row));
        }
    }
    go
}

/// How the members moved, as columns from the biggest falls to the
/// biggest rises, over the counts and the averages.
fn draw_breadth(ui: &mut Ui, t: &Theme, r: Rect, d: &Digest, p: Period) {
    let b = &d.breadth;
    if b.counted == 0 {
        return;
    }
    let pr = ui.painter_at(r);
    // Falling, flat, rising: one bar.
    let y = r.top() + 2.0;
    let f = theme::medium(12.5);
    pr.text(
        pos2(r.left(), y),
        Align2::LEFT_TOP,
        trf!("{} down", b.decliners),
        f.clone(),
        t.down(),
    );
    pr.text(
        pos2(r.right(), y),
        Align2::RIGHT_TOP,
        trf!("{} up", b.advancers),
        f,
        t.up(),
    );
    let bar = Rect::from_min_size(pos2(r.left(), y + 21.0), vec2(r.width(), 8.0));
    let x = |n: usize| r.left() + r.width() * n as f32 / b.counted as f32;
    let (a, z) = (x(b.decliners), x(b.decliners + b.unchanged));
    pr.rect_filled(bar, CornerRadius::same(4), t.border);
    if b.decliners > 0 {
        pr.rect_filled(
            Rect::from_x_y_ranges(bar.left()..=(a - 1.0).max(bar.left()), bar.y_range()),
            CornerRadius::same(4),
            t.down(),
        );
    }
    if b.advancers > 0 {
        pr.rect_filled(
            Rect::from_x_y_ranges((z + 1.0).min(bar.right())..=bar.right(), bar.y_range()),
            CornerRadius::same(4),
            t.up(),
        );
    }
    // The averages, at the bottom.
    let share = |(above, n): (usize, usize)| {
        if n > 0 {
            format!("{:.0}%", above as f64 * 100.0 / n as f64)
        } else {
            "—".into()
        }
    };
    let lines = [
        (tr("Median change"), analysis::pct(b.median), b.median),
        (tr("Above their 50-day average"), share(b.above_sma50), f64::NAN),
        (tr("Above their 200-day average"), share(b.above_sma200), f64::NAN),
    ];
    let foot = r.bottom() - lines.len() as f32 * 22.0;
    for (k, (label, v, sign)) in lines.iter().enumerate() {
        let y = foot + k as f32 * 22.0 + 11.0;
        pr.text(
            pos2(r.left(), y),
            Align2::LEFT_CENTER,
            label,
            theme::regular(12.0),
            t.text2,
        );
        pr.text(
            pos2(r.right(), y),
            Align2::RIGHT_CENTER,
            v,
            theme::medium(12.5),
            sign_color(t, *sign),
        );
    }
    // The columns between.
    let plot = Rect::from_min_max(pos2(r.left(), bar.bottom() + 18.0), pos2(r.right(), foot - 24.0));
    if plot.height() < 30.0 {
        return;
    }
    let most = d.bins.iter().copied().max().unwrap_or(1).max(1) as f32;
    let step = plot.width() / BINS as f32;
    let half = (BINS / 2) as f64;
    for (k, n) in d.bins.iter().enumerate() {
        let c = (k as f64 - half) / half * crate::overview::scale(p);
        let h = (*n as f32 / most) * plot.height();
        let col = Rect::from_min_max(
            pos2(plot.left() + k as f32 * step + 1.5, plot.bottom() - h.max(1.0)),
            pos2(plot.left() + (k + 1) as f32 * step - 1.5, plot.bottom()),
        );
        pr.rect_filled(col, CornerRadius::same(2), fill(t, c, p));
        if *n > 0 {
            pr.text(
                pos2(col.center().x, col.top() - 2.0),
                Align2::CENTER_BOTTOM,
                n.to_string(),
                theme::regular(10.0),
                t.text3,
            );
        }
    }
    let s = crate::overview::scale(p);
    for (x, a, label) in [
        (plot.left(), Align2::LEFT_TOP, format!("≤ −{s}%")),
        (plot.center().x, Align2::CENTER_TOP, "0%".to_string()),
        (plot.right(), Align2::RIGHT_TOP, format!("≥ +{s}%")),
    ] {
        pr.text(pos2(x, plot.bottom() + 4.0), a, label, theme::regular(10.5), t.text3);
    }
}

// ------------------------------------------------------------ tables

impl Col {
    fn title(self) -> &'static str {
        match self {
            Col::Name | Col::Line => "",
            Col::Last => nt!("Last"),
            Col::Size => nt!("Size"),
            Col::Up => nt!("Rising"),
            Col::Change(p) => p.label(),
            Col::Range => nt!("52 weeks"),
            Col::Best => nt!("Best"),
            Col::Worst => nt!("Worst"),
        }
    }

    /// (width, drop order: 0 stays, the highest goes first).
    fn room(self) -> (f32, u8) {
        match self {
            Col::Name => (NAME_W, 0),
            Col::Line => (86.0, 3),
            Col::Last => (88.0, 2),
            Col::Size => (82.0, 6),
            Col::Up => (96.0, 4),
            Col::Change(Period::HalfYear) => (64.0, 5),
            Col::Change(Period::Quarter | Period::Year) => (64.0, 1),
            Col::Change(_) => (64.0, 0),
            Col::Range => (110.0, 7),
            Col::Best | Col::Worst => (112.0, 8),
        }
    }

    fn sorts(self) -> bool {
        !matches!(self, Col::Line | Col::Best | Col::Worst)
    }
}

const NAME_W: f32 = 130.0;
const ROW_H: f32 = 30.0;

/// The columns that fit `width`, least needed dropped first.
fn fit(cols: &[Col], width: f32) -> Vec<Col> {
    let mut out = cols.to_vec();
    while out.iter().map(|c| c.room().0).sum::<f32>() > width {
        let Some(k) = (0..out.len())
            .filter(|k| out[*k].room().1 > 0)
            .max_by_key(|k| (out[*k].room().1, *k))
        else {
            break;
        };
        out.remove(k);
    }
    out
}

fn sort_rows(rows: &mut [&TRow], by: (Col, bool)) {
    let (col, down) = by;
    let v = |r: &TRow| match col {
        Col::Last => r.last,
        Col::Size => r.size,
        Col::Up => r.up,
        Col::Change(p) => r.change[p.index()],
        Col::Range => r.range.unwrap_or(f64::NAN),
        _ => f64::NAN,
    };
    rows.sort_by(|a, b| {
        if col == Col::Name {
            let o = a.name.to_lowercase().cmp(&b.name.to_lowercase());
            return if down { o.reverse() } else { o };
        }
        // Unknown numbers go last either way.
        match (v(a).is_finite(), v(b).is_finite()) {
            (true, true) if down => v(b).total_cmp(&v(a)),
            (true, true) => v(a).total_cmp(&v(b)),
            (x, y) => y.cmp(&x),
        }
    });
}

/// A table with a heat cell per period. Groups come with their heading
/// (empty: none); rows sort within them. Gives back a clicked row's key.
#[allow(clippy::too_many_arguments)]
fn table(
    ui: &mut Ui,
    t: &Theme,
    id: &str,
    r: Rect,
    logos: &crate::logos::Logos,
    cols: &[Col],
    groups: &[(String, Vec<&TRow>)],
    sort: &mut Option<(Col, bool)>,
    drawn: &mut Vec<(String, Rect)>,
) -> Option<String> {
    let cols = fit(cols, r.width() - 14.0);
    let fixed: f32 = cols.iter().skip(1).map(|c| c.room().0).sum();
    let name_w = (r.width() - 14.0 - fixed).max(NAME_W);
    let xs: Vec<(Col, f32, f32)> = {
        let mut x = r.left();
        cols.iter()
            .enumerate()
            .map(|(k, c)| {
                let wd = if k == 0 { name_w } else { c.room().0 };
                x += wd;
                (*c, x - wd, wd)
            })
            .collect()
    };
    let centred = |c: Col| matches!(c, Col::Change(_) | Col::Range | Col::Up);
    // Headings: a click sorts by the column, another turns it over.
    let head = Rect::from_min_size(r.min, vec2(r.width(), 28.0));
    for (c, x, wd) in &xs {
        let cell = Rect::from_min_size(pos2(*x, head.top()), vec2(*wd, head.height()));
        let on = sort.is_some_and(|s| s.0 == *c);
        let mut color = if on { t.text } else { t.text3 };
        if c.sorts() {
            let resp = ui.interact(cell, Id::new((id, "head", c.title(), *c == Col::Name)), Sense::click());
            color = lerp_color(color, t.text, motion::hover(&resp));
            drawn.push((format!("head:{}", c.title()), cell));
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *sort = match *sort {
                    Some((s, true)) if s == *c && *c != Col::Name => Some((*c, false)),
                    Some((s, false)) if s == *c && *c == Col::Name => Some((*c, true)),
                    Some((s, _)) if s == *c => None,
                    _ => Some((*c, *c != Col::Name)),
                };
            }
        }
        let mut label = if *c == Col::Name {
            tr("Name").to_string()
        } else {
            tr(c.title()).to_string()
        };
        if on && let Some((_, down)) = *sort {
            label = format!("{label} {}", if down { ph::CARET_DOWN } else { ph::CARET_UP });
        }
        let (at, align) = match c {
            Col::Name => (cell.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER),
            _ if centred(*c) => (cell.center(), Align2::CENTER_CENTER),
            _ => (cell.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER),
        };
        ui.painter().text(at, align, label, theme::medium(11.5), color);
    }
    ui.painter().hline(
        r.x_range(),
        head.bottom(),
        Stroke::new(1.0, t.border.gamma_multiply(0.8)),
    );
    // Rows and headings in one list, only the ones in view drawn.
    enum Line<'a> {
        Head(&'a str),
        Row(&'a TRow),
    }
    let mut lines: Vec<Line> = Vec::new();
    for (name, rows) in groups {
        if !name.is_empty() {
            lines.push(Line::Head(name));
        }
        let mut rows = rows.clone();
        if let Some(by) = *sort {
            sort_rows(&mut rows, by);
        }
        lines.extend(rows.into_iter().map(Line::Row));
    }
    let body = Rect::from_min_max(pos2(r.left(), head.bottom() + 2.0), r.max);
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
    c.set_clip_rect(body.intersect(ui.clip_rect()));
    c.spacing_mut().item_spacing.y = 0.0;
    c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
    theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
    let mut open = None;
    egui::ScrollArea::vertical()
        .id_salt((id, "rows"))
        .auto_shrink([false, false])
        .show_rows(&mut c, ROW_H, lines.len(), |ui, range| {
            for k in range {
                let (row, resp) = ui.allocate_exact_size(vec2(r.width() - 14.0, ROW_H), Sense::click());
                let pr = ui.painter();
                let y = row.center().y;
                let d = match &lines[k] {
                    Line::Head(name) => {
                        pr.text(
                            pos2(row.left() + 6.0, row.bottom() - 6.0),
                            Align2::LEFT_BOTTOM,
                            name,
                            theme::semibold(12.5),
                            t.text2,
                        );
                        continue;
                    }
                    Line::Row(d) => d,
                };
                pr.rect_filled(
                    row,
                    CornerRadius::same(6),
                    with_alpha(t.hover_wash(), motion::hover(&resp)),
                );
                for (col, x, wd) in &xs {
                    let cell = Rect::from_min_size(pos2(*x, row.top()), vec2(*wd, ROW_H));
                    let right = pos2(cell.right() - 8.0, y);
                    match col {
                        Col::Name => {
                            let mut x = cell.left() + 6.0;
                            if let Some(s) = &d.symbol {
                                logos.paint(pr, t, s, pos2(x + 9.0, y), 9.0);
                                x += 25.0;
                            }
                            let f = theme::medium(12.5);
                            let name = crate::format::elide_to(pr, &d.name, &f, cell.right() - x - 4.0);
                            let n = pr.text(pos2(x, y), Align2::LEFT_CENTER, name, f, t.text);
                            let left = cell.right() - n.right() - 14.0;
                            if left > 40.0 && !d.note.is_empty() {
                                let f = theme::regular(11.5);
                                let note = crate::format::elide_to(pr, &d.note, &f, left);
                                pr.text(pos2(n.right() + 8.0, y), Align2::LEFT_CENTER, note, f, t.text3);
                            }
                        }
                        Col::Line => {
                            let up = d.line.last() >= d.line.first();
                            let c = if up { t.up() } else { t.down() };
                            spark(pr, cell.shrink2(vec2(10.0, 7.0)), &d.line, c);
                        }
                        Col::Last => {
                            pr.text(right, Align2::RIGHT_CENTER, &d.last_text, theme::regular(12.5), t.text);
                        }
                        Col::Size => {
                            pr.text(right, Align2::RIGHT_CENTER, &d.size_text, theme::regular(12.0), t.text2);
                        }
                        Col::Change(p) => {
                            let v = d.change[p.index()];
                            let r = cell.shrink2(vec2(1.5, 2.0));
                            if v.is_finite() {
                                let bg = fill(t, v, *p);
                                pr.rect_filled(r, CornerRadius::same(4), bg);
                                let s = match &d.text {
                                    Some(x) => x[p.index()].clone(),
                                    None if v.abs() >= 100.0 => format!("{v:+.0}%"),
                                    None => analysis::pct(v),
                                };
                                pr.text(r.center(), Align2::CENTER_CENTER, s, theme::medium(11.5), ink(t, bg));
                            } else {
                                pr.text(r.center(), Align2::CENTER_CENTER, "—", theme::regular(11.5), t.text3);
                            }
                        }
                        Col::Up if d.up.is_finite() => {
                            let bar = Rect::from_center_size(cell.center(), vec2(wd - 18.0, 14.0));
                            pr.rect_filled(bar, CornerRadius::same(4), with_alpha(t.down(), 0.55));
                            let up = Rect::from_min_size(bar.min, vec2(bar.width() * d.up as f32, bar.height()));
                            pr.rect_filled(up, CornerRadius::same(4), with_alpha(t.up(), 0.75));
                            pr.text(
                                bar.center(),
                                Align2::CENTER_CENTER,
                                format!("{:.0}%", d.up * 100.0),
                                theme::medium(11.0),
                                if t.dark { t.text } else { Color32::WHITE },
                            );
                        }
                        Col::Range => {
                            let Some(k) = d.range else { continue };
                            let track = Rect::from_center_size(cell.center(), vec2(wd - 26.0, 3.0));
                            pr.rect_filled(track, CornerRadius::same(2), t.border);
                            let at = pos2(track.left() + track.width() * k.clamp(0.0, 1.0) as f32, y);
                            pr.circle_filled(at, 4.0, t.text2);
                        }
                        Col::Best | Col::Worst => {
                            let who = if *col == Col::Best { &d.best } else { &d.worst };
                            let Some((name, v)) = who else { continue };
                            let f = theme::medium(11.5);
                            let c = analysis::up_down(t, *v);
                            let v = pr.text(right, Align2::RIGHT_CENTER, analysis::pct(*v), f.clone(), c);
                            let name = crate::format::elide_to(pr, name, &f, v.left() - cell.left() - 10.0);
                            pr.text(pos2(v.left() - 6.0, y), Align2::RIGHT_CENTER, name, f, t.text2);
                        }
                        Col::Up => {}
                    }
                }
                drawn.push((format!("row:{}", d.key), row));
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    open = Some(d.key.clone());
                }
            }
        });
    open
}

/// The movers in two columns: up on the left, down on the right.
fn draw_movers(
    ui: &mut Ui,
    t: &Theme,
    r: Rect,
    logos: &crate::logos::Logos,
    d: &Digest,
    by: Movers,
    drawn: &mut Vec<(String, Rect)>,
) -> Option<Go> {
    let value = |m: &Mover| match by {
        Movers::Change => m.change,
        Movers::Weight => m.points,
    };
    let mut list: Vec<&Mover> = d.movers.iter().collect();
    list.sort_by(|a, b| value(b).total_cmp(&value(a)));
    let n = ((r.height() / 28.0).floor() as usize).clamp(1, 10);
    let h = r.height() / n as f32;
    let up: Vec<&Mover> = list.iter().copied().filter(|m| value(m) > 0.0).take(n).collect();
    let down: Vec<&Mover> = list.iter().rev().copied().filter(|m| value(m) < 0.0).take(n).collect();
    let half = (r.width() - 20.0) / 2.0;
    let mut go = None;
    for (side, rows) in [up, down].iter().enumerate() {
        let left = r.left() + side as f32 * (half + 20.0);
        for (k, m) in rows.iter().enumerate() {
            let row = Rect::from_min_size(pos2(left, r.top() + k as f32 * h), vec2(half, h));
            if row_button(ui, t, row, Id::new(("front-mover", side, k))) {
                go = Some(Go::Symbol(m.symbol.clone()));
            }
            let pr = ui.painter();
            let y = row.center().y;
            logos.paint(pr, t, &m.symbol, pos2(row.left() + 9.0, y), 9.0);
            let text = match by {
                Movers::Change => analysis::pct(m.change),
                Movers::Weight => trf!("{:+.2} pts", m.points),
            };
            let v = pr.text(
                pos2(row.right(), y),
                Align2::RIGHT_CENTER,
                text,
                theme::medium(12.0),
                analysis::up_down(t, value(m)),
            );
            let f = theme::medium(12.5);
            let ticker = crate::overview::short_symbol(&m.symbol);
            let name = crate::format::elide_to(pr, &ticker, &f, v.left() - row.left() - 32.0);
            pr.text(pos2(row.left() + 24.0, y), Align2::LEFT_CENTER, name, f, t.text);
            drawn.push((format!("mover:{}", m.symbol.id), row));
        }
    }
    go
}

/// The cards of the front page, in reading order, with how many of the
/// page's columns each likes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Card {
    Facts,
    Changes,
    Markets,
    Sectors,
    Movers,
    Breadth,
    Assets,
    News,
    Returns,
}

const CARDS: [(Card, usize); 9] = [
    (Card::Facts, 1),
    (Card::Markets, 2),
    (Card::Changes, 3),
    (Card::Sectors, 1),
    (Card::Movers, 1),
    (Card::Breadth, 1),
    (Card::Assets, 1),
    (Card::News, 2),
    (Card::Returns, 3),
];

/// With two columns, in an order that leaves no half-empty row.
const CARDS_TWO: [(Card, usize); 9] = [
    (Card::Facts, 1),
    (Card::Sectors, 1),
    (Card::Changes, 2),
    (Card::Markets, 2),
    (Card::Movers, 1),
    (Card::Breadth, 1),
    (Card::News, 2),
    (Card::Assets, 1),
    (Card::Returns, 1),
];

/// Cards into rows of at most `cols` columns; a row's cards share its
/// whole width.
fn rows_of(cols: usize) -> Vec<Vec<(Card, usize)>> {
    let mut out: Vec<Vec<(Card, usize)>> = Vec::new();
    let mut used = usize::MAX;
    for (c, n) in if cols == 2 { CARDS_TWO } else { CARDS } {
        let n = n.min(cols);
        if used.saturating_add(n) > cols {
            out.push(Vec::new());
            used = 0;
        }
        used += n;
        out.last_mut().expect("just pushed").push((c, n));
    }
    out
}

impl App {
    /// The world board while a page that shows it is open. Every frame.
    pub(crate) fn poll_front(&mut self, ctx: &egui::Context) {
        let f = &mut self.front;
        let now = jiff::Timestamp::now().as_millisecond();
        let fresh = f.world.as_ref().map_or(Duration::ZERO, |x| {
            REFRESH.saturating_sub(Duration::from_millis((now - x.at).max(0) as u64))
        });
        let retry = f.failed.map_or(Duration::ZERO, |at| RETRY.saturating_sub(at.elapsed()));
        let left = fresh.max(retry);
        let waiting = f.asked.is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(90));
        if left.is_zero() && !waiting {
            f.seq += 1;
            f.asked = Some((f.seq, Instant::now()));
            self.hub.send(opentern_data::Request::World { seq: f.seq });
        }
        ctx.request_repaint_after(left.max(Duration::from_secs(1)));
    }

    pub(crate) fn world_event(&mut self, seq: u64, result: Result<World, String>) {
        let f = &mut self.front;
        if f.asked.is_none_or(|(s, _)| s != seq) {
            return;
        }
        f.asked = None;
        match result {
            Ok(mut x) => {
                let partial = f.world.as_ref().is_some_and(|old| x.fill_from(old));
                f.world = Some(x);
                f.error = partial.then(|| "No prices came this time.".into());
                f.failed = partial.then(Instant::now);
            }
            Err(e) => {
                f.error = Some(e);
                f.failed = Some(Instant::now());
            }
        }
    }

    /// The market's numbers for the period picked, worked out again when
    /// its prices, the period or the language change.
    fn digest(&mut self) -> Option<Arc<Digest>> {
        use std::hash::{Hash, Hasher};
        let board = self.overview.boards.get(&self.overview.market)?;
        let p = self.overview.period;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (board.market.key(), p.index(), board.at, crate::i18n::current().code()).hash(&mut h);
        for m in &board.members {
            m.price.to_bits().hash(&mut h);
        }
        let key = h.finish();
        if let Some((k, d)) = &self.front.digest
            && *k == key
        {
            return Some(d.clone());
        }
        let d = Arc::new(digest(board, p));
        self.front.digest = Some((key, d.clone()));
        Some(d)
    }

    /// The first of the summary's prices in one row, for Home.
    pub(crate) fn price_tiles(&mut self, ui: &mut Ui, t: &Theme) -> Option<Go> {
        self.front.drawn.clear();
        let (gap, h) = (8.0, 74.0);
        let width = ui.available_width();
        let n = ((width / 140.0) as usize).clamp(2, TILES.len());
        let (all, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
        let world = self.front.world.clone();
        let wd = (width - gap * (n as f32 - 1.0)) / n as f32;
        let mut go = None;
        for (k, id) in TILES.iter().take(n).enumerate() {
            let r = Rect::from_min_size(all.min + vec2(k as f32 * (wd + gap), 0.0), vec2(wd, h));
            let row = world.as_ref().and_then(|x| x.row(id));
            if self.tile(ui, t, r, id, row, Period::Day) {
                go = row.map(|x| Go::Symbol(x.symbol.clone()));
            }
        }
        go
    }

    pub(crate) fn front_go(&mut self, go: Go) {
        use crate::research::Page;
        match go {
            Go::Symbol(s) => self.open_symbol_synced(s),
            Go::News => self.research.page = Page::News,
            Go::Series(symbol) => self.open_series(&symbol),
            Go::Link(url) => crate::app::open_url(&url),
            Go::Sector(s) => {
                self.overview.sector = Some(s);
                self.research.page = Page::Table;
            }
            Go::Table(stocks) => {
                self.front.stocks = stocks;
                self.overview.sector = None;
                self.research.page = Page::Table;
            }
            Go::World(class) => {
                self.front.class = class;
                self.front.chart = None;
                self.research.page = Page::World;
            }
            Go::Charts(c) => {
                self.overview.sector = None;
                self.overview.chart = Some(c);
                self.overview.from_all = false;
                self.research.page = Page::Charts;
                self.save_overview();
            }
        }
    }

    /// Where the prices came from and when, at the right of a header.
    pub(crate) fn world_stamp(&self, ui: &mut Ui, t: &Theme) {
        let f = &self.front;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if f.asked.is_some() && f.world.is_some() {
                ui.add(egui::Spinner::new().size(13.0).color(t.text3));
            } else if let Some(e) = f.error.as_ref().filter(|_| f.world.is_some()) {
                ui.label(
                    egui::RichText::new(ph::WARNING_CIRCLE)
                        .font(theme::regular(14.0))
                        .color(t.warn),
                )
                .on_hover_text(trm(e).into_owned());
            }
            let Some(x) = &f.world else { return };
            let at = jiff::Timestamp::from_millisecond(x.at)
                .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
                .to_zoned(jiff::tz::TimeZone::system())
                .strftime("%H:%M")
                .to_string();
            let from = if x.demo { tr("Demo") } else { "Yahoo Finance, Binance" };
            let text = format!("{from} · {at}");
            let font = theme::regular(11.5);
            if w::widest(ui, font.clone(), [text.as_str()]) > ui.available_width() {
                return;
            }
            ui.label(egui::RichText::new(text).font(font).color(t.text3))
                .on_hover_text(tr(
                    "Prices are as delayed as each source gives them. Changes run from the last close before the period began. Yields move in basis points (bp): 100 bp is 1%.",
                ));
        });
    }

    /// The summary: what matters first.
    pub(crate) fn front_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.poll_front(ui.ctx());
        self.research_poll(ui.ctx());
        self.front.drawn.clear();
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, t.bg);
        let head = Rect::from_min_size(area.min, vec2(area.width(), crate::overview::HEADER_H));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(head.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(head.intersect(ui.clip_rect()));
        self.overview_market(&mut c, t);
        w::vdivider(&mut c, t);
        if analysis::periods(&mut c, t, &mut self.overview.period, None) {
            self.save_overview();
        }
        self.world_stamp(&mut c, t);
        let body = Rect::from_min_max(pos2(area.left() + 10.0, head.bottom()), area.max - vec2(2.0, 0.0));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("front-scroll")
            .auto_shrink([false, false]);
        // Screenshots: start scrolled (`analysis-scroll:<px>`).
        if let Some(y) = ui.ctx().data_mut(|d| d.remove_temp::<f32>(Id::new("analysis-scroll"))) {
            scroll = scroll.vertical_scroll_offset(y);
        }
        let view_h = body.height();
        let go = scroll.show(&mut c, |ui| self.front_cards(ui, t, view_h)).inner;
        if let Some(go) = go {
            self.front_go(go);
        }
    }

    fn front_cards(&mut self, ui: &mut Ui, t: &Theme, view_h: f32) -> Option<Go> {
        let gap = 12.0;
        let width = ui.available_width() - 10.0;
        let p = self.overview.period;
        let cols = if width >= 1020.0 {
            3
        } else if width >= 660.0 {
            2
        } else {
            1
        };
        // Ten prices in one row or two; fewer where even that's tight.
        let per = match (width / 128.0) as usize {
            n if n >= 10 => 10,
            n if n >= 5 => 5,
            n => n.max(2),
        };
        let tiles = TILES.len().min(per * 2);
        let tile_rows = tiles.div_ceil(per) as f32;
        let tile_h = 74.0;
        let tiles_h = tile_rows * (tile_h + 8.0) + 4.0;
        let rows = rows_of(cols);
        let digest = self.digest();
        let changes = self.changes();
        // Two rows of cards to a screen where there's room for them.
        let card_h = ((view_h - tiles_h - gap * 2.0) / 2.0).clamp(290.0, 360.0);
        // What has changed takes the room it needs: a quiet day is short.
        let span = |row: &[(Card, usize)]| match row {
            [(Card::Changes, _)] => changes_height(&changes, width - 24.0).min(card_h),
            _ => card_h,
        };
        let total = tiles_h + rows.iter().map(|r| span(r) + gap).sum::<f32>();
        let (all, _) = ui.allocate_exact_size(vec2(width, total), Sense::hover());
        let world = self.front.world.clone();
        let mut go = None;

        for (k, id) in TILES.iter().take(tiles).enumerate() {
            let wd = (width - 8.0 * (per as f32 - 1.0)) / per as f32;
            let at = all.min + vec2((k % per) as f32 * (wd + 8.0), (k / per) as f32 * (tile_h + 8.0));
            let r = Rect::from_min_size(at, vec2(wd, tile_h));
            let row = world.as_ref().and_then(|x| x.row(id));
            if self.tile(ui, t, r, id, row, p) {
                go = row.map(|x| Go::Symbol(x.symbol.clone()));
            }
        }

        let mut y = all.top() + tiles_h;
        for row in &rows {
            let h = span(row);
            let units: usize = row.iter().map(|x| x.1).sum();
            let unit = (width - gap * (units as f32 - 1.0)) / units as f32;
            let mut x = all.left();
            for (which, span) in row {
                let wd = unit * *span as f32 + gap * (*span as f32 - 1.0);
                let r = Rect::from_min_size(pos2(x, y), vec2(wd, h));
                x += wd + gap;
                if ui.is_rect_visible(r)
                    && let Some(g) = self.front_card(ui, t, r, *which, world.as_ref(), digest.as_deref())
                {
                    go = Some(g);
                }
            }
            y += h + gap;
        }
        go
    }

    /// One price along the top.
    fn tile(&mut self, ui: &mut Ui, t: &Theme, r: Rect, id: &str, row: Option<&Row>, p: Period) -> bool {
        let resp = ui.interact(r, Id::new(("front-tile", id)), Sense::click());
        let hover = motion::hover(&resp);
        let pr = ui.painter_at(r);
        pr.rect(
            r,
            CornerRadius::same(10),
            t.card,
            Stroke::new(1.0, lerp_color(t.border.gamma_multiply(0.7), t.text3, hover * 0.7)),
            egui::StrokeKind::Inside,
        );
        let inner = r.shrink2(vec2(10.0, 9.0));
        let f = theme::medium(12.0);
        let Some(row) = row else {
            // Prices that couldn't come: the tile still says whose it is.
            if self.front.error.is_some()
                && let Some((_, _, name)) = opentern_data::world::LIST.iter().find(|(_, x, _)| *x == id)
            {
                let name = crate::format::elide_to(&pr, tr(name), &f, inner.width());
                pr.text(inner.min, Align2::LEFT_TOP, name, f, t.text2);
                pr.text(
                    inner.min + vec2(0.0, 18.0),
                    Align2::LEFT_TOP,
                    "—",
                    theme::semibold(15.0),
                    t.text3,
                );
            }
            return false;
        };
        let name = crate::format::elide_to(&pr, tr(row.name), &f, inner.width());
        pr.text(inner.min, Align2::LEFT_TOP, name, f, t.text2);
        pr.text(
            inner.min + vec2(0.0, 18.0),
            Align2::LEFT_TOP,
            last_text(row),
            theme::semibold(15.0),
            t.text,
        );
        let c = pr.text(
            inner.left_bottom(),
            Align2::LEFT_BOTTOM,
            change_text(row, p),
            theme::medium(12.0),
            analysis::up_down(t, row.change(p)),
        );
        let line = Rect::from_min_max(
            pos2(c.right() + 10.0, inner.bottom() - 16.0),
            inner.max - vec2(0.0, 2.0),
        );
        // In a quiet colour: at 1D the line is a month's, and one in the
        // day's colour (or its own) would contradict one of the two.
        spark(&pr, line, &line_of(&row.history, p), with_alpha(t.text2, 0.8));
        self.front.drawn.push((format!("tile:{id}"), r));
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    fn front_card(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        r: Rect,
        which: Card,
        world: Option<&World>,
        digest: Option<&Digest>,
    ) -> Option<Go> {
        let p = self.overview.period;
        let m = self.overview.market;
        let universe = m.universe();
        // A chart that needs longer than the period picked says which it
        // shows.
        let own = |c: Chart| {
            let shown = analysis::shown_period(p, Some(c));
            if shown == p { "" } else { tr(shown.label()) }
        };
        let (title, note, page) = match which {
            Card::Facts => (tr("At a glance"), tr(p.label()), None),
            Card::Changes => (tr("What has changed"), "", None),
            Card::Markets => (
                tr("Stock markets"),
                own(Chart::Performance),
                Some(Go::World(Some(Class::Stocks))),
            ),
            Card::Sectors => (tr("Sectors"), universe, Some(Go::Table(false))),
            Card::Movers => (tr("Movers"), universe, Some(Go::Table(true))),
            Card::Breadth => (tr("How broad the move is"), universe, None),
            Card::Assets => (tr("Asset by asset"), "", Some(Go::World(None))),
            Card::News => (tr("News"), "", Some(Go::News)),
            Card::Returns => (tr("Sectors, every period"), universe, Some(Go::Charts(Chart::Returns))),
        };
        let (inner, opened) = card(ui, t, r, title, note, page.is_some());
        self.front.drawn.push((format!("card:{which:?}"), r));
        if opened {
            return page;
        }
        if which == Card::News {
            return self.news_card(ui, t, inner);
        }
        if which == Card::Changes {
            let c = self.changes();
            return draw_changes(ui, t, inner, &c, world.is_none(), &mut self.front.drawn);
        }
        let from_world = matches!(which, Card::Markets | Card::Assets);
        let missing = if from_world { world.is_none() } else { digest.is_none() };
        // The facts show with either; each board says when it can't come.
        if missing && !(which == Card::Facts && world.is_some()) {
            let error = if from_world {
                self.front.error.clone()
            } else {
                self.overview.errors.get(&m).cloned()
            };
            match error {
                Some(e) => {
                    let g = ui.painter().layout(
                        trm(&e).into_owned(),
                        theme::regular(12.5),
                        t.text3,
                        inner.width() - 20.0,
                    );
                    ui.painter().galley(inner.center() - g.size() / 2.0, g, t.text3);
                }
                None => {
                    let s = Rect::from_center_size(inner.center(), vec2(20.0, 20.0));
                    ui.put(s, egui::Spinner::new().size(18.0).color(t.text3));
                }
            }
            return None;
        }
        let of_key = |key: String| world?.row(&key).map(|x| Go::Symbol(x.symbol.clone()));
        match which {
            Card::Facts => {
                let list = facts(digest, world, p);
                draw_facts(ui, t, inner, list, &mut self.front.drawn)
            }
            Card::Markets => {
                let set = world_set("front-markets", &picked(world?, &MARKETS));
                analysis::on_card(ui, t, &set, Chart::Performance, p, &mut self.front.charts, inner).and_then(of_key)
            }
            Card::Assets => {
                let set = world_set("front-assets", &picked(world?, &ASSETS));
                analysis::on_card(ui, t, &set, Chart::Ranking, p, &mut self.front.charts, inner).and_then(of_key)
            }
            Card::Sectors | Card::Returns => {
                let board = self.overview.boards.get(&m)?.clone();
                // The sectors, whatever another page is zoomed into.
                let zoom = self.overview.sector.take();
                let set = self.market_set(&board);
                self.overview.sector = zoom;
                let chart = if which == Card::Sectors {
                    Chart::Ranking
                } else {
                    Chart::Returns
                };
                analysis::on_card(ui, t, &set, chart, p, &mut self.front.charts, inner).map(Go::Sector)
            }
            Card::Movers => {
                let mut by = self.front.movers;
                let seg = Rect::from_min_size(inner.min - vec2(0.0, 4.0), vec2(inner.width(), 32.0));
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(seg));
                w::segmented_within(
                    &mut c,
                    t,
                    &mut by,
                    &[(Movers::Change, tr("By change")), (Movers::Weight, tr("By weight"))],
                    inner.width(),
                );
                self.front.movers = by;
                let list = Rect::from_min_max(pos2(inner.left(), seg.bottom() + 6.0), inner.max);
                draw_movers(ui, t, list, &self.logos, digest?, by, &mut self.front.drawn)
            }
            Card::Breadth => {
                draw_breadth(ui, t, inner, digest?, p);
                None
            }
            // Drawn above: it needs no prices.
            Card::News | Card::Changes => None,
        }
    }

    /// What has changed, worked out again when prices or readings come in.
    fn changes(&mut self) -> Arc<Changes> {
        let loaded = self.research.loaded.clone();
        let world = self.front.world.as_ref();
        let key = (
            world.map_or(0, |x| x.at),
            self.front.digest.as_ref().map(|d| d.0),
            loaded.as_ref().map_or((0, 0), |l| l.stamp),
            crate::i18n::current().code(),
        );
        if let Some((k, c)) = &self.front.changes
            && *k == key
        {
            return c.clone();
        }
        let c = Arc::new(Changes::of(
            world,
            self.overview.boards.get(&self.overview.market),
            loaded.as_ref().map(|l| &l.readings),
            &self.research.seen,
            jiff::Timestamp::now().as_millisecond(),
        ));
        self.front.changes = Some((key, c.clone()));
        c
    }

    /// The newest official headlines, as many as fit.
    fn news_card(&mut self, ui: &mut Ui, t: &Theme, r: Rect) -> Option<Go> {
        const H: f32 = 46.0;
        self.news_poll(ui.ctx());
        let list = self.research.news.headlines((r.height() / H) as usize);
        if list.is_empty() {
            let f = theme::regular(12.5);
            let text = tr("No headlines right now.");
            ui.painter().text(r.center(), Align2::CENTER_CENTER, text, f, t.text3);
            return None;
        }
        let mut go = None;
        for (k, i) in list.iter().enumerate() {
            // The headline's own margin stands in the card's.
            let row = Rect::from_min_size(pos2(r.left() - 12.0, r.top() + k as f32 * H), vec2(r.width() + 24.0, H));
            if crate::research::news::headline(ui, t, row, i, true) {
                go = Some(Go::Link(i.link.clone()));
            }
        }
        go
    }

    /// Every market on the world board, as a table or a chart.
    pub(crate) fn world_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.poll_front(ui.ctx());
        self.front.drawn.clear();
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, t.bg);
        let head = Rect::from_min_size(area.min, vec2(area.width(), crate::overview::HEADER_H));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(head.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(head.intersect(ui.clip_rect()));
        c.spacing_mut().item_spacing.x = 4.0;
        // The kind: a dropdown, so the header fits the smallest window.
        let mut class = self.front.class;
        let name = |x: Option<Class>| x.map_or(tr("Everything"), |x| tr(x.label()));
        let choices: Vec<Option<Class>> = std::iter::once(None).chain(Class::ALL.map(Some)).collect();
        let widest = w::widest(
            &c,
            egui::TextStyle::Body.resolve(c.style()),
            choices.iter().map(|x| name(*x)),
        );
        w::combo("world-class")
            .selected_text(name(class))
            .width(widest + 34.0)
            .show_ui(&mut c, |ui| {
                for x in &choices {
                    w::option_value(ui, &mut class, *x, name(*x));
                }
            });
        self.front.class = class;
        w::vdivider(&mut c, t);
        if w::tool_button(&mut c, t, ph::TABLE, tr("Table"), self.front.chart.is_none(), 30.0).clicked() {
            self.front.chart = None;
        }
        let offered = [
            Chart::All,
            Chart::Performance,
            Chart::Ranking,
            Chart::Returns,
            Chart::Correlation,
        ];
        analysis::picker(&mut c, t, "world-chart", &mut self.front.chart, &offered, 200.0);
        if self.front.chart.is_some() {
            w::vdivider(&mut c, t);
            if analysis::periods(&mut c, t, &mut self.overview.period, self.front.chart) {
                self.save_overview();
            }
        }
        self.world_stamp(&mut c, t);
        let body = Rect::from_min_max(pos2(area.left() + 10.0, head.bottom() + 4.0), area.max - vec2(4.0, 6.0));
        let Some(world) = self.front.world.clone() else {
            let e = self.front.error.clone();
            if waiting(ui, t, body, e.as_deref()) {
                self.front.failed = None;
                self.front.error = None;
            }
            return;
        };
        let p = self.overview.period;
        let rows: Vec<&Row> = world
            .rows
            .iter()
            .filter(|r| class.is_none_or(|c| c == r.class))
            .collect();
        if let Some(chart) = self.front.chart {
            let set = world_set(&format!("world-{}", class.map_or("", Class::label)), &rows);
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
            c.set_clip_rect(body.intersect(ui.clip_rect()));
            match analysis::show(&mut c, t, &set, chart, p, &mut self.front.charts) {
                Some(analysis::Out::Chart(c)) => self.front.chart = Some(c),
                Some(analysis::Out::Open(key)) => {
                    if let Some(r) = world.row(&key) {
                        self.open_symbol_synced(r.symbol.clone());
                    }
                }
                None => {}
            }
            return;
        }
        let lines: Vec<(Class, TRow)> = rows
            .iter()
            .map(|r| {
                let text = r
                    .is_yield()
                    .then(|| Box::new(Period::ALL.map(|p| crate::format::bp(r.points(p)))));
                let row = TRow {
                    key: r.symbol.id.clone(),
                    name: tr(r.name).into(),
                    note: String::new(),
                    symbol: Some(r.symbol.clone()),
                    last: r.last,
                    last_text: last_text(r),
                    size: f64::NAN,
                    size_text: String::new(),
                    change: r.change,
                    text,
                    line: line_of(&r.history, Period::Year),
                    up: f64::NAN,
                    range: year_place(&r.history, r.last),
                    best: None,
                    worst: None,
                };
                (r.class, row)
            })
            .collect();
        let groups: Vec<(String, Vec<&TRow>)> = Class::ALL
            .iter()
            .filter(|c| class.is_none_or(|x| x == **c))
            .map(|c| {
                let title = if class.is_none() { tr(c.label()) } else { "" };
                let rows = lines.iter().filter(|x| x.0 == *c).map(|x| &x.1).collect();
                (title.to_string(), rows)
            })
            .collect();
        let mut cols = vec![Col::Name, Col::Last, Col::Line];
        cols.extend(Period::ALL.map(Col::Change));
        cols.push(Col::Range);
        let f = &mut self.front;
        let open = table(
            ui,
            t,
            "world",
            body,
            &self.logos,
            &cols,
            &groups,
            &mut f.world_sort,
            &mut f.drawn,
        );
        if let Some(r) = open.and_then(|key| world.row(&key)) {
            self.open_symbol_synced(r.symbol.clone());
        }
    }

    /// A market's sectors, or its stocks, with every period at once.
    pub(crate) fn table_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.front.drawn.clear();
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, t.bg);
        let head = Rect::from_min_size(area.min, vec2(area.width(), crate::overview::HEADER_H));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(head.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(head.intersect(ui.clip_rect()));
        self.overview_market(&mut c, t);
        w::vdivider(&mut c, t);
        c.add_space(4.0);
        let market = self.overview.market;
        let stock_word = if market == Market::Crypto {
            tr("Coins")
        } else {
            tr("Stocks")
        };
        // A sector zoomed into lists its own stocks.
        let mut stocks = self.front.stocks || self.overview.sector.is_some();
        if w::segmented(&mut c, t, &mut stocks, &[(false, tr("Sectors")), (true, stock_word)]) {
            self.front.stocks = stocks;
            self.overview.sector = None;
        }
        if let Some(s) = self.overview.sector.clone() {
            let label = format!("{}  {}", tr(&s), ph::X);
            if w::bar_button(&mut c, t, None, &label, tr("All sectors (Esc)"), false).clicked() {
                self.overview.sector = None;
                stocks = self.front.stocks;
            }
        }
        let body = Rect::from_min_max(pos2(area.left() + 10.0, head.bottom() + 4.0), area.max - vec2(4.0, 6.0));
        let Some(d) = self.digest() else {
            let e = self.overview.errors.get(&market).cloned();
            if waiting(ui, t, body, e.as_deref()) {
                self.overview_retry(market);
            }
            return;
        };
        let sector = self.overview.sector.clone();
        let rows: Vec<&TRow> = if stocks {
            let of = |key: &str| {
                let b = self.overview.boards.get(&market);
                b.is_some_and(|b| {
                    b.members
                        .iter()
                        .any(|m| m.symbol.id == key && Some(&m.sector) == sector.as_ref())
                })
            };
            d.stock_rows.iter().filter(|r| sector.is_none() || of(&r.key)).collect()
        } else {
            d.sector_rows.iter().collect()
        };
        let mut cols = vec![Col::Name];
        if stocks {
            cols.extend([Col::Last, Col::Line]);
        } else {
            cols.push(Col::Up);
        }
        cols.extend(Period::ALL.map(Col::Change));
        cols.push(Col::Size);
        if stocks {
            cols.push(Col::Range);
        } else {
            cols.extend([Col::Best, Col::Worst]);
        }
        let f = &mut self.front;
        let open = table(
            ui,
            t,
            if stocks { "market-stocks" } else { "market-sectors" },
            body,
            &self.logos,
            &cols,
            &[(String::new(), rows)],
            &mut f.sort,
            &mut f.drawn,
        );
        match open {
            Some(key) if stocks => {
                let s = d
                    .stock_rows
                    .iter()
                    .find(|r| r.key == key)
                    .and_then(|r| r.symbol.clone());
                if let Some(s) = s {
                    self.open_symbol_synced(s);
                }
            }
            Some(key) => self.overview.sector = Some(key),
            None => {}
        }
    }
}

/// A spinner while a board is on its way, or why it didn't come and a
/// button to ask again (true when pressed).
fn waiting(ui: &mut Ui, t: &Theme, r: Rect, error: Option<&str>) -> bool {
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
    c.add_space((r.height() * 0.35).max(0.0));
    let Some(e) = error else {
        c.vertical_centered(|ui| ui.add(egui::Spinner::new().size(22.0).color(t.text3)));
        return false;
    };
    w::empty_state(&mut c, t, ph::CLOUD_SLASH, &trm(e));
    c.vertical_centered(|ui| w::secondary(ui, tr("Try again")).clicked())
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo_board() -> Board {
        opentern_data::overview::board(Market::Us, std::path::Path::new("."), true).unwrap()
    }

    #[test]
    fn points_add_up_to_the_markets_move() {
        let b = demo_board();
        for p in [Period::Day, Period::Month] {
            let d = digest(&b, p);
            let all: Vec<(&Member, f64)> = sectors(&b, None).iter().flat_map(|g| g.2.clone()).collect();
            let sum: f64 = d.movers.iter().map(|m| m.points).sum();
            assert!((sum - weighted(&all, p, b.sizing)).abs() < 1e-9, "{sum}");
            assert_eq!(d.bins.iter().sum::<usize>(), d.breadth.counted);
            assert_eq!(d.stock_rows.len(), all.len());
            assert!(d.movers.windows(2).all(|x| x[0].change >= x[1].change));
            // Each sector's row reads as the heatmap's title.
            for r in &d.sector_rows {
                let g = sectors(&b, Some(&r.key)).remove(0);
                assert_eq!(r.change[p.index()], weighted(&g.2, p, b.sizing));
            }
        }
    }

    #[test]
    fn changes_fall_in_their_column() {
        assert_eq!(bin(0.0, Period::Day), BINS / 2);
        assert_eq!(bin(-50.0, Period::Day), 0);
        assert_eq!(bin(50.0, Period::Day), BINS - 1);
        assert!(bin(1.0, Period::Day) > BINS / 2);
    }

    #[test]
    fn facts_say_what_the_numbers_say() {
        let b = demo_board();
        let world = opentern_data::world::world(true).unwrap();
        let d = digest(&b, Period::Day);
        let list = facts(Some(&d), Some(&world), Period::Day);
        let find = |l: &str| list.iter().find(|f| f.label == l).unwrap();
        assert_eq!(find("Best sector").what, d.sectors[0].0);
        assert!(find("Best stock market").sign >= find("Worst stock market").sign);
        assert!(find("Pushed it up most").sign > 0.0);
        // With nothing loaded there's nothing to say, and with one board
        // only its own facts.
        assert!(facts(None, None, Period::Day).is_empty());
        assert!(
            facts(None, Some(&world), Period::Day)
                .iter()
                .all(|f| !f.label.contains("sector"))
        );
    }

    #[test]
    fn a_partial_answer_keeps_the_prices_it_lacks() {
        let mut d = crate::drive::Driver::new("front-partial");
        let mut old = opentern_data::world::world(true).unwrap();
        old.at -= 200_000;
        let mut coins = opentern_data::world::world(true).unwrap();
        coins.rows.retain(|r| r.class == Class::Crypto);
        for r in &mut coins.rows {
            r.last = 7.0;
        }
        let ids = |w: &World| w.rows.iter().map(|r| r.symbol.id.clone()).collect::<Vec<_>>();
        let (all, at) = (ids(&old), old.at);
        d.app.front.world = Some(old);
        d.app.front.asked = Some((900, Instant::now()));
        d.app.world_event(900, Ok(coins.clone()));
        let f = &d.app.front;
        let now = f.world.as_ref().unwrap();
        assert_eq!(ids(now), all);
        assert_eq!(now.row("BINANCE:BTCUSDT").unwrap().last, 7.0);
        // The older time shows, and it asks again.
        assert_eq!(now.at, at);
        assert!(f.error.is_some() && f.failed.is_some());

        // A day later the old ones aren't kept.
        coins.at += 2 * 86_400_000;
        d.app.front.asked = Some((901, Instant::now()));
        d.app.world_event(901, Ok(coins));
        assert_eq!(d.app.front.world.as_ref().unwrap().rows.len(), 5);
        assert!(d.app.front.error.is_none());
    }

    #[test]
    fn tiles_without_prices_say_whose_they_are() {
        let mut d = crate::drive::Driver::new("front-offline");
        d.app.home = crate::home::HomeNav::default();
        d.app.front.world = None;
        d.app.front.asked = None;
        d.app.front.error = Some(opentern_data::provider::NO_INTERNET.into());
        d.app.front.failed = Some(Instant::now());
        assert!(d.texts().iter().any(|x| x == "Nasdaq 100"));
    }

    #[test]
    fn columns_give_way_and_cards_fill_their_rows() {
        let mut cols = vec![Col::Name, Col::Last, Col::Line];
        cols.extend(Period::ALL.map(Col::Change));
        cols.push(Col::Range);
        assert_eq!(fit(&cols, 2000.0), cols);
        let tight = fit(&cols, 400.0);
        assert!(tight.contains(&Col::Name) && tight.contains(&Col::Change(Period::Day)));
        assert!(tight.iter().map(|c| c.room().0).sum::<f32>() <= 400.0);
        for n in 1..=3 {
            let rows = rows_of(n);
            assert_eq!(rows.iter().map(Vec::len).sum::<usize>(), CARDS.len());
            assert!(rows.iter().all(|r| r.iter().map(|x| x.1).sum::<usize>() <= n));
        }
    }

    #[test]
    fn unknown_numbers_sort_last_both_ways() {
        let b = demo_board();
        let mut d = digest(&b, Period::Day);
        let i = Period::Year.index();
        d.stock_rows[0].change[i] = f64::NAN;
        let odd = d.stock_rows[0].key.clone();
        for down in [true, false] {
            let mut rows: Vec<&TRow> = d.stock_rows.iter().collect();
            sort_rows(&mut rows, (Col::Change(Period::Year), down));
            assert_eq!(rows.last().unwrap().key, odd);
            let (a, z) = (rows[0].change[i], rows[rows.len() - 2].change[i]);
            assert_eq!(a > z, down);
        }
    }
}
