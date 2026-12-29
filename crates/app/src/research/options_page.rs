//! Bitcoin's and Ether's options: how much movement they expect, by expiry
//! and by strike, where the open contracts sit and each expiry's max pain.
//! From Deribit (`opentern_data::options`), asked each minute while the
//! page is open and never stored.

use super::card;
use super::curve_page::nice_step;
use crate::analysis::color;
use crate::app::App;
use crate::i18n::{nt, tr, trf, trm};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, Color32, Layout, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_data::options::{self, Chain, Coin, Expiry};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BAR_H: f32 = 44.0;
const GAP: f32 = 12.0;
const HEAD_H: f32 = 34.0;
const ROW_H: f32 = 28.0;
const AGAIN: Duration = Duration::from_secs(60);
/// The term the headline volatility is for, in days.
const TERM: f64 = 30.0;

/// A chain with its expiries worked out.
struct Got {
    chain: Chain,
    expiries: Vec<Expiry>,
}

impl Got {
    fn new(chain: Chain) -> Got {
        Got {
            expiries: chain.expiries(),
            chain,
        }
    }

    /// The expiry with the most open contracts.
    fn main(&self) -> Option<&Expiry> {
        let open = |e: &&Expiry| e.calls + e.puts;
        self.expiries.iter().max_by(|a, b| open(a).total_cmp(&open(b)))
    }
}

type Slot = Arc<Mutex<Vec<(Coin, Result<Chain, String>)>>>;

pub struct Options {
    coin: Coin,
    /// The expiry picked, or all of them.
    expiry: Option<i64>,
    got: HashMap<Coin, Arc<Got>>,
    error: Option<String>,
    asked: HashMap<Coin, Instant>,
    slot: Slot,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            coin: Coin::Btc,
            expiry: None,
            got: HashMap::new(),
            error: None,
            asked: HashMap::new(),
            slot: Default::default(),
        }
    }
}

fn day_text(ms: i64) -> String {
    super::day(&opentern_data::history::today_utc(ms))
}

fn percent(v: f64) -> String {
    format!("{:.1}%", v * 100.0)
}

/// In percentage points, with its sign.
fn points(v: f64) -> String {
    let s = format!("{:.1}", (v * 100.0).abs());
    let sign = match s.as_str() {
        "0.0" => "",
        _ if v < 0.0 => "\u{2212}",
        _ => "+",
    };
    trf!("{} pts", format!("{sign}{s}"))
}

fn dollars(v: f64) -> String {
    format!("${}", crate::format::compact(v))
}

fn price(v: f64) -> String {
    format!("${}", crate::format::grouped(v, 0))
}

impl App {
    fn options_poll(&mut self, ctx: &egui::Context) {
        let o = &mut self.research.options;
        for (coin, r) in o.slot.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            match r {
                Ok(c) => {
                    o.got.insert(coin, Arc::new(Got::new(c)));
                    o.error = None;
                }
                Err(e) => o.error = Some(e),
            }
        }
        let coin = o.coin;
        if o.asked.get(&coin).is_none_or(|at| at.elapsed() >= AGAIN) {
            o.asked.insert(coin, Instant::now());
            if self.demo {
                let spot = if coin == Coin::Btc { 56_000.0 } else { 3_600.0 };
                let chain = options::demo(coin, spot, opentern_data::provider_now_ms());
                o.got.insert(coin, Arc::new(Got::new(chain)));
            } else {
                let (slot, ctx) = (o.slot.clone(), ctx.clone());
                let _ = std::thread::Builder::new().name("options".into()).spawn(move || {
                    let r = options::fetch(coin).map_err(|e| e.to_string());
                    slot.lock().unwrap_or_else(|e| e.into_inner()).push((coin, r));
                    ctx.request_repaint();
                });
            }
        }
        ctx.request_repaint_after(AGAIN);
    }

    pub(super) fn options_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.options_poll(ui.ctx());
        let area = ui.max_rect();
        let bar = Rect::from_min_size(area.min, vec2(area.width(), BAR_H));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(bar.intersect(ui.clip_rect()));
        self.options_bar(&mut c, t);
        let o = &self.research.options;
        let body = Rect::from_min_max(pos2(area.left() + 10.0, bar.bottom()), area.max);
        let Some(got) = o.got.get(&o.coin).cloned() else {
            match &o.error {
                Some(e) => {
                    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
                    c.add_space(body.height() * 0.3);
                    w::empty_state(&mut c, t, ph::PLUGS, trm(e).as_ref());
                }
                None => {
                    ui.put(
                        Rect::from_center_size(area.center(), vec2(30.0, 30.0)),
                        egui::Spinner::new().size(22.0).color(t.text3),
                    );
                }
            }
            return;
        };
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        egui::ScrollArea::vertical()
            .id_salt("crypto-options")
            .auto_shrink([false; 2])
            .show(&mut c, |ui| self.options_body(ui, t, &got));
    }

    fn options_bar(&mut self, ui: &mut Ui, t: &Theme) {
        let o = &mut self.research.options;
        w::segmented(ui, t, &mut o.coin, &[(Coin::Btc, "Bitcoin"), (Coin::Eth, "Ether")]);
        ui.add_space(4.0);
        let Some(got) = o.got.get(&o.coin).cloned() else { return };
        if o.expiry.is_some_and(|e| got.expiries.iter().all(|x| x.at != e)) {
            o.expiry = None;
        }
        w::combo("options-expiry")
            .selected_text(o.expiry.map_or_else(|| tr("All expiries").to_string(), day_text))
            .width(160.0)
            .show_ui(ui, |ui| {
                w::option_value(ui, &mut o.expiry, None, tr("All expiries"));
                for e in &got.expiries {
                    w::option_value(ui, &mut o.expiry, Some(e.at), day_text(e.at));
                }
            });
        let at = jiff::Timestamp::from_millisecond(got.chain.at)
            .map(|x| x.to_zoned(jiff::tz::TimeZone::system()).strftime("%H:%M").to_string())
            .unwrap_or_default();
        let (text, col) = match &o.error {
            Some(_) => (trf!("Deribit, as of {}", at), t.warn),
            None => (format!("Deribit, {at}"), t.text3),
        };
        let r = ui.label(egui::RichText::new(text).font(theme::regular(12.0)).color(col));
        if let Some(e) = &o.error {
            r.on_hover_text(trm(e).as_ref());
        }
    }

    fn options_body(&mut self, ui: &mut Ui, t: &Theme, got: &Got) {
        let width = ui.available_width() - 10.0;
        let top = ui.cursor().min;
        let picked = self.research.options.expiry;
        let (chain, now) = (&got.chain, got.chain.at);
        let one = picked.and_then(|p| got.expiries.iter().find(|e| e.at == p));
        // Volatility and strikes are of one expiry: the one picked, or the
        // one with the most open contracts.
        let Some(shown) = one.or_else(|| got.main()) else {
            return;
        };
        let dash = || "—".to_string();
        let sum = |f: fn(&Expiry) -> f64| match one {
            Some(e) => f(e),
            None => got.expiries.iter().map(f).sum(),
        };
        let (calls, puts, volume) = (sum(|e| e.calls), sum(|e| e.puts), sum(|e| e.volume));
        let term = options::at_term(&got.expiries, now, TERM);
        let (iv, swing, skew) = match one {
            Some(e) => (e.atm, e.swing(now), e.skew),
            None => {
                let near = got
                    .expiries
                    .iter()
                    .min_by(|a, b| {
                        let far = |e: &Expiry| (e.years(now) * 365.0 - TERM).abs();
                        far(a).total_cmp(&far(b))
                    })
                    .and_then(|e| e.skew);
                (term, term.map(|v| v * (TERM / 365.0).sqrt()), near)
            }
        };
        let figures: [super::Figure; 8] = [
            (tr("Price"), price(chain.spot), t.text, ""),
            (
                if one.is_some() {
                    tr("Expected volatility")
                } else {
                    tr("Volatility expected in 30 days")
                },
                iv.map_or_else(dash, percent),
                t.text,
                nt!("How much the price would swing in a year at the pace options expect"),
            ),
            (
                if one.is_some() {
                    tr("Expected move until then")
                } else {
                    tr("Expected move in 30 days")
                },
                swing.map_or_else(dash, |v| format!("±{} (±{})", percent(v), price(v * chain.spot))),
                t.text,
                nt!("Up or down. By these prices it stays within it about two times in three"),
            ),
            (
                tr("Cost of protection"),
                skew.map_or_else(dash, points),
                t.text,
                nt!(
                    "Volatility of puts less that of calls equally far from the price. Above 0, protection against a fall costs more than a bet on a rise"
                ),
            ),
            (
                tr("Puts per call"),
                if calls > 0.0 {
                    format!("{:.2}", puts / calls)
                } else {
                    dash()
                },
                t.text,
                nt!("Open contracts to sell for each one to buy. Below 1, there are more calls"),
            ),
            (
                tr("Open contracts"),
                dollars((calls + puts) * chain.spot),
                t.text,
                nt!("What the coins they cover are worth today"),
            ),
            (
                tr("Traded in 24 hours"),
                dollars(volume * chain.spot),
                t.text,
                nt!("What the coins they cover are worth today"),
            ),
            (
                tr("Max pain"),
                shown.max_pain.map_or_else(dash, price),
                t.text,
                if one.is_some() {
                    nt!("The price at which these contracts would pay their holders least")
                } else {
                    nt!("The price at which the contracts of the largest expiry would pay their holders least")
                },
            ),
        ];
        let mut y = super::figures(ui, t, top, width, &figures) + GAP;

        // By time and by strike.
        let half = width > 760.0;
        let w1 = if half { (width - GAP) / 2.0 } else { width };
        let r = Rect::from_min_size(pos2(top.x, y), vec2(w1, 230.0));
        let when: Vec<(f64, f64)> = got
            .expiries
            .iter()
            .filter_map(|e| Some((e.years(now), e.atm?)))
            .collect();
        let near = |x: f64| {
            let e = got
                .expiries
                .iter()
                .min_by(|a, b| (a.years(now) - x).abs().total_cmp(&(b.years(now) - x).abs()));
            e.map_or_else(String::new, |e| day_text(e.at))
        };
        line_chart(
            ui,
            t,
            r,
            &Lines {
                title: tr("Expected volatility by expiry").into(),
                points: &when,
                root: true,
                tick: &near,
                tip: &near,
                mark: one.map(|e| e.years(now)),
                col: t.accent,
            },
        );
        let r = if half {
            r.translate(vec2(w1 + GAP, 0.0))
        } else {
            r.translate(vec2(0.0, 230.0 + GAP))
        };
        let forward = chain.of(Some(shown.at)).next().map_or(chain.spot, |c| c.forward);
        let around = |s: f64| (0.45..=2.2).contains(&(s / forward));
        let smile: Vec<(f64, f64)> = chain.smile(shown.at).into_iter().filter(|p| around(p.0)).collect();
        let tick = |x: f64| crate::format::compact(x);
        line_chart(
            ui,
            t,
            r,
            &Lines {
                title: trf!("Volatility by price, {}", day_text(shown.at)),
                points: &smile,
                root: false,
                tick: &tick,
                tip: &price,
                mark: Some(chain.spot),
                col: color(t, 0),
            },
        );
        y = r.bottom() + GAP;

        let r = Rect::from_min_size(pos2(top.x, y), vec2(width, 250.0));
        let strikes: Vec<_> = chain
            .strikes(picked)
            .into_iter()
            .filter(|s| (0.4..=2.5).contains(&(s.0 / chain.spot)))
            .collect();
        strike_chart(ui, t, r, &strikes, chain.spot, one.and_then(|e| e.max_pain));
        y = r.bottom() + GAP;

        let mut pick = picked;
        y = expiry_table(ui, t, pos2(top.x, y), width, got, &mut pick);
        self.research.options.expiry = pick;
        ui.allocate_rect(Rect::from_min_max(top, pos2(top.x + width, y + 10.0)), Sense::hover());
    }
}

fn title(ui: &Ui, t: &Theme, r: Rect, s: &str) -> f32 {
    let at = pos2(r.left() + 14.0, r.top() + HEAD_H / 2.0 + 1.0);
    ui.painter()
        .text(at, Align2::LEFT_CENTER, s, theme::semibold(13.0), t.text)
        .right()
}

struct Lines<'a> {
    title: String,
    points: &'a [(f64, f64)],
    /// Set out by the square root, so near dates keep apart.
    root: bool,
    /// How a place across reads on the axis, and in the tooltip.
    tick: &'a dyn Fn(f64) -> String,
    tip: &'a dyn Fn(f64) -> String,
    /// A line down at this place.
    mark: Option<f64>,
    col: Color32,
}

fn line_chart(ui: &mut Ui, t: &Theme, r: Rect, l: &Lines) {
    card(ui, t, r);
    title(ui, t, r, &l.title);
    let resp = ui.interact(r, ui.id().with(("options-line", l.root)), Sense::hover());
    let p = ui.painter().clone();
    let plot = Rect::from_min_max(
        pos2(r.left() + 46.0, r.top() + HEAD_H + 8.0),
        pos2(r.right() - 22.0, r.bottom() - 28.0),
    );
    let (Some(a), Some(b)) = (l.points.first(), l.points.last()) else {
        return;
    };
    let along = |x: f64| if l.root { x.max(0.0).sqrt() } else { x };
    let (first, last) = (along(a.0), along(b.0));
    if first >= last {
        return;
    }
    let (lo, hi) = l
        .points
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.1), b.max(q.1)));
    let step = nice_step((hi - lo).max(0.02), 4.0);
    let (lo, hi) = ((lo / step).floor() * step, (hi / step).ceil() * step);
    let hi = if hi <= lo { lo + step } else { hi };
    let fx = |x: f64| plot.left() + plot.width() * ((along(x) - first) / (last - first)) as f32;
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
            format!("{:.*}%", if (step * 100.0).fract() > 0.01 { 1 } else { 0 }, v * 100.0),
            theme::regular(11.0),
            t.text3,
        );
        v += step;
    }
    let mut free = f32::MIN;
    for (x, _) in l.points {
        let g = ui.painter().layout_no_wrap((l.tick)(*x), theme::regular(11.0), t.text3);
        let left = fx(*x) - g.size().x / 2.0;
        if left > free && left + g.size().x < r.right() - 4.0 {
            free = left + g.size().x + 14.0;
            p.galley(pos2(left, plot.bottom() + 8.0), g, t.text3);
        }
    }
    if let Some(m) = l.mark.filter(|m| (first..=last).contains(&along(*m))) {
        p.extend(egui::Shape::dashed_line(
            &[pos2(fx(m), plot.top()), pos2(fx(m), plot.bottom())],
            Stroke::new(1.0, t.text3),
            4.0,
            4.0,
        ));
    }
    let at: Vec<Pos2> = l.points.iter().map(|q| pos2(fx(q.0), fy(q.1))).collect();
    p.add(egui::Shape::line(at.clone(), Stroke::new(2.0, l.col)));
    if at.len() <= 16 {
        for q in &at {
            p.circle_filled(*q, 3.0, l.col);
        }
    }
    if let Some(m) = resp.hover_pos().filter(|m| plot.expand(8.0).contains(*m))
        && let Some(i) = (0..at.len()).min_by(|a, b| (at[*a].x - m.x).abs().total_cmp(&(at[*b].x - m.x).abs()))
    {
        p.circle_filled(at[i], 4.5, l.col);
        let q = l.points[i];
        resp.on_hover_text_at_pointer(format!("{}\n{}", (l.tip)(q.0), percent(q.1)));
    }
}

/// Open calls and puts by strike, near strikes put together so that the
/// bars can be told apart.
fn strike_chart(ui: &mut Ui, t: &Theme, r: Rect, strikes: &[(f64, f64, f64)], spot: f64, pain: Option<f64>) {
    card(ui, t, r);
    let mut x = title(ui, t, r, tr("Open contracts by price")) + 20.0;
    let resp = ui.interact(r, ui.id().with("options-strikes"), Sense::hover());
    let p = ui.painter().clone();
    let ly = r.top() + HEAD_H / 2.0 + 1.0;
    for (col, name) in [(t.pos, tr("Calls")), (t.neg, tr("Puts"))] {
        p.rect_filled(Rect::from_center_size(pos2(x + 4.0, ly), vec2(8.0, 8.0)), 2, col);
        x = p
            .text(
                pos2(x + 13.0, ly),
                Align2::LEFT_CENTER,
                name,
                theme::medium(12.0),
                t.text2,
            )
            .right()
            + 16.0;
    }
    let plot = Rect::from_min_max(
        pos2(r.left() + 54.0, r.top() + HEAD_H + 20.0),
        pos2(r.right() - 16.0, r.bottom() - 28.0),
    );
    let (Some(a), Some(b)) = (strikes.first(), strikes.last()) else {
        return;
    };
    let least = strikes.windows(2).map(|w| w[1].0 - w[0].0).fold(f64::MAX, f64::min);
    let room = f64::from(plot.width() / 20.0).max(4.0);
    let bin = nice_step(b.0 - a.0, room).max(if least < f64::MAX { least } else { spot / 20.0 });
    let (from, to) = ((a.0 / bin).round() as i64, (b.0 / bin).round() as i64);
    let mut bars = vec![(0.0, 0.0); (to - from + 1) as usize];
    for (k, c, u) in strikes {
        let e = &mut bars[((k / bin).round() as i64 - from) as usize];
        e.0 += c * spot;
        e.1 += u * spot;
    }
    let most = bars.iter().fold(0.0f64, |m, b| m.max(b.0).max(b.1));
    if most <= 0.0 {
        return;
    }
    let step = nice_step(most, 4.0);
    let hi = (most / step).ceil() * step;
    let fy = |v: f64| plot.bottom() - plot.height() * (v / hi) as f32;
    let slot = plot.width() / bars.len() as f32;
    let fx = |k: f64| plot.left() + slot * ((k / bin - from as f64) as f32 + 0.5);
    let mut v = 0.0;
    while v <= hi + step * 0.01 {
        p.line_segment(
            [pos2(plot.left(), fy(v)), pos2(plot.right(), fy(v))],
            Stroke::new(1.0, t.border),
        );
        p.text(
            pos2(plot.left() - 8.0, fy(v)),
            Align2::RIGHT_CENTER,
            dollars(v),
            theme::regular(11.0),
            t.text3,
        );
        v += step;
    }
    let over = resp
        .hover_pos()
        .filter(|m| plot.expand2(vec2(0.0, 10.0)).contains(*m))
        .map(|m| (((m.x - plot.left()) / slot) as usize).min(bars.len() - 1));
    let wide = (slot * 0.36).min(14.0);
    let mut free = f32::MIN;
    for (i, (c, u)) in bars.iter().enumerate() {
        let k = (from + i as i64) as f64 * bin;
        let x = fx(k);
        if over == Some(i) {
            let band = Rect::from_center_size(pos2(x, plot.center().y), vec2(slot, plot.height()));
            p.rect_filled(band, 0, t.hover_wash());
        }
        p.rect_filled(
            Rect::from_min_max(pos2(x - wide - 0.5, fy(*c)), pos2(x - 0.5, plot.bottom())),
            1,
            t.pos,
        );
        p.rect_filled(
            Rect::from_min_max(pos2(x + 0.5, fy(*u)), pos2(x + wide + 0.5, plot.bottom())),
            1,
            t.neg,
        );
        let g = p.layout_no_wrap(crate::format::compact(k), theme::regular(11.0), t.text3);
        let left = x - g.size().x / 2.0;
        if left > free {
            free = left + g.size().x + 14.0;
            p.galley(pos2(left, plot.bottom() + 8.0), g, t.text3);
        }
    }
    let mut taken: Option<Rect> = None;
    let pain = pain.map(|v| (v, tr("Max pain")));
    for (v, name) in [(spot, tr("Price"))].into_iter().chain(pain) {
        let x = fx(v);
        if !(plot.left()..=plot.right()).contains(&x) {
            continue;
        }
        p.extend(egui::Shape::dashed_line(
            &[pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.0, t.text2),
            4.0,
            4.0,
        ));
        let g = p.layout_no_wrap(format!("{name} {}", price(v)), theme::medium(11.0), t.text2);
        let mut at = Rect::from_min_size(pos2(x - g.size().x / 2.0, plot.top() - 17.0), g.size());
        at = at.translate(vec2((plot.right() - at.right()).min(0.0), 0.0));
        // Two that would touch go to each side of the first.
        if let Some(q) = taken.filter(|q| q.expand(6.0).intersects(at)) {
            let to = if v < spot {
                q.left() - 12.0 - at.width()
            } else {
                q.right() + 12.0
            };
            at = at.translate(vec2(to - at.left(), 0.0));
        }
        p.galley(at.min, g, t.text2);
        taken = Some(at);
    }
    if let Some(i) = over {
        let k = (from + i as i64) as f64 * bin;
        let (c, u) = bars[i];
        resp.on_hover_text_at_pointer(format!(
            "{}\n{}: {}\n{}: {}",
            price(k),
            tr("Calls"),
            dollars(c),
            tr("Puts"),
            dollars(u)
        ));
    }
}

/// Every expiry; a click picks it, and a second one lets it go.
fn expiry_table(ui: &mut Ui, t: &Theme, at: Pos2, width: f32, got: &Got, pick: &mut Option<i64>) -> f32 {
    let r = Rect::from_min_size(at, vec2(width, HEAD_H + got.expiries.len() as f32 * ROW_H + 8.0));
    card(ui, t, r);
    let p = ui.painter().clone();
    let heads = [
        tr("Open contracts"),
        tr("Puts per call"),
        tr("Volatility"),
        tr("Expected move"),
        tr("Protection"),
        tr("Max pain"),
    ];
    let right = r.right() - 14.0;
    let step = ((width - 150.0) / heads.len() as f32).clamp(70.0, 160.0);
    let x = |i: usize| right - step * (heads.len() - 1 - i) as f32;
    let y = r.top() + HEAD_H / 2.0;
    p.text(
        pos2(r.left() + 14.0, y),
        Align2::LEFT_CENTER,
        tr("Expiry"),
        theme::regular(11.5),
        t.text3,
    );
    for (i, h) in heads.iter().enumerate() {
        super::clipped(
            ui,
            pos2(x(i), y),
            Align2::RIGHT_CENTER,
            h,
            theme::regular(11.5),
            t.text3,
            step - 8.0,
        );
    }
    let dash = || "—".to_string();
    for (k, e) in got.expiries.iter().enumerate() {
        let line = Rect::from_min_size(
            pos2(r.left() + 1.0, r.top() + HEAD_H + k as f32 * ROW_H),
            vec2(width - 2.0, ROW_H),
        );
        let resp = ui
            .interact(line, ui.id().with(("expiry", e.at)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = *pick == Some(e.at);
        if on {
            p.rect_filled(line, 0, t.accent_soft());
        } else if resp.hovered() {
            p.rect_filled(line, 0, t.hover_wash());
        }
        let y = line.center().y;
        p.text(
            pos2(line.left() + 13.0, y),
            Align2::LEFT_CENTER,
            day_text(e.at),
            theme::medium(12.5),
            t.text,
        );
        let cells = [
            dollars((e.calls + e.puts) * got.chain.spot),
            if e.calls > 0.0 {
                format!("{:.2}", e.puts / e.calls)
            } else {
                dash()
            },
            e.atm.map_or_else(dash, percent),
            e.swing(got.chain.at).map_or_else(dash, |v| format!("±{}", percent(v))),
            e.skew.map_or_else(dash, points),
            e.max_pain.map_or_else(dash, price),
        ];
        for (i, s) in cells.into_iter().enumerate() {
            p.text(pos2(x(i), y), Align2::RIGHT_CENTER, s, theme::regular(12.5), t.text);
        }
        if resp.clicked() {
            *pick = (!on).then_some(e.at);
        }
    }
    r.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;
    use crate::research::Page;

    #[test]
    fn the_page_shows_the_market_and_one_expiry() {
        let mut d = Driver::new("options-page");
        d.app.open_research(Page::Options);
        let has = |d: &mut Driver, s: &str| d.texts().iter().any(|x| x == s);
        assert!(has(&mut d, "Volatility expected in 30 days"));
        assert!(has(&mut d, "Open contracts by price"));
        let o = &mut d.app.research.options;
        let got = o.got[&Coin::Btc].clone();
        o.expiry = Some(got.expiries[2].at);
        assert!(has(&mut d, "Expected move until then"));
        // One that has expired goes back to all of them.
        d.app.research.options.expiry = Some(1);
        assert!(has(&mut d, "Expected move in 30 days"));
        d.app.research.options.coin = Coin::Eth;
        assert!(has(&mut d, "$3,600"));
    }
}
