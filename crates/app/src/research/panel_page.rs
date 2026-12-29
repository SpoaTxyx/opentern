//! The person's own panels: any series they pick (stocks, coins, rates,
//! economic figures) as charts side by side, all over the same period.
//! They sit in the Macro page's tabs. The series come as the Relate
//! page's.

use super::card;
use super::macro_page::{moved, written};
use super::relate_page::{PickSeries, Slot, bar, in_four, is_rate, moved_text, name, on_board};
use super::specs::Unit;
use crate::app::App;
use crate::dialogs::{Modal, SymbolSearch};
use crate::format::decimals_for;
use crate::i18n::{nt, tr, trm};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, Layout, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

const KEPT: &str = "panels";
const GAP: f32 = 12.0;
const CARD_H: f32 = 210.0;
/// As narrow as a card gets.
const CARD_W: f32 = 300.0;
const DAY_MS: i64 = 86_400_000;
/// Charts on a panel, and panels.
const MOST: usize = 24;
const PANELS: usize = 20;

/// Days shown; 0 is all there is.
const PERIODS: [(i64, &str); 5] = [
    (91, nt!("3 months")),
    (365, nt!("1 year")),
    (1826, nt!("5 years")),
    (3652, nt!("10 years")),
    (0, nt!("Everything")),
];

type Template = (&'static str, &'static [&'static str]);
/// What a new panel can start from. Sources that need no key.
const TEMPLATES: [Template; 4] = [
    (
        nt!("Markets"),
        &[
            "SP:SPX",
            "NASDAQ:NDX",
            "TVC:SX5E",
            "CBOE:VIX",
            "UST:10Y",
            "TVC:DXY",
            "FX:EURUSD",
            "COMEX:GC1!",
            "ICEEUR:BRN1!",
            "BINANCE:BTCUSDT",
        ],
    ),
    (
        nt!("US economy"),
        &[
            "BLS:CPI.YOY",
            "BLS:CPI_CORE.YOY",
            "BLS:UNEMPLOYMENT",
            "BLS:PAYROLLS.YOY",
            "BLS:EARNINGS.YOY",
            "OECD:US_CLI",
            "UST:2Y",
            "UST:10Y",
            "UST:2S10S",
        ],
    ),
    (
        nt!("Spain and the euro"),
        &[
            "ESTAT:HICP_ES",
            "ESTAT:UNEMP_ES",
            "ESTAT:GDP_ES",
            "OECD:ES_CLI",
            "ECB:DFR",
            "ECB:EURIBOR12M",
            "ECB:ES10Y",
            "ECB:ESDE_SPREAD",
            "INE:HPI.YOY",
        ],
    ),
    (
        nt!("Crypto"),
        &[
            "BINANCE:BTCUSDT",
            "BINANCE:ETHUSDT",
            "FNG:CRYPTO",
            "CM:BTC_MVRV",
            "DERIBIT:BTC_DVOL",
            "LLAMA:STABLE_MCAP",
            "LLAMA:TVL",
            "GTP:ETH_FEES",
        ],
    ),
];

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Panel {
    name: String,
    ids: Vec<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Kept {
    /// Whether the Macro page was showing them.
    on: bool,
    at: usize,
    days: i64,
    panels: Vec<Panel>,
}

pub struct Panels {
    ready: bool,
    pub(super) on: bool,
    at: usize,
    days: i64,
    panels: Vec<Panel>,
    /// The name being typed.
    naming: Option<String>,
}

impl Default for Panels {
    fn default() -> Panels {
        Panels {
            ready: false,
            on: false,
            at: 0,
            days: 365,
            panels: Vec::new(),
            naming: None,
        }
    }
}

fn from_template(t: &Template) -> Panel {
    Panel {
        name: tr(t.0).to_string(),
        ids: t.1.iter().map(|s| s.to_string()).collect(),
    }
}

/// The last value, as the boards write it, or as a price.
fn value_text(id: &str, v: f64) -> String {
    match unit(id) {
        Some(u) => written(u, v),
        None if id.starts_with("FX:") && v.abs() < 10.0 => crate::format::grouped(v, 4),
        None if v.abs() >= 10_000.0 => crate::format::grouped(v, 0),
        None if v.abs() >= 1.0 => crate::format::grouped(v, 2),
        None => crate::format::grouped(v, 5),
    }
}

fn unit(id: &str) -> Option<Unit> {
    if id.ends_with(".YOY") || id.starts_with("UST:") {
        return Some(Unit::Pct);
    }
    on_board(id).map(|(_, _, r)| match r.view {
        // The row shows the yearly change; the series itself is a level.
        opentern_data::board::View::Yoy => Unit::Num(2),
        _ => r.unit,
    })
}

/// How it changed over what's shown, and whether that's up.
fn change_text(id: &str, first: f64, last: f64) -> String {
    match unit(id) {
        Some(u) if is_rate(id) || first <= 0.0 => moved(u, last - first),
        _ if first > 0.0 => {
            let s = moved_text(last / first - 1.0, true);
            if last > first { format!("+{s}") } else { s }
        }
        _ => moved_text(last - first, false),
    }
}

/// A series that only has a point when it changes, like a central bank's
/// rate: it holds until the next one.
fn holds(points: &[(i64, f64)]) -> bool {
    let mut gaps: Vec<i64> = points.windows(2).map(|x| (x[1].0 - x[0].0) / DAY_MS).collect();
    gaps.sort_unstable();
    let (Some(mid), Some(most)) = (gaps.get(gaps.len() / 2), gaps.last()) else {
        return false;
    };
    *mid >= 10 && *most >= 3 * *mid
}

/// `holds`' points as steps, from `from` until `now`.
fn steps(points: &[(i64, f64)], from: i64, now: i64) -> Vec<(i64, f64)> {
    let mut out: Vec<(i64, f64)> = Vec::new();
    if let Some(p) = points.iter().rev().find(|p| p.0 < from) {
        out.push((from, p.1));
    }
    for p in points.iter().filter(|p| p.0 >= from) {
        if let Some(l) = out.last() {
            out.push((p.0, l.1));
        }
        out.push(*p);
    }
    if let Some(l) = out.last().filter(|l| l.0 < now) {
        out.push((now, l.1));
    }
    out
}

/// A value on the scale, which starts at `lo` with lines `step` apart.
fn axis_text(v: f64, lo: f64, step: f64) -> String {
    if v.abs() >= 10_000.0 {
        return crate::format::compact(v).replacen('-', "\u{2212}", 1);
    }
    crate::format::grouped(v, decimals_for(step, decimals_for(lo.abs(), 0)).min(6))
}

/// The points from `days` before the last one, thinned to what a card can
/// show: the lowest and the highest of each step stay.
fn shown(points: &[(i64, f64)], days: i64, now: i64) -> Vec<(i64, f64)> {
    if holds(points) {
        let from = if days == 0 { i64::MIN } else { now - days * DAY_MS };
        return steps(points, from, now);
    }
    let Some(last) = points.last() else { return Vec::new() };
    let from = if days == 0 { i64::MIN } else { last.0 - days * DAY_MS };
    let v: Vec<(i64, f64)> = points
        .iter()
        .copied()
        .filter(|p| p.0 >= from && p.1.is_finite())
        .collect();
    const STEPS: usize = 300;
    if v.len() <= STEPS * 2 {
        return v;
    }
    let mut out = vec![v[0]];
    for c in v[1..v.len() - 1].chunks(v.len().div_ceil(STEPS)) {
        let by = |a: &&(i64, f64), b: &&(i64, f64)| a.1.total_cmp(&b.1);
        if let (Some(a), Some(b)) = (c.iter().min_by(by), c.iter().max_by(by)) {
            out.push(if a.0 <= b.0 { *a } else { *b });
            if a.0 != b.0 {
                out.push(if a.0 <= b.0 { *b } else { *a });
            }
        }
    }
    out.push(v[v.len() - 1]);
    out
}

/// What was done to a card.
enum Act {
    Open(usize),
    Remove(usize),
    Move(usize, usize),
}

impl App {
    pub(super) fn panel_load(&mut self) {
        if self.research.panels.ready {
            return;
        }
        let kept: Option<Kept> = self.store.value(KEPT).and_then(|s| serde_json::from_str(&s).ok());
        let s = &mut self.research.panels;
        s.ready = true;
        if let Some(k) = kept {
            s.on |= k.on;
            (s.at, s.days, s.panels) = (k.at, k.days, k.panels);
        }
        if !PERIODS.iter().any(|p| p.0 == s.days) {
            s.days = 365;
        }
        s.panels.truncate(PANELS);
        for p in &mut s.panels {
            p.ids.truncate(MOST);
        }
        if s.panels.is_empty() {
            s.panels.push(from_template(&TEMPLATES[0]));
        }
        s.at = s.at.min(s.panels.len() - 1);
    }

    pub(super) fn panel_save(&mut self) {
        let s = &self.research.panels;
        let kept = Kept {
            on: s.on,
            at: s.at,
            days: s.days,
            panels: s.panels.clone(),
        };
        if let Ok(j) = serde_json::to_string(&kept) {
            let _ = self.store.set_value(KEPT, &j);
        }
    }

    /// Has the Macro page on a board, not on the person's panels.
    pub(crate) fn show_board(&mut self, b: super::specs::Board) {
        self.panel_load();
        self.research.panels.on = false;
        self.research.board = b;
    }

    /// Puts a series on the panel in view.
    pub(super) fn panel_add(&mut self, id: String) {
        let s = &mut self.research.panels;
        let ids = &mut s.panels[s.at].ids;
        if !ids.contains(&id) && ids.len() < MOST {
            ids.push(id);
            self.panel_save();
        }
    }

    /// Shows a panel, `panel` or `panel:<template>` in stills.
    pub(crate) fn panel_still(&mut self, i: Option<usize>) {
        self.panel_load();
        let s = &mut self.research.panels;
        s.on = true;
        if let Some(t) = i.and_then(|i| TEMPLATES.get(i)) {
            s.panels = vec![from_template(t)];
            s.at = 0;
        }
        self.open_research(super::Page::Macro);
    }

    pub(super) fn panel_page(&mut self, ui: &mut Ui, t: &Theme) {
        let body = bar(ui, 1240.0, |ui, first| {
            if first {
                self.macro_bar(ui, t);
            } else {
                self.panel_bar(ui, t);
            }
        });
        let s = &self.research.panels;
        let (ids, days) = (s.panels[s.at].ids.clone(), s.days);
        self.relate_want(ids.clone());
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        if ids.is_empty() {
            c.add_space(body.height() * 0.3);
            w::empty_state(&mut c, t, ph::CHART_LINE, tr("No charts yet"));
            c.vertical_centered(|ui| {
                if w::primary(ui, tr("Add")).clicked() {
                    self.panel_pick();
                }
            });
            return;
        }
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        let mut act = None;
        egui::ScrollArea::vertical()
            .id_salt(("panel", self.research.panels.at))
            .auto_shrink([false; 2])
            .show(&mut c, |ui| {
                let width = ui.available_width() - 10.0;
                let cols = ((width + GAP) / (CARD_W + GAP)).floor().clamp(1.0, 5.0) as usize;
                let card_w = (width - GAP * (cols as f32 - 1.0)) / cols as f32;
                let top = ui.cursor().min;
                let place = |i: usize| {
                    let at = vec2((i % cols) as f32 * (card_w + GAP), (i / cols) as f32 * (CARD_H + GAP));
                    Rect::from_min_size(top + at, vec2(card_w, CARD_H))
                };
                for (i, id) in ids.iter().enumerate() {
                    let r = place(i);
                    let over = |m: Pos2| (0..ids.len()).find(|k| place(*k).contains(m));
                    if ui.is_rect_visible(r)
                        && let Some(a) = self.panel_card(ui, t, r, i, id, days, &over)
                    {
                        act = Some(a);
                    }
                }
                let rows = ids.len().div_ceil(cols) as f32;
                let all = vec2(width, rows * (CARD_H + GAP));
                ui.allocate_rect(Rect::from_min_size(top, all), Sense::hover());
            });
        let s = &mut self.research.panels;
        let mine = &mut s.panels[s.at].ids;
        match act {
            Some(Act::Open(i)) => self.open_series(&ids[i]),
            Some(Act::Remove(i)) => {
                mine.remove(i);
                self.panel_save();
            }
            Some(Act::Move(a, b)) => {
                let id = mine.remove(a);
                mine.insert(b, id);
                self.panel_save();
            }
            None => {}
        }
    }

    fn panel_pick(&mut self) {
        self.modal = Some(Modal::Relate(Box::new(PickSeries {
            slot: Slot::Panel,
            search: SymbolSearch::for_input(),
        })));
    }

    /// Which panel, over how long, and what can be done with it.
    fn panel_bar(&mut self, ui: &mut Ui, t: &Theme) {
        let s = &mut self.research.panels;
        let mut save = false;
        if let Some(mut text) = s.naming.take() {
            let r = ui.add(w::field(&mut text).desired_width(150.0).char_limit(40));
            if !r.has_focus() && !r.lost_focus() {
                r.request_focus();
            }
            if r.lost_focus() {
                let name = text.trim();
                if !name.is_empty() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    s.panels[s.at].name = name.to_string();
                    save = true;
                }
            } else {
                s.naming = Some(text);
            }
        } else {
            let mut at = s.at;
            w::combo("panel-which")
                .selected_text(s.panels[at].name.clone())
                .width(150.0)
                .truncate()
                .show_ui(ui, |ui| {
                    for (i, p) in s.panels.iter().enumerate() {
                        w::option_value(ui, &mut at, i, p.name.clone());
                    }
                });
            save |= at != s.at;
            s.at = at;
        }
        let more = w::tool_button(ui, t, ph::DOTS_THREE, tr("More"), false, 28.0);
        egui::Popup::menu(&more).show(|ui| {
            ui.set_max_width(230.0);
            if w::menu_item(ui, t, Some(ph::PENCIL_SIMPLE), tr("Rename"), "", false).clicked() {
                s.naming = Some(s.panels[s.at].name.clone());
            }
            if s.panels.len() < PANELS {
                w::menu_rule(ui, t);
                w::menu_heading(ui, t, tr("New panel"));
                let empty: Template = (nt!("Empty"), &[]);
                for p in std::iter::once(&empty).chain(&TEMPLATES) {
                    if w::menu_item(ui, t, Some(ph::PLUS), tr(p.0), "", false).clicked() {
                        let mut new = from_template(p);
                        if new.ids.is_empty() {
                            new.name = tr("New panel").to_string();
                            s.naming = Some(new.name.clone());
                        }
                        s.panels.push(new);
                        s.at = s.panels.len() - 1;
                        save = true;
                    }
                }
            }
            if s.panels.len() > 1 {
                w::menu_rule(ui, t);
                if w::menu_danger(ui, t, Some(ph::TRASH), tr("Delete")).clicked() {
                    s.panels.remove(s.at);
                    s.at = s.at.min(s.panels.len() - 1);
                    save = true;
                }
            }
        });
        let full = s.panels[s.at].ids.len() >= MOST;
        let options = PERIODS.map(|(d, l)| (d, tr(l)));
        let mut pick = false;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !full {
                pick = w::bar_button(ui, t, Some(ph::PLUS), tr("Add"), "", false).clicked();
            }
            let room = ui.available_width();
            save |= super::tabs_or_menu(ui, t, "panel-period", &mut s.days, &options, room);
        });
        if save {
            self.panel_save();
        }
        if pick {
            self.panel_pick();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn panel_card(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        r: Rect,
        i: usize,
        id: &str,
        days: i64,
        over: &dyn Fn(Pos2) -> Option<usize>,
    ) -> Option<Act> {
        let mut act = None;
        let resp = ui.interact(r, ui.id().with(("panel-card", id)), Sense::click_and_drag());
        card(ui, t, r);
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let inside = ui.rect_contains_pointer(r) && !resp.dragged();
        if resp.dragged()
            && let Some(m) = resp.interact_pointer_pos()
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            // Where it would land.
            if let Some(k) = over(m).filter(|k| *k != i) {
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("panel-onto"), k));
            } else {
                ui.ctx()
                    .data_mut(|d| d.remove_temp::<usize>(egui::Id::new("panel-onto")));
            }
            p.rect_stroke(r, 10, Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
        }
        if ui.ctx().data(|d| d.get_temp::<usize>(egui::Id::new("panel-onto"))) == Some(i) {
            p.rect_filled(r, 10, t.hover_wash());
        }
        if resp.drag_stopped() {
            ui.ctx()
                .data_mut(|d| d.remove_temp::<usize>(egui::Id::new("panel-onto")));
            if let Some(k) = resp.interact_pointer_pos().and_then(over).filter(|k| *k != i) {
                act = Some(Act::Move(i, k));
            }
        }
        let series = self.research.relate.series.get(id);
        let v = series
            .map(|s| shown(&s.points, days, opentern_data::provider_now_ms()))
            .unwrap_or_default();
        let full = name(id);
        // The cross shows on hover, over the change.
        let cross = Rect::from_center_size(pos2(r.right() - 20.0, r.top() + 19.0), vec2(22.0, 22.0));
        let mut right = r.right() - 14.0;
        if inside {
            let x = ui.interact(cross, ui.id().with(("panel-x", id)), Sense::click());
            let col = if x.hovered() { t.text } else { t.text3 };
            p.text(cross.center(), Align2::CENTER_CENTER, ph::X, theme::regular(14.0), col);
            if x.on_hover_text(tr("Remove")).clicked() {
                return Some(Act::Remove(i));
            }
            right = cross.left() - 4.0;
        }
        if resp.clicked() {
            act = Some(Act::Open(i));
        }
        super::clipped(
            ui,
            pos2(r.left() + 14.0, r.top() + 19.0),
            Align2::LEFT_CENTER,
            &full,
            theme::semibold(13.0),
            t.text,
            right - r.left() - 14.0,
        );
        let (Some(a), Some(b)) = (v.first(), v.last()) else {
            let error = series.and_then(|s| s.error.as_deref());
            match error {
                Some(e) => {
                    let g = p.layout(trm(e).to_string(), theme::regular(12.0), t.text3, r.width() - 40.0);
                    p.galley(r.center() - g.size() / 2.0, g, t.text3);
                }
                None => {
                    let at = Rect::from_center_size(r.center(), vec2(24.0, 24.0));
                    ui.put(at, egui::Spinner::new().size(18.0).color(t.text3));
                }
            }
            return act;
        };
        let y = r.top() + 40.0;
        let end = p.text(
            pos2(r.left() + 14.0, y),
            Align2::LEFT_CENTER,
            value_text(id, b.1),
            theme::semibold(15.0),
            t.text,
        );
        p.text(
            pos2(end.right() + 10.0, y),
            Align2::LEFT_CENTER,
            change_text(id, a.1, b.1),
            theme::medium(12.5),
            // A price up is good news; a figure up may not be.
            if b.1 == a.1 || unit(id).is_some() {
                t.text2
            } else {
                crate::strategy::tone(t, b.1 - a.1)
            },
        );
        let plot = Rect::from_min_max(
            pos2(r.left() + 14.0, r.top() + 60.0),
            pos2(r.right() - 52.0, r.bottom() - 26.0),
        );
        let Some((lo, hi)) = in_four(v.iter().map(|q| q.1)).filter(|_| b.0 > a.0) else {
            return act;
        };
        let fx = |d: i64| plot.left() + plot.width() * (d - a.0) as f32 / (b.0 - a.0) as f32;
        let fy = |v: f64| plot.bottom() - plot.height() * ((v - lo) / (hi - lo)) as f32;
        for v in [lo, (lo + hi) / 2.0, hi] {
            let line = [pos2(plot.left(), fy(v)), pos2(plot.right(), fy(v))];
            p.line_segment(line, Stroke::new(1.0, t.border));
            let s = axis_text(v, lo, (hi - lo) / 2.0);
            let at = pos2(plot.right() + 8.0, fy(v));
            p.text(at, Align2::LEFT_CENTER, s, theme::regular(11.0), t.text3);
        }
        let pts: Vec<Pos2> = v.iter().map(|q| pos2(fx(q.0), fy(q.1))).collect();
        p.add(egui::Shape::line(pts, Stroke::new(1.6, t.accent)));
        // The ends' dates.
        let date = |ms: i64| {
            let long = b.0 - a.0 > 3 * 365 * DAY_MS;
            jiff::Timestamp::from_millisecond(ms)
                .map(|x| x.to_zoned(jiff::tz::TimeZone::UTC))
                .map(|z| crate::i18n::date(&z, if long { "%Y" } else { "%b %Y" }))
                .unwrap_or_default()
        };
        let y = r.bottom() - 14.0;
        let font = theme::regular(11.0);
        p.text(
            pos2(plot.left(), y),
            Align2::LEFT_CENTER,
            date(a.0),
            font.clone(),
            t.text3,
        );
        p.text(pos2(plot.right(), y), Align2::RIGHT_CENTER, date(b.0), font, t.text3);
        let on = |m: &Pos2| plot.expand(6.0).contains(*m);
        if inside && let Some(m) = resp.hover_pos().filter(on) {
            let k = (0..v.len()).min_by(|x, y| (fx(v[*x].0) - m.x).abs().total_cmp(&(fx(v[*y].0) - m.x).abs()));
            if let Some(q) = k.map(|k| v[k]) {
                let at = pos2(fx(q.0), fy(q.1));
                let line = [pos2(at.x, plot.top()), pos2(at.x, plot.bottom())];
                p.line_segment(line, Stroke::new(1.0, t.text3));
                p.circle_filled(at, 3.5, t.accent);
                let day = super::curve_page::date_of(q.0.div_euclid(DAY_MS)).map(|d| super::day(&d.to_string()));
                resp.on_hover_text_at_pointer(format!("{}\n{}", day.unwrap_or_default(), value_text(id, q.1)));
            }
        }
        act
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;
    use std::time::Instant;

    #[test]
    fn a_long_series_keeps_its_ends_and_extremes() {
        let mut v: Vec<(i64, f64)> = (0..10_000).map(|i| (i * DAY_MS, (i % 7) as f64)).collect();
        v[4321].1 = 99.0;
        let all = shown(&v, 0, 0);
        assert!(all.len() < 700);
        assert_eq!((all[0], all[all.len() - 1]), (v[0], v[9_999]));
        assert!(all.iter().any(|p| p.1 == 99.0));
        assert!(all.is_sorted_by_key(|p| p.0));
        assert_eq!(shown(&v, 30, 0).len(), 31);
        let rate = [(0, 2.0), (50, 2.25), (100, 2.5), (500, 2.75)].map(|p| (p.0 * DAY_MS, p.1));
        let day = |d: i64| d * DAY_MS;
        let held = shown(&rate, 200, day(600));
        assert_eq!(
            held,
            [(day(400), 2.5), (day(500), 2.5), (day(500), 2.75), (day(600), 2.75)]
        );
    }

    #[test]
    fn changes_read_by_what_the_series_is() {
        assert_eq!(change_text("NASDAQ:AAA", 100.0, 125.0), "+25%");
        assert_eq!(change_text("NASDAQ:AAA", 1.0, 12.0), "+1,100%");
        assert_eq!(change_text("UST:10Y", 4.0, 4.5), "+0.50");
        assert_eq!(value_text("UST:10Y", 4.5), "4.50%");
        assert_eq!(value_text("NASDAQ:AAA", 1234.5), "1,234.50");
        assert_eq!(value_text("FX:EURUSD", 1.0668), "1.0668");
        assert_eq!(
            (axis_text(1.15, 1.1, 0.05), axis_text(4.5, 3.5, 1.0)),
            ("1.15".into(), "4.5".into())
        );
        assert_eq!(name("ESTAT:HICP_ES"), "CPI, yearly · Spain");
        assert_eq!(name("BLS:CPI"), "CPI · United States");
        assert_eq!(name("BLS:CPI.YOY"), "CPI, yearly · United States");
        assert_eq!(name("BLS:PAYROLLS.YOY"), "Payrolls, yearly · United States");
    }

    #[test]
    fn a_panel_is_made_filled_and_kept() {
        let mut d = Driver::new("panel-page");
        d.app.panel_still(None);
        assert!(
            !d.app.research.panels.panels[0].ids.is_empty(),
            "it starts with something"
        );
        d.app.research.panels.panels.push(Panel {
            name: "Mine".into(),
            ids: vec![],
        });
        d.app.research.panels.at = 1;
        assert!(d.texts().iter().any(|x| x == "No charts yet"));
        for id in ["NASDAQ:AAA", "NASDAQ:BBB", "NASDAQ:AAA"] {
            let s = d.app.research.relate.series.entry(id.into()).or_default();
            s.asked = Some(Instant::now());
            s.points = (0..400).map(|k| (k * DAY_MS, 100.0 + k as f64)).collect();
            d.app.panel_add(id.into());
        }
        let texts = d.texts();
        for want in ["Mine", "AAA", "BBB", "499.00"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        d.app.research.panels = Panels::default();
        d.app.panel_load();
        let s = &d.app.research.panels;
        assert!(s.on && s.at == 1);
        assert_eq!(s.panels[1].ids, ["NASDAQ:AAA", "NASDAQ:BBB"], "once each");
    }

    #[test]
    fn a_symbol_found_in_the_search_goes_on_the_panel() {
        use egui::{Event, Key, Modifiers};
        let mut d = Driver::new("panel-search");
        d.app.panel_still(None);
        d.app.research.panels.panels[0].ids.clear();
        d.texts();
        d.app.panel_pick();
        d.frame(vec![]);
        for ch in "ETH".chars() {
            d.frame(vec![Event::Text(ch.to_string())]);
        }
        d.wait(|a| match &a.modal {
            Some(Modal::Relate(s)) => s.search.query == "ETH" && s.search.got == s.search.seq,
            _ => false,
        });
        d.key(Key::Enter, Modifiers::NONE);
        d.wait(|a| a.modal.is_none());
        assert_eq!(d.app.research.panels.panels[0].ids, ["BINANCE:ETHUSDT"]);
    }
}
