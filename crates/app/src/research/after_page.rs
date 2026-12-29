//! What a market did after something happened: the days a series fell or
//! rose so much, or crossed a level, and how the market went after them
//! against how it usually goes. The sums are in
//! `opentern_engine::after`. It's the Relate page's second way.

use super::card;
use super::curve_page::date_of;
use super::relate_page::{PickSeries, Slot, bar, in_four, is_rate, moved_text, name, title};
use crate::analysis::color;
use crate::app::App;
use crate::dialogs::{Modal, SymbolSearch};
use crate::i18n::{nt, tr, trf};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align2, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_engine::after::{self, Days, Step, Study, TERMS, When};
use std::sync::Arc;

const KEPT: &str = "after";
const GAP: f32 = 12.0;
const HEAD_H: f32 = 34.0;
const ROW_H: f32 = 28.0;
const DAY_MS: i64 = 86_400_000;
/// Over how many days a fall or a rise is measured.
const OVER: [i64; 4] = [1, 7, 30, 365];

/// What's watched, what it does, how much, over how long, and the market
/// to follow after it. Sources that need no key.
type Example = (&'static str, When, f64, i64, &'static str);
const EXAMPLES: [Example; 7] = [
    ("AMEX:SPY", When::Falls, 10.0, 30, "AMEX:SPY"),
    ("CBOE:VIX", When::Above, 30.0, 7, "AMEX:SPY"),
    ("UST:2S10S", When::Below, 0.0, 30, "AMEX:SPY"),
    ("NYMEX:CL1!", When::Rises, 20.0, 30, "AMEX:SPY"),
    ("BINANCE:BTCUSDT", When::Falls, 20.0, 7, "BINANCE:BTCUSDT"),
    ("FNG:CRYPTO", When::Below, 15.0, 7, "BINANCE:BTCUSDT"),
    ("BINANCE:BTCUSDT", When::Rises, 20.0, 7, "BINANCE:ETHUSDT"),
];

struct Work {
    study: Study,
    /// Whether the market's changes are shares, or plain differences.
    share: bool,
}

pub struct After {
    ready: bool,
    watched: String,
    when: When,
    amount: f64,
    over: i64,
    pub(super) market: String,
    version: u64,
    work: Option<((u64, u64), Arc<Work>)>,
}

impl Default for After {
    fn default() -> After {
        let mut a = After {
            ready: false,
            watched: String::new(),
            when: When::Falls,
            amount: 0.0,
            over: 7,
            market: String::new(),
            version: 0,
            work: None,
        };
        a.example(0);
        a.ready = false;
        a
    }
}

fn key(w: When) -> &'static str {
    match w {
        When::Falls => "falls",
        When::Rises => "rises",
        When::Above => "above",
        When::Below => "below",
    }
}

const WHENS: [When; 4] = [When::Falls, When::Rises, When::Above, When::Below];

fn when_label(w: When) -> &'static str {
    match w {
        When::Falls => nt!("falls at least"),
        When::Rises => nt!("rises at least"),
        When::Above => nt!("goes above"),
        When::Below => nt!("goes below"),
    }
}

fn over_label(days: i64) -> &'static str {
    match days {
        1 => nt!("in a day"),
        7 => nt!("in a week"),
        30 => nt!("in a month"),
        _ => nt!("in a year"),
    }
}

fn term_label(days: i64) -> &'static str {
    match days {
        7 => nt!("1 week"),
        30 => nt!("1 month"),
        91 => nt!("3 months"),
        182 => nt!("6 months"),
        _ => nt!("1 year"),
    }
}

fn day_text(day: i64) -> String {
    date_of(day).map(|d| super::day(&d.to_string())).unwrap_or_default()
}

/// Signed, as a change.
fn signed(v: f64, share: bool) -> String {
    // A change too small to show has no sign.
    let s = moved_text(v, share);
    if !s.contains(|c: char| ('1'..='9').contains(&c)) {
        moved_text(0.0, share)
    } else if v > 0.0 {
        format!("+{s}")
    } else {
        s
    }
}

impl After {
    /// Sets one of the examples.
    pub fn example(&mut self, i: usize) {
        let e = EXAMPLES[i.min(EXAMPLES.len() - 1)];
        (self.watched, self.when, self.amount, self.over) = (e.0.into(), e.1, e.2, e.3);
        self.market = e.4.into();
        self.version += 1;
        self.ready = true;
    }

    /// Another series is watched: a level of the last one says nothing
    /// about it.
    pub(super) fn watch(&mut self, id: String) {
        self.watched = id;
        if matches!(self.when, When::Above | When::Below) {
            (self.when, self.amount, self.over) = (When::Falls, if is_rate(&self.watched) { 0.5 } else { 10.0 }, 30);
        }
    }
}

impl App {
    fn after_load(&mut self) {
        if self.research.after.ready {
            return;
        }
        self.research.after.ready = true;
        let Some(v) = self
            .store
            .value(KEPT)
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        else {
            return;
        };
        let a = &mut self.research.after;
        if let (Some(x), Some(m), Some(n)) = (v["watched"].as_str(), v["market"].as_str(), v["amount"].as_f64()) {
            (a.watched, a.market, a.amount) = (x.into(), m.into(), n);
            a.when = WHENS.into_iter().find(|w| v["when"] == key(*w)).unwrap_or(When::Falls);
            a.over = v["over"].as_i64().filter(|d| OVER.contains(d)).unwrap_or(30);
        }
    }

    pub(super) fn after_changed(&mut self) {
        let a = &mut self.research.after;
        a.version += 1;
        let kept = serde_json::json!({
            "watched": a.watched, "market": a.market, "amount": a.amount, "when": key(a.when), "over": a.over,
        });
        let _ = self.store.set_value(KEPT, &kept.to_string());
    }

    fn after_work(&mut self) -> Option<Arc<Work>> {
        let r = &self.research.relate;
        let a = &self.research.after;
        let at = (a.version, r.version);
        if let Some((k, w)) = &a.work
            && *k == at
        {
            return Some(w.clone());
        }
        let of = |id: &str| -> Option<Days> {
            let s = r.series.get(id).filter(|s| !s.points.is_empty())?;
            let v = s.points.iter().filter(|p| p.1.is_finite());
            Some(v.map(|p| (p.0.div_euclid(DAY_MS), p.1)).collect())
        };
        let share = |id: &str, d: &Days| !is_rate(id) && d.values().all(|v| *v > 0.0);
        let (x, m) = (of(&a.watched)?, of(&a.market)?);
        let part = share(&a.watched, &x);
        let change = matches!(a.when, When::Falls | When::Rises);
        let amount = if change && part { a.amount / 100.0 } else { a.amount };
        let days = after::events(&x, a.when, amount, a.over, part);
        let share = share(&a.market, &m);
        let w = Arc::new(Work {
            study: after::study(&m, &days, share),
            share,
        });
        self.research.after.work = Some((at, w.clone()));
        Some(w)
    }

    pub(super) fn after_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.after_load();
        let a = &self.research.after;
        let ids = [a.watched.clone(), a.market.clone()];
        self.relate_want(ids.clone());
        let body = bar(ui, 1120.0, |ui, first| {
            if first {
                self.relate_mode(ui, t);
                self.after_examples(ui);
            } else {
                // The names take what the rest leaves.
                let max = ((ui.available_width() - 500.0) / 2.0).clamp(40.0, 150.0);
                self.after_event(ui, t, max);
                self.after_market(ui, t, max);
            }
        });
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        let Some(work) = self.after_work() else {
            self.research.relate.waiting(&mut c, t, &ids);
            return;
        };
        if work.study.events.is_empty() {
            c.add_space(body.height() * 0.3);
            w::empty_state(
                &mut c,
                t,
                ph::CLOCK_COUNTER_CLOCKWISE,
                tr("It hasn't happened in the years there are"),
            );
            return;
        }
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        egui::ScrollArea::vertical()
            .id_salt("after")
            .auto_shrink([false; 2])
            .show(&mut c, |ui| self.after_body(ui, t, &work));
    }

    /// "When [S&P 500] [falls at least] [10 %] [in a month]".
    fn after_event(&mut self, ui: &mut Ui, t: &Theme, max: f32) {
        let a = &mut self.research.after;
        let mut changed = false;
        let word = |ui: &mut Ui, s: &str| {
            ui.label(egui::RichText::new(s).font(theme::regular(13.0)).color(t.text2));
        };
        word(ui, tr("When"));
        let full = name(&a.watched);
        let shown = crate::format::elide_to(ui.painter(), &full, &theme::medium(13.0), max);
        let resp = w::secondary(ui, &shown);
        let pick = resp.clicked();
        resp.on_hover_text(format!("{full}\n{}", a.watched));
        let was = (a.when, a.over);
        w::combo("after-when")
            .selected_text(tr(when_label(a.when)))
            .width(130.0)
            .show_ui(ui, |ui| {
                for x in WHENS {
                    w::option_value(ui, &mut a.when, x, tr(when_label(x)));
                }
            });
        let change = matches!(a.when, When::Falls | When::Rises);
        let was_change = matches!(was.0, When::Falls | When::Rises);
        if change != was_change {
            // A 10 % fall isn't a level of 10: starts from its last value.
            let last = self
                .research
                .relate
                .series
                .get(&a.watched)
                .and_then(|s| s.points.last());
            a.amount = match (change, last) {
                (false, Some(p)) => (p.1 * 100.0).round() / 100.0,
                _ if is_rate(&a.watched) => 0.5,
                _ => 10.0,
            };
        }
        let percent = change && !is_rate(&a.watched);
        let range = if change { 0.0..=1e6 } else { -1e12..=1e12 };
        let r = ui.add(
            egui::DragValue::new(&mut a.amount)
                .speed(0.1)
                .range(range)
                .max_decimals(2)
                .suffix(if percent { " %" } else { "" })
                .custom_parser(|s| w::typed_number(s.trim_end_matches(['%', ' ']), None)),
        );
        changed |= r.changed();
        if change {
            w::combo("after-over")
                .selected_text(tr(over_label(a.over)))
                .width(110.0)
                .show_ui(ui, |ui| {
                    for d in OVER {
                        w::option_value(ui, &mut a.over, d, tr(over_label(d)));
                    }
                });
        }
        changed |= was != (a.when, a.over);
        if changed {
            self.after_changed();
        }
        if pick {
            self.after_pick(Slot::Watched);
        }
    }

    fn after_market(&mut self, ui: &mut Ui, t: &Theme, max: f32) {
        ui.label(
            egui::RichText::new(tr("what did it do:"))
                .font(theme::regular(13.0))
                .color(t.text2),
        );
        let a = &mut self.research.after;
        let full = name(&a.market);
        let shown = crate::format::elide_to(ui.painter(), &full, &theme::medium(13.0), max);
        let resp = w::secondary(ui, &shown);
        let pick = resp.clicked();
        resp.on_hover_text(format!("{full}\n{}", a.market));
        if pick {
            self.after_pick(Slot::Market);
        }
    }

    fn after_examples(&mut self, ui: &mut Ui) {
        let mut example = None;
        w::combo("after-examples")
            .selected_text(tr("Examples"))
            .width(110.0)
            .show_ui(ui, |ui| {
                for (i, e) in EXAMPLES.iter().enumerate() {
                    let change = matches!(e.1, When::Falls | When::Rises);
                    let amount = format!("{}{}", e.2, if change { " %" } else { "" });
                    let mut s = format!("{} {} {amount}", name(e.0), tr(when_label(e.1)));
                    if e.0 != e.4 {
                        s = format!("{s} · {}", name(e.4));
                    }
                    w::option_value(ui, &mut example, Some(i), s);
                }
            });
        if let Some(i) = example {
            self.research.after.example(i);
            self.after_changed();
        }
    }

    fn after_pick(&mut self, slot: Slot) {
        self.modal = Some(Modal::Relate(Box::new(PickSeries {
            slot,
            search: SymbolSearch::for_input(),
        })));
    }

    fn after_body(&mut self, ui: &mut Ui, t: &Theme, work: &Work) {
        let width = ui.available_width() - 10.0;
        let top = ui.cursor().min;
        let s = &work.study;
        let market = name(&self.research.after.market);
        let (month, year) = (&s.terms[1], &s.terms[4]);
        let toned = |v: &after::Term| {
            if v.clear() {
                crate::strategy::tone(t, v.median)
            } else {
                t.text
            }
        };
        let last = &s.events[0];
        let some = |v: &after::Term| {
            if v.times == 0 {
                "—".to_string()
            } else {
                signed(v.median, work.share)
            }
        };
        let figures: [super::Figure; 4] = [
            (
                tr("Times it happened"),
                match s.events.last().and_then(|e| date_of(e.day)) {
                    Some(d) => trf!("{} since {}", s.events.len(), d.year()),
                    None => s.events.len().to_string(),
                },
                t.text,
                nt!(
                    "From the day it starts to hold, and at least a month after the last one. Monthly figures count from about when they come out"
                ),
            ),
            (tr("The last time"), day_text(last.day), t.text, ""),
            (
                tr("Median a month later"),
                some(month),
                toned(month),
                nt!("Half the times it did better and half worse"),
            ),
            (
                tr("Median a year later"),
                some(year),
                toned(year),
                nt!("Half the times it did better and half worse"),
            ),
        ];
        let mut y = super::figures(ui, t, top, width, &figures) + GAP;
        let r = Rect::from_min_size(pos2(top.x, y), vec2(width, 270.0));
        path_chart(ui, t, r, &s.path, work.share, &market);
        y = r.bottom() + GAP;
        y = terms_table(ui, t, pos2(top.x, y), width, work) + GAP;
        y = events_table(ui, t, pos2(top.x, y), width, work) + GAP;
        ui.allocate_rect(Rect::from_min_max(top, pos2(top.x + width, y)), Sense::hover());
    }
}

/// The middle path with its two middle quarters, and the usual one.
fn path_chart(ui: &mut Ui, t: &Theme, r: Rect, path: &[Step], share: bool, market: &str) {
    card(ui, t, r);
    title(ui, t, r, &trf!("{}, from a month before to a year after", market));
    let resp = ui.interact(r, ui.id().with("after-path"), Sense::hover());
    let p = ui.painter().clone();
    let plot = Rect::from_min_max(
        pos2(r.left() + 54.0, r.top() + HEAD_H + 26.0),
        pos2(r.right() - 20.0, r.bottom() - 28.0),
    );
    let own = color(t, 0);
    // The legend.
    let mut x = r.left() + 14.0;
    let ly = r.top() + HEAD_H + 8.0;
    for (what, col) in [
        (tr("Median"), t.accent),
        (tr("Half the times"), t.accent.gamma_multiply(0.3)),
        (tr("Usual"), own),
    ] {
        p.line_segment([pos2(x, ly), pos2(x + 14.0, ly)], Stroke::new(3.0, col));
        x = p
            .text(
                pos2(x + 20.0, ly),
                Align2::LEFT_CENTER,
                what,
                theme::medium(12.0),
                t.text2,
            )
            .right()
            + 18.0;
    }
    let (Some(a), Some(b)) = (path.first(), path.last()) else {
        return;
    };
    let all = path.iter().flat_map(|s| [s.low, s.high, s.usual]);
    let Some((lo, hi)) = in_four(all).filter(|_| a.day < b.day) else {
        return;
    };
    let fx = |d: i64| plot.left() + plot.width() * (d - a.day) as f32 / (b.day - a.day) as f32;
    let fy = |v: f64| plot.bottom() - plot.height() * ((v - lo) / (hi - lo)) as f32;
    for k in 0..=4 {
        let v = lo + (hi - lo) * f64::from(k) / 4.0;
        let zero = v.abs() < (hi - lo) * 1e-6;
        p.line_segment(
            [pos2(plot.left(), fy(v)), pos2(plot.right(), fy(v))],
            Stroke::new(1.0, if zero { t.text3 } else { t.border }),
        );
        p.text(
            pos2(plot.left() - 8.0, fy(v)),
            Align2::RIGHT_CENTER,
            moved_text(if zero { 0.0 } else { v }, share),
            theme::regular(11.0),
            t.text3,
        );
    }
    let mut band = egui::Mesh::default();
    for (i, s) in path.iter().enumerate() {
        let col = t.accent.gamma_multiply(0.16);
        band.colored_vertex(pos2(fx(s.day), fy(s.high)), col);
        band.colored_vertex(pos2(fx(s.day), fy(s.low)), col);
        if i > 0 {
            let k = i as u32 * 2;
            band.add_triangle(k - 2, k - 1, k);
            band.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(band);
    let line = |of: fn(&Step) -> f64| -> Vec<Pos2> { path.iter().map(|s| pos2(fx(s.day), fy(of(s)))).collect() };
    p.add(egui::Shape::line(line(|s| s.usual), Stroke::new(1.5, own)));
    p.add(egui::Shape::line(line(|s| s.mid), Stroke::new(2.0, t.accent)));
    if (a.day..=b.day).contains(&0) {
        p.extend(egui::Shape::dashed_line(
            &[pos2(fx(0), plot.top()), pos2(fx(0), plot.bottom())],
            Stroke::new(1.0, t.text2),
            4.0,
            4.0,
        ));
    }
    let mut free = f32::MIN;
    for (d, s) in std::iter::once((0, tr("The day"))).chain(TERMS.map(|d| (d, tr(term_label(d))))) {
        if d == 7 || !(a.day..=b.day + 5).contains(&d) {
            continue;
        }
        let g = p.layout_no_wrap(s.to_string(), theme::regular(11.0), t.text3);
        let left = (fx(d) - g.size().x / 2.0).min(r.right() - 6.0 - g.size().x);
        if left > free {
            free = left + g.size().x + 10.0;
            p.galley(pos2(left, plot.bottom() + 7.0), g, t.text3);
        }
    }
    let Some(m) = resp.hover_pos().filter(|m| plot.expand(8.0).contains(*m)) else {
        return;
    };
    let Some(s) = path
        .iter()
        .min_by(|x, y| (fx(x.day) - m.x).abs().total_cmp(&(fx(y.day) - m.x).abs()))
    else {
        return;
    };
    p.line_segment(
        [pos2(fx(s.day), plot.top()), pos2(fx(s.day), plot.bottom())],
        Stroke::new(1.0, t.text3),
    );
    let when = if s.day < 0 {
        trf!("{} days before", -s.day)
    } else {
        trf!("{} days after", s.day)
    };
    resp.on_hover_text_at_pointer(format!(
        "{when}\n{}: {}\n{}: {} / {}\n{}: {}",
        tr("Median"),
        signed(s.mid, share),
        tr("Half the times"),
        signed(s.low, share),
        signed(s.high, share),
        tr("Usual"),
        signed(s.usual, share),
    ));
}

/// How it had gone after each term, against any other day.
fn terms_table(ui: &mut Ui, t: &Theme, at: Pos2, width: f32, work: &Work) -> f32 {
    let r = Rect::from_min_size(at, vec2(width, HEAD_H + TERMS.len() as f32 * ROW_H + 8.0));
    card(ui, t, r);
    let p = ui.painter().clone();
    let heads = [
        tr("Times"),
        tr("Went up"),
        tr("Usual"),
        tr("Median"),
        tr("Usual"),
        tr("Worst"),
        tr("Best"),
        tr("By luck"),
    ];
    let right = r.right() - 14.0;
    let step = ((width - 100.0) / heads.len() as f32).clamp(60.0, 150.0);
    let x = |i: usize| right - step * (heads.len() - 1 - i) as f32;
    let small = theme::regular(11.5);
    let y = r.top() + HEAD_H / 2.0;
    p.text(
        pos2(r.left() + 14.0, y),
        Align2::LEFT_CENTER,
        tr("After"),
        small.clone(),
        t.text3,
    );
    for (i, h) in heads.iter().enumerate() {
        let right = Align2::RIGHT_CENTER;
        super::clipped(ui, pos2(x(i), y), right, h, small.clone(), t.text3, step - 8.0);
    }
    let tip = Rect::from_min_max(pos2(x(7) - step + 10.0, r.top()), pos2(r.right(), r.top() + HEAD_H));
    ui.interact(tip, ui.id().with("after-luck"), Sense::hover()).on_hover_text(tr(
        "How often the same days, moved to other dates, give something as unusual. Under 5% with five times or more, the median is in colour",
    ));
    for (k, v) in work.study.terms.iter().enumerate() {
        let y = r.top() + HEAD_H + (k as f32 + 0.5) * ROW_H;
        p.text(
            pos2(r.left() + 14.0, y),
            Align2::LEFT_CENTER,
            tr(term_label(v.days)),
            theme::medium(12.5),
            t.text,
        );
        let none = v.times == 0;
        let pct = |v: f64| format!("{:.0}%", v * 100.0);
        let cells = [
            v.times.to_string(),
            pct(v.up),
            pct(v.usual_up),
            signed(v.median, work.share),
            signed(v.usual, work.share),
            signed(v.worst, work.share),
            signed(v.best, work.share),
            if v.luck < 0.01 { "<1%".into() } else { pct(v.luck) },
        ];
        for (i, s) in cells.into_iter().enumerate() {
            let (s, col, font) = match i {
                _ if none && i > 0 => ("—".to_string(), t.text3, theme::regular(12.5)),
                3 if v.clear() => (s, crate::strategy::tone(t, v.median), theme::semibold(12.5)),
                3 => (s, t.text, theme::semibold(12.5)),
                2 | 4 | 7 => (s, t.text2, theme::regular(12.5)),
                _ => (s, t.text, theme::regular(12.5)),
            };
            p.text(pos2(x(i), y), Align2::RIGHT_CENTER, s, font, col);
        }
    }
    r.bottom()
}

/// Each time it happened, newest first, and what followed.
fn events_table(ui: &mut Ui, t: &Theme, at: Pos2, width: f32, work: &Work) -> f32 {
    let all = &work.study.events;
    let r = Rect::from_min_size(at, vec2(width, HEAD_H + all.len() as f32 * ROW_H + 8.0));
    card(ui, t, r);
    let p = ui.painter().clone();
    let right = r.right() - 14.0;
    let step = ((width - 130.0) / TERMS.len() as f32).clamp(60.0, 170.0);
    let x = |i: usize| right - step * (TERMS.len() - 1 - i) as f32;
    let small = theme::regular(11.5);
    let y = r.top() + HEAD_H / 2.0;
    p.text(
        pos2(r.left() + 14.0, y),
        Align2::LEFT_CENTER,
        tr("Date"),
        small.clone(),
        t.text3,
    );
    for (i, d) in TERMS.into_iter().enumerate() {
        p.text(
            pos2(x(i), y),
            Align2::RIGHT_CENTER,
            tr(term_label(d)),
            small.clone(),
            t.text3,
        );
    }
    for (k, e) in all.iter().enumerate() {
        let y = r.top() + HEAD_H + (k as f32 + 0.5) * ROW_H;
        if !ui.clip_rect().y_range().contains(y) {
            continue;
        }
        p.text(
            pos2(r.left() + 14.0, y),
            Align2::LEFT_CENTER,
            day_text(e.day),
            theme::medium(12.5),
            t.text,
        );
        for (i, v) in e.after.iter().enumerate() {
            let (s, col) = match v {
                Some(v) => (signed(*v, work.share), crate::strategy::tone(t, *v)),
                None => ("—".to_string(), t.text3),
            };
            p.text(pos2(x(i), y), Align2::RIGHT_CENTER, s, theme::regular(12.5), col);
        }
    }
    r.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;
    use crate::research::Page;
    use crate::research::relate_page::Mode;
    use std::time::Instant;

    #[test]
    fn it_counts_the_falls_and_what_followed() {
        let mut d = Driver::new("after-page");
        let a = &mut d.app.research.after;
        a.example(0);
        (a.watched, a.market) = ("NASDAQ:AAA".into(), "NASDAQ:AAA".into());
        // Down a fifth every 400 days and back up in a month.
        let v = |day: i64| match day % 400 {
            0..=299 => 100.0,
            n @ 300..=330 => 80.0 + (n - 300) as f64 * 20.0 / 30.0,
            _ => 100.0,
        };
        let s = d.app.research.relate.series.entry("NASDAQ:AAA".into()).or_default();
        s.asked = Some(Instant::now());
        s.points = (0..4000).map(|k| (k * DAY_MS, v(k))).collect();
        d.app.research.relate.mode = Mode::After;
        d.app.open_research(Page::Relate);
        let texts = d.texts();
        for want in ["10 since 1970", "+25%", "1 month", "100%"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        d.app.research.after.amount = 50.0;
        d.app.after_changed();
        assert!(
            d.texts()
                .iter()
                .any(|x| x == "It hasn't happened in the years there are")
        );
    }

    #[test]
    fn a_new_series_drops_the_last_ones_level() {
        let mut a = After::default();
        a.example(1);
        a.watch("AMEX:SPY".into());
        assert_eq!((a.when, a.amount), (When::Falls, 10.0));
        a.watch("NASDAQ:QQQ".into());
        assert_eq!((a.when, a.amount), (When::Falls, 10.0));
    }
}
