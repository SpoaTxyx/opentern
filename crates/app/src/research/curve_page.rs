//! The yield curves page: a curve today against the same curve a month
//! ago, a year ago or on any day picked, how each tenor has moved, the
//! two slopes people watch with their inversions, and the last Treasury
//! auctions.

use super::{card, quiet};
use crate::analysis::color;
use crate::app::App;
use crate::i18n::{nt, tr, trf};
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, Color32, Id, Layout, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_data::curves::{Curve, Kind, Point};
use std::sync::{Arc, Mutex};

const BAR_H: f32 = 44.0;
const GAP: f32 = 12.0;
const HEAD_H: f32 = 34.0;
const ROW_H: f32 = 24.0;
/// The compared curves' colours, clear of the accent.
const PAST_COLORS: [usize; 5] = [5, 0, 1, 4, 7];

/// A curve to compare the latest one with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Past {
    Week,
    Month,
    Year,
    FiveYears,
}

impl Past {
    const ALL: [Past; 4] = [Past::Week, Past::Month, Past::Year, Past::FiveYears];

    fn label(self) -> &'static str {
        match self {
            Past::Week => nt!("1 week ago"),
            Past::Month => nt!("1 month ago"),
            Past::Year => nt!("1 year ago"),
            Past::FiveYears => nt!("5 years ago"),
        }
    }

    fn before(self, d: jiff::civil::Date) -> Option<jiff::civil::Date> {
        let s = jiff::Span::new();
        d.checked_sub(match self {
            Past::Week => s.days(7),
            Past::Month => s.months(1),
            Past::Year => s.years(1),
            Past::FiveYears => s.years(5),
        })
        .ok()
    }
}

/// Where the background auctions request leaves its answer.
type Auctions = Arc<Mutex<Option<Result<Vec<opentern_data::fiscaldata::Auction>, String>>>>;

pub struct CurveState {
    pub kind: Kind,
    pub past: Vec<Past>,
    /// A day of one's own.
    pub picked: Option<jiff::civil::Date>,
    auctions: Auctions,
    asked: bool,
}

impl Default for CurveState {
    fn default() -> CurveState {
        CurveState {
            kind: Kind::Us,
            past: vec![Past::Month, Past::Year],
            picked: None,
            auctions: Default::default(),
            asked: false,
        }
    }
}

fn kind_label(k: Kind) -> &'static str {
    match k {
        Kind::Us => nt!("US Treasury"),
        Kind::UsReal => nt!("US, after inflation"),
        Kind::Euro => nt!("Euro area, AAA"),
    }
}

/// A day number as a date.
pub(super) fn date_of(day: i64) -> Option<jiff::civil::Date> {
    jiff::civil::date(1970, 1, 1)
        .checked_add(jiff::Span::new().try_days(day).ok()?)
        .ok()
}

fn day_text(day: i64) -> String {
    date_of(day)
        .map(|d| super::macro_page::day(&d.to_string()))
        .unwrap_or_default()
}

/// One line on the chart.
struct Line {
    label: String,
    col: Color32,
    points: Vec<Point>,
}

impl App {
    pub(super) fn curve_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.fetch_auctions(ui.ctx());
        let area = ui.max_rect();
        let bar = Rect::from_min_size(area.min, vec2(area.width(), BAR_H));
        let Some(loaded) = self.research.loaded.clone() else {
            ui.put(
                Rect::from_center_size(area.center(), vec2(30.0, 30.0)),
                egui::Spinner::new().size(22.0).color(t.text3),
            );
            return;
        };
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(bar.intersect(ui.clip_rect()));
        self.curve_bar(&mut c, t);

        let body = Rect::from_min_max(pos2(area.left() + 10.0, bar.bottom()), area.max);
        let empty = Curve::default();
        let curve = loaded.curves.get(&self.research.curve.kind).unwrap_or(&empty);
        let Some((last, today)) = curve.last_day().and_then(|d| Some((d, date_of(d)?))) else {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
            c.add_space(body.height() * 0.3);
            w::empty_state(
                &mut c,
                t,
                crate::icons::ph::CHART_LINE,
                tr("The curve downloads by itself, no key needed"),
            );
            return;
        };
        let mut lines = vec![Line {
            label: day_text(last),
            col: t.accent,
            points: curve.on(last),
        }];
        let state = &self.research.curve;
        let past = Past::ALL
            .iter()
            .enumerate()
            .filter(|(_, p)| state.past.contains(p))
            .filter_map(|(i, p)| Some((i + 1, tr(p.label()).to_string(), p.before(today)?)));
        let picked = state
            .picked
            .map(|d| (Past::ALL.len() + 1, super::macro_page::day(&d.to_string()), d));
        for (i, label, d) in past.chain(picked) {
            let points = opentern_data::curves::day_of(&d.to_string()).map(|d| curve.on(d));
            if let Some(points) = points.filter(|p| p.len() > 1) {
                lines.push(Line {
                    label,
                    col: color(t, PAST_COLORS[i - 1]),
                    points,
                });
            }
        }

        let mut open = None;
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        egui::ScrollArea::vertical()
            .id_salt("curve-page")
            .auto_shrink([false; 2])
            .show(&mut c, |ui| {
                let width = ui.available_width() - 10.0;
                let top = ui.cursor().min;
                // The chart, with the table beside it while there's room.
                let table_h = HEAD_H + curve.tenors.len() as f32 * ROW_H + 10.0;
                let table_w = 170.0 + 66.0 * (lines.len() as f32 - 1.0);
                let wide = width - table_w - GAP > 420.0;
                let chart_h = if wide {
                    (body.height() * 0.55).clamp(300.0, 460.0).max(table_h)
                } else {
                    320.0
                };
                let chart_w = if wide { width - table_w - GAP } else { width };
                let chart = Rect::from_min_size(top, vec2(chart_w, chart_h));
                curve_chart(ui, t, chart, &lines);
                let table = if wide {
                    Rect::from_min_size(pos2(chart.right() + GAP, top.y), vec2(table_w, chart_h))
                } else {
                    Rect::from_min_size(pos2(top.x, chart.bottom() + GAP), vec2(width, table_h))
                };
                open = tenor_table(ui, t, table, curve, &lines);
                let mut y = chart.bottom().max(table.bottom()) + GAP;

                // The slopes.
                let slopes: &[(&str, &str, &str, &'static str)] = match self.research.curve.kind {
                    Kind::Us => &[
                        ("2Y", "10Y", "UST:2S10S", nt!("10 years minus 2 years")),
                        ("3M", "10Y", "UST:3M10Y", nt!("10 years minus 3 months")),
                    ],
                    Kind::UsReal => &[("5Y", "30Y", "", nt!("30 years minus 5 years"))],
                    Kind::Euro => &[("2Y", "10Y", "", nt!("10 years minus 2 years"))],
                };
                let cols = if width > 760.0 { 2 } else { 1 };
                let w1 = (width - GAP * (cols as f32 - 1.0)) / cols as f32;
                for (i, (short, long, symbol, name)) in slopes.iter().enumerate() {
                    let at = pos2(top.x + (i % cols) as f32 * (w1 + GAP), y);
                    let r = Rect::from_min_size(at, vec2(w1, 210.0));
                    let points = curve.spread(short, long);
                    if slope_card(ui, t, r, tr(name), &points, !symbol.is_empty()) {
                        open = Some(symbol.to_string());
                    }
                    if i % cols == cols - 1 || i + 1 == slopes.len() {
                        y += 210.0 + GAP;
                    }
                }
                if self.research.curve.kind != Kind::Euro && !self.demo {
                    let r = Rect::from_min_size(pos2(top.x, y), vec2(width, 0.0));
                    y = self.auctions_card(ui, t, r) + GAP;
                }
                ui.allocate_rect(Rect::from_min_max(top, pos2(top.x + width, y)), Sense::hover());
            });
        if let Some(symbol) = open {
            self.open_series(&symbol);
        }
    }

    fn curve_bar(&mut self, ui: &mut Ui, t: &Theme) {
        let s = &mut self.research.curve;
        let kinds = Kind::ALL.map(|k| (k, tr(kind_label(k))));
        let room = ui.available_width();
        super::tabs_or_menu(ui, t, "curve-kind", &mut s.kind, &kinds, (room - 420.0).max(200.0));
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.x = 4.0;
        for p in Past::ALL {
            let on = s.past.contains(&p);
            if w::bar_button(ui, t, None, tr(p.label()), "", on).clicked() {
                if on {
                    s.past.retain(|x| *x != p);
                } else {
                    s.past.push(p);
                }
            }
        }
        if let Some(d) = w::date_picker(ui, t, Id::new("curve-date"), s.picked) {
            s.picked = Some(d);
        }
        if s.picked.is_some()
            && w::tool_button(ui, t, crate::icons::ph::X, tr("Remove the picked date"), false, 26.0).clicked()
        {
            s.picked = None;
        }
    }

    /// The latest settled Treasury auctions, asked for once per run.
    /// Shown, never stored.
    fn fetch_auctions(&mut self, ctx: &egui::Context) {
        let s = &mut self.research.curve;
        if s.asked || self.demo {
            return;
        }
        s.asked = true;
        let (out, ctx) = (s.auctions.clone(), ctx.clone());
        let _ = std::thread::Builder::new()
            .name("fiscaldata-auctions".into())
            .spawn(move || {
                let today = opentern_data::history::today_utc(opentern_data::provider_now_ms());
                let r = opentern_data::fiscaldata::fetch_recent_auctions(&today).map_err(|e| e.to_string());
                *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                ctx.request_repaint();
            });
    }

    /// The auctions card from `r`'s top; returns where it ends.
    fn auctions_card(&self, ui: &mut Ui, t: &Theme, r: Rect) -> f32 {
        let got = self
            .research
            .curve
            .auctions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let list = match &got {
            Some(Ok(l)) => &l[..l.len().min(10)],
            _ => &[],
        };
        let r = Rect::from_min_size(r.min, vec2(r.width(), HEAD_H + 10.0 + ROW_H * list.len().max(1) as f32));
        card(ui, t, r);
        let p = ui.painter().clone();
        let head = r.top() + HEAD_H / 2.0 + 1.0;
        p.text(
            pos2(r.left() + 14.0, head),
            Align2::LEFT_CENTER,
            tr("Latest US Treasury auctions"),
            theme::semibold(13.0),
            t.text,
        );
        if list.is_empty() {
            let mut c = ui.new_child(
                egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(r.left() + 14.0, r.top() + HEAD_H), r.max)),
            );
            quiet(
                &mut c,
                t,
                match got {
                    None => tr("Loading"),
                    Some(_) => tr("Fiscal Data didn't answer"),
                },
            );
            return r.bottom();
        }
        let right = r.right() - 14.0;
        for (x, s) in [(right - 140.0, tr("Yield")), (right, tr("Bid to cover"))] {
            p.text(pos2(x, head), Align2::RIGHT_CENTER, s, theme::regular(11.0), t.text3);
        }
        for (i, a) in list.iter().enumerate() {
            let y = r.top() + HEAD_H + (i as f32 + 0.5) * ROW_H;
            let cell = |x: f32, al: Align2, s: String, col: Color32| {
                p.text(pos2(x, y), al, s, theme::regular(12.5), col);
            };
            cell(
                r.left() + 14.0,
                Align2::LEFT_CENTER,
                super::macro_page::day(&a.date),
                t.text2,
            );
            cell(r.left() + 120.0, Align2::LEFT_CENTER, a.desc.clone(), t.text2);
            let or = |v: Option<String>| v.unwrap_or_else(|| "—".into());
            cell(
                right - 140.0,
                Align2::RIGHT_CENTER,
                or(a.high_yield.map(|v| format!("{v:.3}%"))),
                t.text,
            );
            cell(
                right,
                Align2::RIGHT_CENTER,
                or(a.bid_to_cover.map(|v| format!("{v:.2}"))),
                t.text,
            );
        }
        r.bottom()
    }
}

/// A round step that gives a scale of about `n` lines.
pub(super) fn nice_step(span: f64, n: f64) -> f64 {
    let raw = (span / n).max(1e-9);
    let mag = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0]
        .into_iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw * 0.999)
        .unwrap_or(10.0 * mag)
}

/// The curves over their tenors. Tenors sit by the square root of their
/// years: months keep apart and thirty years don't take half the chart.
fn curve_chart(ui: &mut Ui, t: &Theme, r: Rect, lines: &[Line]) {
    card(ui, t, r);
    let resp = ui.interact(r, ui.id().with("curve-chart"), Sense::hover());
    let p = ui.painter().clone();
    // The legend.
    let mut x = r.left() + 14.0;
    let ly = r.top() + HEAD_H / 2.0 + 1.0;
    for l in lines {
        p.line_segment([pos2(x, ly), pos2(x + 14.0, ly)], Stroke::new(2.0, l.col));
        let g = p.text(
            pos2(x + 20.0, ly),
            Align2::LEFT_CENTER,
            &l.label,
            theme::medium(12.0),
            t.text2,
        );
        x = g.right() + 18.0;
    }
    let plot = Rect::from_min_max(
        pos2(r.left() + 48.0, r.top() + HEAD_H + 8.0),
        pos2(r.right() - 24.0, r.bottom() - 30.0),
    );
    let all = || lines.iter().flat_map(|l| &l.points);
    let (lo, hi) = all().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.value), b.max(q.value)));
    let (first, last) = all().fold((f32::MAX, 0.0f32), |(a, b), q| (a.min(q.years), b.max(q.years)));
    if lo > hi || first >= last {
        return;
    }
    let step = nice_step((hi - lo).max(0.2), 5.0);
    let (lo, hi) = ((lo / step).floor() * step, (hi / step).ceil() * step);
    let hi = if hi <= lo { lo + step } else { hi };
    let fx = |years: f32| plot.left() + plot.width() * (years.sqrt() - first.sqrt()) / (last.sqrt() - first.sqrt());
    let fy = |v: f64| plot.bottom() - plot.height() * ((v - lo) / (hi - lo)) as f32;
    let mut v = lo;
    while v <= hi + step * 0.01 {
        let y = fy(v);
        let zero = v.abs() < step * 0.01;
        p.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, if zero { t.text3 } else { t.border }),
        );
        p.text(
            pos2(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            format!("{:.*}%", if step < 0.1 { 2 } else { 1 }, if zero { 0.0 } else { v }),
            theme::regular(11.0),
            t.text3,
        );
        v += step;
    }
    // Tenor labels, those that would touch left out.
    let mut tenors: Vec<(f32, &str)> = all().map(|q| (q.years, q.label)).collect();
    tenors.sort_by(|a, b| a.0.total_cmp(&b.0));
    tenors.dedup_by(|a, b| a.1 == b.1);
    let mut free = f32::MIN;
    for (years, label) in &tenors {
        let x = fx(*years);
        if x - 12.0 < free {
            continue;
        }
        p.text(
            pos2(x, plot.bottom() + 8.0),
            Align2::CENTER_TOP,
            *label,
            theme::regular(11.0),
            t.text3,
        );
        free = x + 14.0;
    }
    // The latest on top.
    for (i, l) in lines.iter().enumerate().rev() {
        let pts: Vec<Pos2> = l.points.iter().map(|q| pos2(fx(q.years), fy(q.value))).collect();
        if i == 0 {
            for q in &pts {
                p.circle_filled(*q, 3.0, l.col);
            }
        }
        p.add(egui::Shape::line(
            pts,
            Stroke::new(if i == 0 { 2.2 } else { 1.5 }, l.col),
        ));
    }
    let Some(at) = resp.hover_pos().filter(|q| plot.expand(12.0).contains(*q)) else {
        return;
    };
    let Some((years, label)) = tenors
        .iter()
        .min_by(|a, b| (fx(a.0) - at.x).abs().total_cmp(&(fx(b.0) - at.x).abs()))
        .copied()
    else {
        return;
    };
    let x = fx(years);
    p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, t.text3));
    for l in lines {
        if let Some(q) = l.points.iter().find(|q| q.label == label) {
            p.circle_filled(pos2(x, fy(q.value)), 4.0, l.col);
        }
    }
    resp.on_hover_ui_at_pointer(|ui| {
        ui.label(egui::RichText::new(label).font(theme::medium(13.0)).color(t.text));
        for l in lines {
            if let Some(q) = l.points.iter().find(|q| q.label == label) {
                ui.label(
                    egui::RichText::new(format!("{}  {:.2}%", l.label, q.value))
                        .font(theme::regular(12.0))
                        .color(l.col),
                );
            }
        }
    });
}

/// Each tenor's yield now and how far it moved from each line, in basis
/// points. A click asks for the tenor's chart.
fn tenor_table(ui: &mut Ui, t: &Theme, r: Rect, curve: &Curve, lines: &[Line]) -> Option<String> {
    card(ui, t, r);
    let p = ui.painter().clone();
    let head = r.top() + HEAD_H / 2.0 + 1.0;
    let col = |i: usize| r.right() - 14.0 - 66.0 * (lines.len() - 1 - i) as f32;
    p.text(
        pos2(col(0), head),
        Align2::RIGHT_CENTER,
        tr("Yield"),
        theme::regular(11.0),
        t.text3,
    );
    for (i, l) in lines.iter().enumerate().skip(1) {
        let y = head;
        p.line_segment(
            [pos2(col(i) - 38.0, y), pos2(col(i) - 24.0, y)],
            Stroke::new(2.0, l.col),
        );
        p.text(
            pos2(col(i), y),
            Align2::RIGHT_CENTER,
            tr("bp"),
            theme::regular(11.0),
            t.text3,
        );
    }
    let mut open = None;
    for (i, tenor) in curve.tenors.iter().enumerate() {
        let row = Rect::from_min_size(
            pos2(r.left() + 1.0, r.top() + HEAD_H + i as f32 * ROW_H),
            vec2(r.width() - 2.0, ROW_H),
        );
        let resp = ui
            .interact(row, ui.id().with(("tenor", tenor.id)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            p.rect_filled(row, 0, t.hover_wash());
        }
        let y = row.center().y;
        let text = |x: f32, al: Align2, s: String, c: Color32| {
            p.text(pos2(x, y), al, s, theme::regular(12.5), c);
        };
        text(row.left() + 13.0, Align2::LEFT_CENTER, tenor.label.to_string(), t.text2);
        let value = |l: &Line| l.points.iter().find(|q| q.label == tenor.label).map(|q| q.value);
        let now = value(&lines[0]);
        let dash = || "—".to_string();
        text(
            col(0),
            Align2::RIGHT_CENTER,
            now.map_or_else(dash, |v| format!("{v:.2}%")),
            t.text,
        );
        for (i, l) in lines.iter().enumerate().skip(1) {
            let s = match (now, value(l)) {
                (Some(a), Some(b)) => {
                    let n = ((a - b) * 100.0).round() as i64;
                    match n {
                        0 => "0".to_string(),
                        n if n > 0 => format!("+{n}"),
                        n => format!("\u{2212}{}", -n),
                    }
                }
                _ => dash(),
            };
            text(col(i), Align2::RIGHT_CENTER, s, t.text2);
        }
        if resp.clicked() {
            open = Some(tenor.id.to_string());
        }
    }
    open
}

/// A slope's history, below zero filled: those are the inversions.
/// True when clicked (and it has a chart of its own).
fn slope_card(ui: &mut Ui, t: &Theme, r: Rect, name: &str, points: &[(i64, f64)], opens: bool) -> bool {
    card(ui, t, r);
    let sense = if opens { Sense::click() } else { Sense::hover() };
    let mut resp = ui.interact(r, ui.id().with(("slope", name)), sense);
    if opens {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter().clone();
    let head = r.top() + HEAD_H / 2.0 + 1.0;
    p.text(
        pos2(r.left() + 14.0, head),
        Align2::LEFT_CENTER,
        name,
        theme::semibold(13.0),
        t.text,
    );
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return false;
    };
    let words = |v: f64| {
        let n = (v * 100.0).round() as i64;
        let s = if n < 0 {
            format!("\u{2212}{}", -n)
        } else {
            n.to_string()
        };
        if n < 0 {
            trf!("{s} bp, inverted")
        } else {
            trf!("{s} bp")
        }
    };
    p.text(
        pos2(r.right() - 14.0, head),
        Align2::RIGHT_CENTER,
        words(last.1),
        theme::medium(12.5),
        if last.1 < 0.0 { t.warn } else { t.text },
    );
    let plot = Rect::from_min_max(
        pos2(r.left() + 14.0, r.top() + HEAD_H + 4.0),
        pos2(r.right() - 14.0, r.bottom() - 24.0),
    );
    let (lo, hi) = points
        .iter()
        .fold((0.0f64, 0.0f64), |(a, b), q| (a.min(q.1), b.max(q.1)));
    let span = (hi - lo).max(0.01);
    let days = (last.0 - first.0).max(1) as f32;
    let fx = |d: i64| plot.left() + plot.width() * (d - first.0) as f32 / days;
    let fy = |v: f64| plot.bottom() - plot.height() * ((v - lo) / span) as f32;
    let zero = fy(0.0);
    // A point per pixel is all the plot can show; each keeps its lowest
    // reading, so a short inversion isn't lost.
    let mut shown: Vec<(i64, f64)> = Vec::new();
    for q in points {
        match shown.last_mut() {
            Some(l) if fx(q.0) - fx(l.0) < 1.0 => {
                if q.1 < l.1 {
                    l.1 = q.1;
                }
            }
            _ => shown.push(*q),
        }
    }
    let under = crate::motion::with_alpha(t.warn, 0.28);
    for q in shown.windows(2).filter(|q| q[0].1 < 0.0 || q[1].1 < 0.0) {
        let (a, b) = (
            pos2(fx(q[0].0), fy(q[0].1.min(0.0))),
            pos2(fx(q[1].0), fy(q[1].1.min(0.0))),
        );
        p.add(egui::Shape::convex_polygon(
            vec![pos2(a.x, zero), pos2(b.x, zero), b, a],
            under,
            Stroke::NONE,
        ));
    }
    p.line_segment(
        [pos2(plot.left(), zero), pos2(plot.right(), zero)],
        Stroke::new(1.0, t.text3),
    );
    p.add(egui::Shape::line(
        shown.iter().map(|q| pos2(fx(q.0), fy(q.1))).collect(),
        Stroke::new(1.4, t.accent),
    ));
    year_labels(&p, t, plot, first.0, last.0);
    let clicked = resp.clicked();
    if let Some(at) = resp.hover_pos().filter(|q| plot.x_range().contains(q.x)) {
        let day = first.0 + ((at.x - plot.left()) / plot.width() * days) as i64;
        let i = points.partition_point(|q| q.0 < day).min(points.len() - 1);
        let q = points[i];
        p.circle_filled(pos2(fx(q.0), fy(q.1)), 3.5, t.accent);
        resp.on_hover_text_at_pointer(format!("{} · {}", day_text(q.0), words(q.1)));
    }
    clicked && opens
}

/// Years under a plot over days, as many as fit.
pub(super) fn year_labels(p: &egui::Painter, t: &Theme, plot: Rect, first: i64, last: i64) {
    let (Some(a), Some(b)) = (date_of(first), date_of(last)) else {
        return;
    };
    let years = i32::from(b.year() - a.year()).max(1);
    let every = [1, 2, 5, 10, 20]
        .into_iter()
        .find(|n| (years / n) as f32 * 46.0 <= plot.width())
        .unwrap_or(50);
    let days = (last - first).max(1) as f32;
    for y in a.year() + 1..=b.year() {
        if i32::from(y) % every != 0 {
            continue;
        }
        let Some(d) = opentern_data::curves::day_of(&format!("{y:04}-01-01")) else {
            continue;
        };
        let x = plot.left() + plot.width() * (d - first) as f32 / days;
        if x < plot.left() + 14.0 || x > plot.right() - 14.0 {
            continue;
        }
        p.text(
            pos2(x, plot.bottom() + 6.0),
            Align2::CENTER_TOP,
            y.to_string(),
            theme::regular(11.0),
            t.text3,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;
    use crate::research::Page;
    use opentern_data::fred::Observation;
    use opentern_data::history::History;

    #[test]
    fn scales_step_by_round_numbers() {
        assert_eq!(nice_step(2.0, 5.0), 0.5);
        assert_eq!(nice_step(0.9, 5.0), 0.2);
        assert_eq!(nice_step(47.0, 5.0), 10.0);
    }

    #[test]
    fn the_curve_is_drawn_against_a_year_ago() {
        let mut d = Driver::new("curve-page");
        let mut h = History::open_at(&d.dir.join("history.db")).unwrap();
        h.register_treasury_catalog().unwrap();
        // 2Y at 5%, 10Y rising from 4% to 5.25% over 400 days: inverted
        // a year ago, not now.
        let today = jiff::Zoned::now().date();
        let line = |f: &dyn Fn(f64) -> f64| -> Vec<Observation> {
            (0..=400)
                .rev()
                .map(|i| Observation {
                    date: today.checked_sub(jiff::Span::new().days(i)).unwrap().to_string(),
                    value: f((400 - i) as f64 / 400.0),
                    published: None,
                })
                .collect()
        };
        h.store("UST:2Y", &line(&|_| 5.0), 1).unwrap();
        h.store("UST:10Y", &line(&|k| 4.0 + 1.25 * k), 1).unwrap();
        drop(h);
        d.app.open_research(Page::Curve);
        d.wait(|a| a.research.loaded.as_ref().is_some_and(|l| !l.curves.is_empty()));
        d.app.research.curve.past = vec![Past::Year];
        let texts = d.texts();
        for want in ["5.25%", "+114", "25 bp", "1 year ago"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        // A tenor's row opens its chart.
        let at = d.text_rect("5.25%").unwrap();
        d.click(at.center());
        assert_eq!(d.app.chart.symbol.id, "UST:10Y");
    }
}
