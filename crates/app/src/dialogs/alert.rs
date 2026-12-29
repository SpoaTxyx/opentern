//! Create / edit an alert: the condition (the price, a study's plot, a
//! script's alert, or a drawn line), how often it fires, when it expires,
//! the message, and where it's sent.

use super::{Done, footer_rule, frame_icon};
use crate::alerts::{TELEGRAM_CHAT, TELEGRAM_TOKEN, line_condition, now_ms};
use crate::app::App;
use crate::filing_alerts::What;
use crate::i18n::{nt, tr, trf, trl, trm};
use crate::icons::ph;
use crate::sound::{Repeat, Tone};
use crate::theme::Theme;
use egui::{Ui, vec2};
use opentern_engine::alerts::{Alert, Condition, Coverage, Dir, Freq, ListTarget, Op, Priority};
use opentern_series::study::PlotStyle;

/// Something an alert can watch: one of a group's items (the price, one
/// of an indicator's plots or alerts, a drawn line).
#[derive(Clone)]
struct Source {
    /// Its group in `AlertForm::groups`.
    group: usize,
    /// Its name within the group; empty when the group has only it.
    item: String,
    /// The condition with a placeholder operator/value.
    cond: Condition,
    /// Whether it can be checked on any symbol (a watchlist alert): a
    /// change in %, built-ins and scripts; not a price level or a line.
    anywhere: bool,
}

/// The most symbols a watchlist alert follows (each is a live data
/// session).
pub const MAX_LIST: usize = 100;

/// The intervals a study's or a script's alert can be checked on; the
/// chart's own is added when it isn't one of them.
const INTERVALS: [&str; 13] = [
    "1m", "3m", "5m", "15m", "30m", "45m", "1h", "2h", "3h", "4h", "1D", "1W", "1M",
];

pub struct AlertForm {
    alert: Alert,
    /// The chart's symbol (what "this symbol" means), and the watchlists
    /// with their symbol counts; `list` picks one of them instead.
    symbol: String,
    lists: Vec<(String, Vec<String>)>,
    list: Option<usize>,
    /// A change in %: which way, how much, and over how many bars (1 of
    /// 1D, the day's change, unless an edited alert has its own).
    dir: Dir,
    pct: f64,
    pct_text: Option<String>,
    bars: f64,
    /// A study's or a script's intervals: one alert each, shortest first.
    tfs: Vec<String>,
    /// What's picked first: the symbol's price, each indicator, each line.
    groups: Vec<String>,
    sources: Vec<Source>,
    sel: usize,
    op: Op,
    pub(crate) value: f64,
    /// Plot alerts: compare with the price instead of a value.
    vs_price: bool,
    expire: bool,
    expire_days: u32,
    /// An edited alert's expiry and the days left it showed as: kept
    /// unless the days are changed.
    kept_expiry: Option<(i64, u32)>,
    /// Telegram, email and mobile are set up (Settings → Notifications).
    telegram_ready: bool,
    email_ready: bool,
    mobile_ready: bool,
    error: String,
    /// The value as typed (None until the form first shows it).
    value_text: Option<String>,
    /// The price now, to tell "1,125" from "48,500" as typed.
    near: Option<f64>,
    /// The webhook chip (None until the form first shows: on when a URL is set).
    webhook_on: Option<bool>,
}

impl App {
    /// Opens the alert dialog for a new alert on the chart (or to edit one).
    pub(crate) fn open_alert_dialog(&mut self, edit: Option<Alert>) {
        // A scheduled-event alert edits in its own form too.
        if let Some(a) = &edit
            && a.condition.on_event()
        {
            self.modal = Some(super::Modal::EventAlert(Box::new(EventAlertForm::edit(
                self,
                a.clone(),
            ))));
            return;
        }
        // A series alert edits in its own form, wherever it was clicked.
        if let Some(a) = &edit
            && a.condition.on_series()
        {
            self.modal = Some(super::Modal::SeriesAlert(Box::new(SeriesAlertForm::edit(
                self,
                a.clone(),
            ))));
            return;
        }
        self.alert_dialog(edit, None);
    }

    /// A new alert on a named series (a macro reading, an on-chain
    /// metric…), from the bell beside that datum.
    pub(crate) fn open_series_alert_dialog(
        &mut self,
        series: &str,
        label: &str,
        value: Option<f64>,
        coverage: Coverage,
    ) {
        self.modal = Some(super::Modal::SeriesAlert(Box::new(SeriesAlertForm::new(
            self, series, label, value, coverage,
        ))));
    }

    /// A new alert on a scheduled macro event, from Research's
    /// scheduled-events list or the FRED release calendar's bell.
    pub(crate) fn open_event_alert_dialog(&mut self, event: &str, label: &str, source: &str) {
        self.modal = Some(super::Modal::EventAlert(Box::new(EventAlertForm::new(
            self, event, label, source,
        ))));
    }

    /// A new price alert at `price` (the "+" by the price scale).
    pub(crate) fn open_alert_at(&mut self, price: f64) {
        self.alert_dialog(None, Some(price));
    }

    fn alert_dialog(&mut self, edit: Option<Alert>, at: Option<f64>) {
        let price = at.or_else(|| self.last_price(&self.chart.symbol.id)).unwrap_or(0.0);
        let mut groups = vec![self.chart.symbol.ticker().to_string()];
        let mut sources = vec![
            Source {
                group: 0,
                item: tr("Level").to_string(),
                cond: Condition::Price {
                    op: Op::Crossing,
                    value: price,
                },
                anywhere: false,
            },
            Source {
                group: 0,
                item: tr("Change in %").to_string(),
                cond: Condition::Move {
                    dir: Dir::Up,
                    pct: 5.0,
                    bars: 1,
                },
                anywhere: true,
            },
        ];
        for s in &self.chart.studies {
            let m = s.meta();
            let group = groups.len();
            let first = sources.len();
            let run = self.scripts.iter().find(|r| r.uid == Some(s.uid));
            let anywhere = true;
            // Only what's on the chart: plots kept off it (display.none,
            // the data window only) are a script's workings.
            for (k, p) in m.plots.iter().enumerate() {
                if !p.visible || (matches!(p.style, PlotStyle::Hidden | PlotStyle::Shape) || p.style.colors_only()) {
                    continue;
                }
                sources.push(Source {
                    group,
                    item: crate::i18n::of_study(m, p.title).to_string(),
                    cond: Condition::Plot {
                        uid: s.uid,
                        study: m.short.to_string(),
                        plot: k,
                        title: format!("{} {}", m.short, p.title),
                        op: Op::Crossing,
                        value: None,
                    },
                    anywhere,
                });
            }
            let any = |group| Source {
                group,
                item: tr("Any alert() call").to_string(),
                cond: Condition::Script {
                    uid: s.uid,
                    study: m.short.to_string(),
                    title: None,
                },
                anywhere,
            };
            if let Some(script) = run.and_then(|r| r.pine.as_ref()) {
                for title in script.alert_conditions() {
                    sources.push(Source {
                        group,
                        item: title.clone(),
                        cond: Condition::Script {
                            uid: s.uid,
                            study: m.short.to_string(),
                            title: Some(title),
                        },
                        anywhere,
                    });
                }
                sources.push(any(group));
            } else if run.is_some() {
                // Luau and JavaScript have alert() but no alertcondition.
                sources.push(any(group));
            }
            if sources.len() > first {
                groups.push(crate::i18n::of_study(m, m.short).to_string());
            }
        }
        for d in &self.chart.drawings {
            if let Some(cond) = line_condition(d, Op::Crossing) {
                sources.push(Source {
                    group: groups.len(),
                    item: String::new(),
                    cond,
                    anywhere: false,
                });
                groups.push(format!("{} #{}", tr(d.tool.name()), d.id));
            }
        }
        let telegram_ready = opentern_core::secrets::get(TELEGRAM_TOKEN).is_some()
            && self.store.value(TELEGRAM_CHAT).is_some_and(|c| !c.trim().is_empty());
        let email_ready =
            self.email_to().is_some() && opentern_core::secrets::get(crate::alerts::EMAIL_PASSWORD).is_some();
        let mobile_ready = crate::mobile::ready(&self.store);
        let lists = self
            .watchlists
            .iter()
            .map(|w| (w.name.clone(), w.symbols().into_iter().map(|s| s.id).collect()))
            .collect();
        let mut form = AlertForm {
            alert: Alert {
                symbol: self.chart.symbol.id.clone(),
                tf: self.chart.tf.label(),
                ..Alert::default()
            },
            symbol: self.chart.symbol.id.clone(),
            lists,
            list: None,
            dir: Dir::Up,
            pct: 5.0,
            pct_text: None,
            bars: 1.0,
            tfs: vec![self.chart.tf.label()],
            groups,
            sources,
            sel: 0,
            op: Op::Crossing,
            value: price,
            vs_price: false,
            expire: false,
            expire_days: 30,
            kept_expiry: None,
            telegram_ready,
            email_ready,
            mobile_ready,
            error: String::new(),
            value_text: None,
            near: (price > 0.0).then_some(price),
            webhook_on: None,
        };
        if let Some(a) = edit {
            // Find the matching source, or add the alert's own.
            let k = form.sources.iter().position(|s| same_source(&s.cond, &a.condition));
            form.sel = match k {
                Some(k) => k,
                None => {
                    form.sources.push(Source {
                        group: form.groups.len(),
                        item: String::new(),
                        cond: a.condition.clone(),
                        anywhere: a.list.is_some(),
                    });
                    form.groups.push(trl(&a.condition.summary()).into_owned());
                    form.sources.len() - 1
                }
            };
            match &a.condition {
                Condition::Price { op, value } => {
                    form.op = *op;
                    form.value = *value;
                }
                Condition::Line { op, .. } => form.op = *op,
                Condition::Plot { op, value, .. } => {
                    form.op = *op;
                    form.vs_price = value.is_none();
                    form.value = value.unwrap_or(price);
                }
                Condition::Script { .. } => {}
                Condition::Series { op, value, .. } => {
                    form.op = *op;
                    form.value = *value;
                }
                Condition::NewValue { .. } | Condition::Stale { .. } | Condition::Event { .. } => {}
                Condition::Move { dir, pct, bars } => {
                    form.dir = *dir;
                    form.pct = *pct;
                    form.bars = *bars as f64;
                }
            }
            if let Some(l) = &a.list {
                form.list = form.lists.iter().position(|(n, _)| *n == l.name);
                if form.list.is_none() {
                    // Its list is gone or renamed: it stays offered as it was.
                    form.lists
                        .push((l.name.clone(), l.symbols.iter().map(|s| s.id.clone()).collect()));
                    form.list = Some(form.lists.len() - 1);
                }
            } else if !a.symbol.is_empty() {
                form.symbol = a.symbol.clone();
            }
            form.expire = a.expires.is_some();
            // The days it has left, not a fresh 30 (issue #70). One that
            // already expired gets a fresh expiry when saved.
            let now = now_ms();
            if let Some(at) = a.expires.filter(|&at| at > now) {
                let days = ((at - now) as f64 / 86_400_000.0).ceil().clamp(1.0, 365.0) as u32;
                form.expire_days = days;
                form.kept_expiry = Some((at, days));
            }
            form.tfs = vec![a.tf.clone()];
            form.alert = a;
        }
        self.modal = Some(super::Modal::Alert(Box::new(form)));
    }
}

fn same_source(a: &Condition, b: &Condition) -> bool {
    match (a, b) {
        (Condition::Price { .. }, Condition::Price { .. }) => true,
        (Condition::Plot { uid: u1, plot: p1, .. }, Condition::Plot { uid: u2, plot: p2, .. }) => u1 == u2 && p1 == p2,
        (Condition::Script { uid: u1, title: t1, .. }, Condition::Script { uid: u2, title: t2, .. }) => {
            u1 == u2 && t1 == t2
        }
        (Condition::Line { drawing: d1, .. }, Condition::Line { drawing: d2, .. }) => d1.is_some() && d1 == d2,
        (Condition::Move { .. }, Condition::Move { .. }) => true,
        (a, b) if a.on_series() && b.on_series() => a.series_id() == b.series_id(),
        _ => false,
    }
}

/// The expiry choices, in days.
const EXPIRY_DAYS: [u32; 5] = [1, 7, 30, 90, 365];

fn expiry_name(days: Option<u32>) -> String {
    match days {
        None => tr("Never").to_string(),
        Some(1) => tr("1 day").to_string(),
        Some(n) => trf!("{} days", n),
    }
}

/// A price to show in its field, its thousands grouped ("48,500.67").
fn grouped_text(v: f64) -> String {
    let s = number_text(v);
    let (sign, rest) = s.strip_prefix('-').map_or(("", s.as_str()), |r| ("-", r));
    let (int, frac) = rest.split_once('.').map_or((rest, None), |(i, f)| (i, Some(f)));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{out}.{f}"),
        None => format!("{sign}{out}"),
    }
}

/// A text field with a unit at its right end (the quote currency, "%"),
/// set off by a hairline. With `switch`, the unit is a button (a caret
/// after it; only the caret with no unit), returned second.
fn suffixed_field(
    ui: &mut Ui,
    t: &Theme,
    text: &mut String,
    hint: &str,
    width: f32,
    unit: &str,
    switch: bool,
) -> (egui::Response, Option<egui::Response>) {
    let label = match (switch, unit.is_empty()) {
        (true, true) => ph::CARET_DOWN.to_string(),
        (true, false) => format!("{unit}  {}", ph::CARET_DOWN),
        (false, _) => unit.to_string(),
    };
    let font = crate::theme::medium(12.0);
    let galley = ui.painter().layout_no_wrap(label, font, t.text3);
    let unit_w = if unit.is_empty() && !switch {
        0.0
    } else {
        galley.size().x + 24.0
    };
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .margin(egui::Margin {
                left: 12,
                right: (12.0 + unit_w) as i8,
                top: 8,
                bottom: 8,
            })
            .desired_width(width)
            .hint_text(hint),
    );
    let mut button = None;
    if unit_w > 0.0 {
        let x = r.rect.right() - unit_w;
        let area = egui::Rect::from_min_max(egui::pos2(x, r.rect.top()), r.rect.max);
        let mut col = t.text3;
        if switch {
            let b = ui
                .interact(area, r.id.with("unit"), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hover = crate::motion::toggle(ui.ctx(), b.id, b.hovered(), crate::motion::MICRO);
            col = crate::motion::lerp_color(t.text3, t.text, hover);
            button = Some(b);
        }
        let p = ui.painter();
        p.vline(
            x,
            (r.rect.top() + 1.0)..=(r.rect.bottom() - 1.0),
            egui::Stroke::new(1.0, t.border),
        );
        let c = egui::pos2(x + unit_w / 2.0, r.rect.center().y);
        p.galley_with_override_text_color(c - galley.size() / 2.0, galley, col);
    }
    (r, button)
}

/// A price as typed: no trailing zeros ("164.595", "68270.49").
fn number_text(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let s = format!("{v:.8}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Intervals ticked in a list that stays open while ticking; at least
/// one stays ticked. Shown shortest first.
fn interval_picker(ui: &mut Ui, id: &str, w: f32, tfs: &mut Vec<String>) -> egui::Response {
    let mut choices: Vec<String> = INTERVALS.iter().map(|s| s.to_string()).collect();
    for tf in tfs.iter() {
        if !choices.contains(tf) {
            choices.push(tf.clone());
        }
    }
    // Months have no fixed length: last.
    let len = |tf: &str| {
        opentern_core::Timeframe::parse(tf)
            .and_then(|t| t.millis())
            .unwrap_or(i64::MAX)
    };
    choices.sort_by_key(|c| len(c));
    crate::widgets::combo(id)
        .width(w)
        .truncate()
        .close_on_click_outside()
        .selected_text(tfs.join(", "))
        .show_ui(ui, |ui| {
            for c in &choices {
                let mut on = tfs.contains(c);
                if crate::widgets::checkbox(ui, &mut on, c.as_str()).changed() && (on || tfs.len() > 1) {
                    if on {
                        tfs.push(c.clone());
                    } else {
                        tfs.retain(|x| x != c);
                    }
                    tfs.sort_by_key(|c| len(c));
                }
            }
        })
        .response
}

impl AlertForm {
    /// A still: an indicator's plot on two intervals, against the price
    /// if `price`, else a number.
    pub(crate) fn still_intervals(&mut self, price: bool) {
        self.vs_price = price;
        if let Some(k) = self
            .sources
            .iter()
            .position(|s| matches!(s.cond, Condition::Plot { .. }))
        {
            self.sel = k;
        }
        self.tfs = vec!["15m".into(), "1h".into()];
    }

    /// A still: a change in %, on the first watchlist if `list`.
    pub(crate) fn still_move(&mut self, list: bool) {
        self.sel = self
            .sources
            .iter()
            .position(|s| matches!(s.cond, Condition::Move { .. }))
            .unwrap_or(0);
        self.alert.freq = Freq::OncePerBar;
        if list && !self.lists.is_empty() {
            self.list = Some(0);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) -> Done {
        let editing = self.alert.id != 0;
        let mut done = Done::Keep;
        let title = if editing { tr("Edit alert") } else { tr("Create alert") };
        // Room for the buttons; the form scrolls on short windows.
        let max_h = (ui.ctx().content_rect().height() - 210.0).max(200.0);
        let close = frame_icon(ui, t, Some(ph::ALARM), title, 520.0, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .max_height(max_h)
                .show(ui, |ui| self.form(ui, app, t));
            self.buttons(ui, app, editing, &mut done);
        });
        if close {
            done = Done::Close;
        }
        done
    }

    /// The symbol shown with its logo: the chart's, or the edited alert's.
    fn shown_symbol(&self, app: &App) -> opentern_core::Symbol {
        if self.symbol == app.chart.symbol.id {
            app.chart.symbol.clone()
        } else {
            self.alert
                .sym
                .clone()
                .filter(|s| s.id == self.symbol)
                .unwrap_or_else(|| opentern_core::Symbol::bare(&self.symbol))
        }
    }

    /// What the Watch menu offers: the price (its level or its change in
    /// %, picked under "When it's"), then each indicator's plots and
    /// alerts, then each line. Each entry is a source and its label.
    fn watch_entries(&self, listed: bool) -> Vec<(usize, String)> {
        let offered = |k: usize| !listed || self.sources[k].anywhere;
        let mut out = Vec::new();
        for g in 0..self.groups.len() {
            let items: Vec<usize> = (0..self.sources.len())
                .filter(|&k| self.sources[k].group == g && offered(k))
                .collect();
            if g == 0 {
                if let Some(&k) = items.first() {
                    out.push((k, tr("Price").to_string()));
                }
                continue;
            }
            for &k in &items {
                let label = if items.len() == 1 || self.sources[k].item.is_empty() {
                    self.groups[g].clone()
                } else {
                    format!("{} · {}", self.groups[g], self.sources[k].item)
                };
                out.push((k, label));
            }
        }
        out
    }

    fn form(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) {
        use crate::widgets::{field, pair, stacked};
        let full = ui.available_width();
        let listed = self.list.is_some();
        // This symbol or every symbol in a watchlist, and what to watch.
        {
            let sym = self.shown_symbol(app);
            let ticker = sym.ticker().to_string();
            let entries = self.watch_entries(listed);
            let lists = &self.lists;
            let list = &mut self.list;
            let name = |l: Option<usize>| match l {
                None => ticker.clone(),
                Some(k) => trf!("Every symbol in {}", lists[k].0),
            };
            let sel = &mut self.sel;
            let sources = &self.sources;
            let mut symbol_half = |ui: &mut Ui, w: f32| {
                // Room on the left for the logo (or a list's icon).
                let r = crate::widgets::combo("alert-symbol")
                    .width(w)
                    .selected_text(format!("       {}", name(*list)))
                    .show_ui(ui, |ui| {
                        crate::widgets::option_value(ui, list, None, name(None));
                        for k in 0..lists.len() {
                            crate::widgets::option_value(ui, list, Some(k), name(Some(k)));
                        }
                    })
                    .response;
                let c = egui::pos2(r.rect.left() + 20.0, r.rect.center().y);
                if list.is_some() {
                    ui.painter().text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        ph::LIST_BULLETS,
                        crate::theme::regular(16.0),
                        t.text2,
                    );
                } else {
                    app.logos.paint(ui.painter(), t, &sym, c, 9.0);
                }
            };
            let mut watch_half = |ui: &mut Ui, w: f32| {
                let group = sources[*sel].group;
                let icon = |k: usize| match sources[k].cond {
                    Condition::Price { .. } | Condition::Move { .. } => ph::CHART_LINE,
                    Condition::Line { .. } => ph::LINE_SEGMENT,
                    Condition::Plot { .. } | Condition::Script { .. } => ph::FUNCTION,
                    Condition::Series { .. }
                    | Condition::NewValue { .. }
                    | Condition::Stale { .. }
                    | Condition::Event { .. } => ph::BELL,
                };
                let shown = entries
                    .iter()
                    .find(|(k, _)| *k == *sel || (group == 0 && sources[*k].group == 0))
                    .map(|(k, l)| format!("{}  {l}", icon(*k)))
                    .unwrap_or_default();
                let mut pick = None;
                crate::widgets::combo("alert-source")
                    .width(w)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (k, label) in &entries {
                            let on = *k == *sel || (group == 0 && sources[*k].group == 0);
                            if crate::widgets::option(ui, on, format!("{}  {label}", icon(*k))).clicked() && !on {
                                pick = Some(*k);
                            }
                        }
                    });
                if let Some(k) = pick {
                    *sel = k;
                }
            };
            pair(ui, t, (tr("Symbol"), &mut symbol_half), (tr("Watch"), &mut watch_half));
            if let Some(k) = self.list
                && self.lists[k].1.len() > MAX_LIST
            {
                ui.label(
                    egui::RichText::new(trf!("Watches the first {MAX_LIST} symbols."))
                        .color(t.text3)
                        .size(11.5),
                );
            }
        }
        // A watchlist takes only what works on any symbol.
        let listed = self.list.is_some();
        if listed {
            if !self.sources[self.sel].anywhere {
                self.sel = self.sources.iter().position(|s| s.anywhere).unwrap_or(0);
            }
            if self.alert.freq == Freq::Once {
                self.alert.freq = Freq::OncePerBar;
            }
        }
        ui.add_space(4.0);
        let src = self.sources[self.sel].cond.clone();
        // The price: a level in its currency (crossing, greater than…) or
        // a change in % over the day (moving up, down). The unit at the
        // value's end switches between them, and When it's follows.
        let level = self
            .sources
            .iter()
            .position(|s| s.group == 0 && matches!(s.cond, Condition::Price { .. }))
            .filter(|_| !listed);
        let moves = self
            .sources
            .iter()
            .position(|s| matches!(s.cond, Condition::Move { .. }));
        let moving = matches!(src, Condition::Move { .. });
        let (unit, can_switch) = match &src {
            Condition::Price { .. } | Condition::Move { .. } => (
                if moving {
                    "%".to_string()
                } else {
                    self.shown_symbol(app).currency
                },
                level.is_some() && moves.is_some(),
            ),
            _ => (String::new(), false),
        };
        let mut switched = false;
        let value_text = self.value_text.get_or_insert_with(|| grouped_text(self.value));
        let pct_text = self.pct_text.get_or_insert_with(|| number_text(self.pct));
        let (value, pct, vs_price) = (&mut self.value, &mut self.pct, &mut self.vs_price);
        let near = self.near;
        let plot = matches!(src, Condition::Plot { .. });
        let mut value_field = |ui: &mut Ui, w: f32| {
            if moving {
                let (r, b) = suffixed_field(ui, t, pct_text, "5", w, &unit, can_switch);
                switched |= b.is_some_and(|b| b.clicked());
                if r.changed() {
                    *pct = pct_text
                        .trim()
                        .trim_end_matches('%')
                        .replace(',', ".")
                        .parse::<f64>()
                        .unwrap_or(f64::NAN);
                }
            } else if plot {
                // A study's plot against the price or a number: one box,
                // "Price" (a menu) or the number (its caret, the menu).
                let pick = |ui: &mut Ui, vs: &mut bool| {
                    crate::widgets::option_value(ui, vs, true, tr("Price"));
                    crate::widgets::option_value(ui, vs, false, tr("A value"));
                };
                if *vs_price {
                    crate::widgets::combo("alert-vs")
                        .width(w)
                        .selected_text(tr("Price"))
                        .show_ui(ui, |ui| pick(ui, vs_price));
                } else {
                    let (r, b) = suffixed_field(ui, t, value_text, "0", w, "", true);
                    if let Some(b) = b {
                        egui::Popup::menu(&b)
                            .align(egui::RectAlign::BOTTOM_END)
                            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                            .show(|ui| {
                                ui.set_min_width(w * 0.5);
                                pick(ui, vs_price);
                            });
                    }
                    if r.changed()
                        && let Some(v) = crate::widgets::typed_number(value_text, None)
                    {
                        *value = v;
                    }
                }
            } else {
                let (r, b) = suffixed_field(ui, t, value_text, tr("Price"), w, &unit, can_switch);
                switched |= b.is_some_and(|b| b.clicked());
                if r.changed()
                    && let Some(v) = crate::widgets::typed_number(value_text, near)
                {
                    *value = v;
                }
            }
        };
        let (op, dir) = (&mut self.op, &mut self.dir);
        let mut op_field = |ui: &mut Ui, w: f32| {
            let shown = if moving { tr(dir.name()) } else { tr(op.name()) };
            crate::widgets::combo("alert-op")
                .width(w)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    if moving {
                        for d in Dir::ALL {
                            crate::widgets::option_value(ui, dir, d, tr(d.name()));
                        }
                    } else {
                        for o in Op::ALL {
                            crate::widgets::option_value(ui, op, o, tr(o.name()));
                        }
                    }
                });
        };
        match &src {
            Condition::Price { .. } | Condition::Move { .. } | Condition::Plot { .. } | Condition::Series { .. } => {
                pair(ui, t, (tr("When it's"), &mut op_field), (tr("Value"), &mut value_field))
            }
            Condition::Line { .. } => {
                stacked(ui, t, tr("When the price is"), full, |ui| op_field(ui, full));
            }
            Condition::Script { .. }
            | Condition::NewValue { .. }
            | Condition::Stale { .. }
            | Condition::Event { .. } => {}
        }
        if switched && let (Some(l), Some(m)) = (level, moves) {
            self.sel = if moving { l } else { m };
        }
        ui.add_space(4.0);
        // A study or a script sees what its interval's bars show: its
        // intervals share the right half with Expires.
        let picks = self.picks_interval();
        let freq = &mut self.alert.freq;
        let (expire, days) = (&mut self.expire, &mut self.expire_days);
        let tfs = &mut self.tfs;
        let mut interval = |ui: &mut Ui, w: f32| {
            let r = interval_picker(ui, "alert-tf", w, tfs);
            app.still_open(ui, &r, "alert-intervals");
        };
        let mut trigger = |ui: &mut Ui, w: f32| {
            crate::widgets::combo("alert-freq")
                .width(w)
                .selected_text(tr(freq.name()))
                .show_ui(ui, |ui| {
                    for f in Freq::ALL {
                        // A watchlist alert fires per symbol: never just once.
                        if listed && f == Freq::Once {
                            continue;
                        }
                        crate::widgets::option_value(ui, freq, f, tr(f.name()));
                    }
                });
        };
        let mut expires = |ui: &mut Ui, w: f32| {
            let mut choice = expire.then_some(*days);
            let mut offered: Vec<u32> = EXPIRY_DAYS.to_vec();
            if let Some(d) = choice
                && !offered.contains(&d)
            {
                offered.push(d);
                offered.sort_unstable();
            }
            crate::widgets::combo("alert-expires")
                .width(w)
                .selected_text(expiry_name(choice))
                .show_ui(ui, |ui| {
                    crate::widgets::option_value(ui, &mut choice, None, expiry_name(None));
                    for d in offered {
                        crate::widgets::option_value(ui, &mut choice, Some(d), expiry_name(Some(d)));
                    }
                });
            *expire = choice.is_some();
            if let Some(d) = choice {
                *days = d;
            }
        };
        let mut right: Vec<crate::widgets::Half<'_>> = Vec::new();
        if picks {
            right.push((tr("Interval"), &mut interval));
        }
        right.push((tr("Expires"), &mut expires));
        crate::widgets::halves(ui, t, (tr("Trigger"), &mut trigger), &mut right);
        ui.add_space(10.0);
        ui.add(
            crate::widgets::area(&mut self.alert.message)
                .hint_text(tr("Something to remember"))
                .desired_rows(1)
                .desired_width(full),
        );
        crate::widgets::form_rule(ui, t);
        crate::widgets::field_label(ui, t, tr("Notify me"));
        let webhook_on = self.webhook_on.get_or_insert(!self.alert.webhook.trim().is_empty());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            crate::widgets::chip(ui, t, &mut self.alert.notify, ph::BELL, tr("Notification"));
            crate::widgets::chip(ui, t, &mut self.alert.mobile, ph::BELL_RINGING, tr("Mobile"));
            crate::widgets::chip(ui, t, &mut self.alert.sound, ph::SPEAKER_HIGH, tr("Sound"));
            crate::widgets::chip(ui, t, webhook_on, ph::WEBHOOKS_LOGO, tr("Webhook"));
            crate::widgets::chip(ui, t, &mut self.alert.telegram, ph::TELEGRAM_LOGO, tr("Telegram"));
            crate::widgets::chip(ui, t, &mut self.alert.email, ph::ENVELOPE_SIMPLE, tr("Email"));
        });
        if !*webhook_on {
            self.alert.webhook.clear();
        } else {
            ui.add_space(4.0);
            stacked(ui, t, tr("Webhook URL"), full, |ui| {
                ui.add(
                    field(&mut self.alert.webhook)
                        .hint_text(tr("https://…"))
                        .desired_width(full),
                );
            });
        }
        let quiet = |ui: &mut Ui, text: &str| {
            ui.label(egui::RichText::new(text).color(t.text3).size(11.5));
        };
        if self.alert.mobile && !self.mobile_ready {
            quiet(ui, tr("Set up mobile notifications in Settings → Notifications."));
        }
        if self.alert.mobile {
            mobile_options(ui, t, &mut self.alert, full, true);
            // Honest coverage: what the external watcher can read
            // from a public source, and what stays on this computer.
            let mut probe = self.alert.clone();
            probe.condition = self.sources[self.sel].cond.clone();
            let symbols: Vec<&str> = match self.list {
                Some(k) => self.lists[k].1.iter().map(String::as_str).collect(),
                None => vec![self.symbol.as_str()],
            };
            let covered = symbols
                .iter()
                .filter(|symbol| crate::external::coverage_for(&probe, symbol) == Coverage::WatcherReady)
                .count();
            quiet(
                ui,
                if !symbols.is_empty() && covered == symbols.len() {
                    tr("Also with the computer off, once the watcher is set up.")
                } else if covered > 0 {
                    tr("Also with the computer off for some symbols in this list, once the watcher is set up.")
                } else {
                    tr("Only with the computer on.")
                },
            );
        }
        if self.alert.telegram && !self.telegram_ready {
            quiet(ui, tr("Set up Telegram in Settings → Notifications."));
        }
        if self.alert.email && !self.email_ready {
            quiet(ui, tr("Set up email in Settings → Notifications."));
        }
        if self.alert.sound {
            // Its own tone and repeat, or Settings' ("Default").
            let defaults = crate::sound::defaults(&app.store);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let gap = 8.0;
                ui.spacing_mut().item_spacing.x = gap;
                let play_w = 36.0;
                let w = ((full - play_w - gap * 2.0) / 2.0).floor();
                let mut tone = self.alert.tone.as_deref().and_then(Tone::from_key);
                let default_tone = trf!("Default ({})", tr(defaults.tone.name()));
                crate::widgets::combo("alert-tone")
                    .width(w)
                    .selected_text(tone.map_or(default_tone.clone(), |x| tr(x.name()).to_string()))
                    .show_ui(ui, |ui| {
                        crate::widgets::option_value(ui, &mut tone, None, default_tone.as_str());
                        for x in Tone::ALL {
                            crate::widgets::option_value(ui, &mut tone, Some(x), tr(x.name()));
                        }
                    });
                let mut repeat = self.alert.repeat.map(Repeat::from_code);
                let default_repeat = trf!("Default ({})", defaults.repeat.label());
                crate::widgets::combo("alert-repeat")
                    .width(w)
                    .selected_text(repeat.map_or(default_repeat.clone(), |r| r.label()))
                    .show_ui(ui, |ui| {
                        crate::widgets::option_value(ui, &mut repeat, None, default_repeat.as_str());
                        for r in Repeat::ALL {
                            crate::widgets::option_value(ui, &mut repeat, Some(r), r.label());
                        }
                    });
                let spec = crate::sound::Spec {
                    tone: tone.unwrap_or(defaults.tone),
                    ..defaults
                };
                if crate::widgets::button(ui, crate::widgets::Kind::Secondary, true, Some(ph::PLAY), "")
                    .on_hover_text(tr("Play"))
                    .clicked()
                {
                    crate::sound::preview(spec);
                }
                let new_tone = tone.map(|x| x.key().to_string());
                if new_tone != self.alert.tone && tone.is_some() {
                    crate::sound::preview(spec);
                }
                self.alert.tone = new_tone;
                self.alert.repeat = repeat.map(Repeat::code);
            });
        }
    }

    fn buttons(&mut self, ui: &mut Ui, app: &mut App, editing: bool, done: &mut Done) {
        let t = app.t();
        let src = self.sources[self.sel].cond.clone();
        if !self.error.is_empty() {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(trm(&self.error)).color(t.neg));
        }
        footer_rule(ui, &t);
        ui.horizontal(|ui| {
            if editing && crate::widgets::button(ui, crate::widgets::Kind::Danger, true, None, tr("Delete")).clicked() {
                app.delete_alert(self.alert.id);
                *done = Done::Close;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if editing { tr("Save") } else { tr("Create") };
                if crate::widgets::primary(ui, &format!("  {label}  ")).clicked() {
                    match self.build(&src, app) {
                        Ok(a) => {
                            if self.alert.mobile && !self.mobile_ready {
                                self.error =
                                    nt!("Set up mobile notifications in Settings → Notifications first.").into();
                                return;
                            }
                            if self.alert.telegram && !self.telegram_ready {
                                self.error = nt!("Set up Telegram in Settings → Notifications first.").into();
                                return;
                            }
                            if self.alert.email && !self.email_ready {
                                self.error = nt!("Set up email in Settings → Notifications first.").into();
                                return;
                            }
                            for a in self.per_interval(a) {
                                app.save_alert(a);
                            }
                            *done = Done::Close;
                        }
                        Err(e) => self.error = e,
                    }
                }
                if crate::widgets::secondary(ui, tr("Cancel")).clicked() {
                    *done = Done::Close;
                }
            });
        });
    }

    /// Whether the watched source picks its intervals: a study or a
    /// script the watcher can run on any bars.
    fn picks_interval(&self) -> bool {
        let s = &self.sources[self.sel];
        s.anywhere && s.cond.on_study()
    }

    /// A study's or a script's alert, once per picked interval; anything
    /// else is one. An edited alert stays itself on its own interval while
    /// that's still ticked (else on the first), and the others are new.
    fn per_interval(&self, a: Alert) -> Vec<Alert> {
        if !self.picks_interval() || !a.condition.on_study() {
            return vec![a];
        }
        let own = self.tfs.iter().position(|tf| *tf == a.tf).unwrap_or(0);
        self.tfs
            .iter()
            .enumerate()
            .map(|(k, tf)| Alert {
                id: if k == own { a.id } else { 0 },
                tf: tf.clone(),
                ..a.clone()
            })
            .collect()
    }

    fn build(&self, src: &Condition, app: &App) -> Result<Alert, String> {
        let mut a = self.alert.clone();
        match self.list {
            Some(k) => {
                let name = self.lists[k].0.clone();
                // The list's symbols now (kept as they were if it's gone).
                let symbols = match app.watchlists.iter().find(|w| w.name == name) {
                    Some(w) => w.symbols().into_iter().take(MAX_LIST).collect(),
                    None => a.list.as_ref().map(|l| l.symbols.clone()).unwrap_or_default(),
                };
                if symbols.is_empty() {
                    return Err(nt!("That watchlist has no symbols.").into());
                }
                a.list = Some(ListTarget { name, symbols });
                a.symbol = String::new();
                a.sym = None;
            }
            None => {
                a.list = None;
                if a.symbol.is_empty() {
                    a.symbol = self.symbol.clone();
                }
            }
        }
        a.condition = match src.clone() {
            Condition::Price { .. } => {
                if !(self.value.is_finite()) {
                    return Err(nt!("Enter a price.").into());
                }
                Condition::Price {
                    op: self.op,
                    value: self.value,
                }
            }
            Condition::Line {
                t1,
                p1,
                t2,
                p2,
                extend,
                drawing,
                ..
            } => Condition::Line {
                op: self.op,
                t1,
                p1,
                t2,
                p2,
                extend,
                drawing,
            },
            Condition::Plot {
                uid,
                study,
                plot,
                title,
                ..
            } => Condition::Plot {
                uid,
                study,
                plot,
                title,
                op: self.op,
                value: (!self.vs_price).then_some(self.value),
            },
            s @ Condition::Script { .. } => s,
            Condition::Series {
                series,
                label,
                coverage,
                ..
            } => {
                if !self.value.is_finite() {
                    return Err(nt!("Enter a value.").into());
                }
                Condition::Series {
                    series,
                    label,
                    op: self.op,
                    value: self.value,
                    coverage,
                }
            }
            s @ (Condition::NewValue { .. } | Condition::Stale { .. } | Condition::Event { .. }) => s,
            Condition::Move { .. } => {
                if !(self.pct.is_finite() && self.pct > 0.0) {
                    return Err(nt!("Enter the change in %, more than 0.").into());
                }
                // The day's change, as the watchlist's. An alert made
                // before with its own bars and interval keeps them.
                let kept = self.alert.id != 0 && matches!(self.alert.condition, Condition::Move { .. });
                if !kept {
                    a.tf = "1D".into();
                }
                Condition::Move {
                    dir: self.dir,
                    pct: self.pct,
                    bars: self.bars.round().clamp(1.0, 500.0) as u32,
                }
            }
        };
        let now = now_ms();
        a.expires = self.expire.then(|| match self.kept_expiry {
            Some((at, days)) if days == self.expire_days && at > now => at,
            _ => now + self.expire_days as i64 * 86_400_000,
        });
        if !a.webhook.trim().is_empty() && !a.webhook.trim().starts_with("http") {
            return Err(nt!("The webhook URL should start with https://").into());
        }
        a.active = true;
        Ok(a)
    }
}

/// The mobile notice's own settings, shown while Mobile is on: how
/// loudly it arrives, the quiet time between repeats, and when around
/// the event it is sent.
fn mobile_options(ui: &mut Ui, t: &Theme, alert: &mut Alert, full: f32, when: bool) {
    use crate::widgets::pair;
    ui.add_space(6.0);
    let priority = &mut alert.priority;
    let cooldown = &mut alert.cooldown_mins;
    let mut priority_field = |ui: &mut Ui, w: f32| {
        crate::widgets::combo("alert-mobile-priority")
            .width(w)
            .selected_text(tr(priority.name()))
            .show_ui(ui, |ui| {
                for p in Priority::ALL {
                    crate::widgets::option_value(ui, priority, p, tr(p.name()));
                }
            });
    };
    let mut cooldown_field = |ui: &mut Ui, w: f32| {
        crate::widgets::combo("alert-mobile-cooldown")
            .width(w)
            .selected_text(cooldown_name(*cooldown))
            .show_ui(ui, |ui| {
                for m in [0, 5, 15, 30, 60, 240, 1440] {
                    crate::widgets::option_value(ui, cooldown, m, cooldown_name(m));
                }
            });
    };
    pair(
        ui,
        t,
        (tr("Mobile priority"), &mut priority_field),
        (tr("Quiet between repeats"), &mut cooldown_field),
    );
    if !when {
        return;
    }
    ui.add_space(4.0);
    let offset = &mut alert.offset_mins;
    crate::widgets::stacked(ui, t, tr("Send the mobile notice"), full, |ui| {
        crate::widgets::combo("alert-mobile-offset")
            .width(full)
            .selected_text(offset_name(*offset))
            .show_ui(ui, |ui| {
                for m in [-1440, -60, -30, -15, 0, 15, 30, 60, 1440] {
                    crate::widgets::option_value(ui, offset, m, offset_name(m));
                }
            });
    });
}

fn cooldown_name(mins: u32) -> String {
    match mins {
        0 => tr("No quiet time").to_string(),
        60 => tr("1 hour").to_string(),
        1440 => tr("1 day").to_string(),
        m if m.is_multiple_of(60) => trf!("{} hours", m / 60),
        m => trf!("{m} minutes"),
    }
}

fn offset_name(mins: i32) -> String {
    match mins {
        -1440 => tr("1 day before the event").to_string(),
        -60 => tr("1 hour before the event").to_string(),
        -30 => tr("30 minutes before the event").to_string(),
        -15 => tr("15 minutes before the event").to_string(),
        0 => tr("When it happens").to_string(),
        15 => tr("15 minutes after").to_string(),
        30 => tr("30 minutes after").to_string(),
        60 => tr("1 hour after").to_string(),
        1440 => tr("1 day after").to_string(),
        m if m < 0 => {
            let m = -m;
            trf!("{m} minutes before the event")
        }
        m => trf!("{m} minutes after"),
    }
}

/// Create / edit an alert on a named series: a level, a new reading, or
/// data that stopped. Opened from the bell beside a datum (Research's
/// macro rows first; any series with an identity can join).
pub struct SeriesAlertForm {
    alert: Alert,
    series: String,
    label: String,
    /// A company's filings: which company, and what to watch.
    sec: Option<(u64, What)>,
    coverage: Coverage,
    /// 0 level, 1 new value, 2 stale.
    kind: usize,
    op: Op,
    value_text: String,
    hours: u32,
    mobile_ready: bool,
    error: String,
}

impl SeriesAlertForm {
    fn new(app: &App, series: &str, label: &str, value: Option<f64>, _coverage: Coverage) -> Self {
        SeriesAlertForm {
            alert: Alert {
                symbol: String::new(),
                tf: "1D".into(),
                // Asked for only where it can be sent.
                mobile: crate::filing_alerts::parse(series).is_none() || crate::mobile::ready(&app.store),
                freq: Freq::OncePerBar,
                ..Alert::default()
            },
            series: series.to_string(),
            sec: crate::filing_alerts::parse(series),
            label: label.to_string(),
            coverage: crate::external::series_coverage(series),
            kind: 1,
            op: Op::Crossing,
            value_text: value.map(number_text).unwrap_or_default(),
            hours: 48,
            mobile_ready: crate::mobile::ready(&app.store),
            error: String::new(),
        }
    }

    fn edit(app: &App, a: Alert) -> Self {
        let (series, label, _stored_coverage, kind, op, value, hours) = match &a.condition {
            Condition::Series {
                series,
                label,
                op,
                value,
                coverage,
            } => (series.clone(), label.clone(), *coverage, 0, *op, Some(*value), 48),
            Condition::NewValue {
                series,
                label,
                coverage,
            } => (series.clone(), label.clone(), *coverage, 1, Op::Crossing, None, 48),
            Condition::Stale {
                series,
                label,
                hours,
                coverage,
            } => (series.clone(), label.clone(), *coverage, 2, Op::Crossing, None, *hours),
            _ => (
                String::new(),
                String::new(),
                Coverage::PcOnly,
                1,
                Op::Crossing,
                None,
                48,
            ),
        };
        // Recomputed, never trusted from the saved alert: coverage
        // follows what the watcher can actually read today.
        let coverage = crate::external::series_coverage(&series);
        SeriesAlertForm {
            alert: a,
            sec: crate::filing_alerts::parse(&series),
            series,
            label,
            coverage,
            kind,
            op,
            value_text: value.map(number_text).unwrap_or_default(),
            hours,
            mobile_ready: crate::mobile::ready(&app.store),
            error: String::new(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) -> Done {
        let editing = self.alert.id != 0;
        let mut done = Done::Keep;
        let title = if editing { tr("Edit alert") } else { tr("Create alert") };
        let max_h = (ui.ctx().content_rect().height() - 210.0).max(200.0);
        let close = frame_icon(ui, t, Some(ph::ALARM), title, 520.0, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .max_height(max_h)
                .show(ui, |ui| self.form(ui, app, t));
            self.buttons(ui, app, editing, &mut done);
        });
        if close {
            done = Done::Close;
        }
        done
    }

    fn form(&mut self, ui: &mut Ui, _app: &mut App, t: &Theme) {
        use crate::widgets::{field, pair, stacked};
        let full = ui.available_width();
        ui.label(
            egui::RichText::new(match self.sec {
                Some(_) => self.label.clone(),
                None => format!("{} ({})", self.label, self.series),
            })
            .font(crate::theme::medium(13.5))
            .color(t.text),
        );
        ui.label(
            egui::RichText::new(match self.coverage {
                Coverage::WatcherReady => tr("Also with the computer off, once the watcher is set up."),
                Coverage::PcOnly => tr("Only with the computer on."),
            })
            .color(t.text3)
            .size(11.5),
        );
        ui.add_space(8.0);
        let kind = &mut self.kind;
        let sec = &mut self.sec;
        stacked(ui, t, tr("Watch"), full, |ui| {
            if let Some((_, what)) = sec {
                crate::widgets::combo("series-alert-filings")
                    .width(full)
                    .selected_text(what.label())
                    .show_ui(ui, |ui| {
                        for w in What::ALL {
                            crate::widgets::option_value(ui, what, w, w.label());
                        }
                    });
                return;
            }
            crate::widgets::combo("series-alert-kind")
                .width(full)
                .selected_text(kind_name(*kind))
                .show_ui(ui, |ui| {
                    for k in 0..3 {
                        crate::widgets::option_value(ui, kind, k, kind_name(k));
                    }
                });
        });
        ui.add_space(4.0);
        match self.kind {
            0 => {
                let op = &mut self.op;
                let value_text = &mut self.value_text;
                let mut op_field = |ui: &mut Ui, w: f32| {
                    crate::widgets::combo("series-alert-op")
                        .width(w)
                        .selected_text(tr(op.name()))
                        .show_ui(ui, |ui| {
                            for o in Op::ALL {
                                crate::widgets::option_value(ui, op, o, tr(o.name()));
                            }
                        });
                };
                let mut value_field = |ui: &mut Ui, w: f32| {
                    ui.add(field(value_text).hint_text(tr("Value")).desired_width(w));
                };
                pair(ui, t, (tr("When it's"), &mut op_field), (tr("Value"), &mut value_field));
            }
            2 => {
                let hours = &mut self.hours;
                stacked(ui, t, tr("No new value for"), full, |ui| {
                    crate::widgets::combo("series-alert-hours")
                        .width(full)
                        .selected_text(trf!("{hours} hours"))
                        .show_ui(ui, |ui| {
                            for h in [12, 24, 48, 96, 168] {
                                crate::widgets::option_value(ui, hours, h, trf!("{h} hours"));
                            }
                        });
                });
            }
            _ => {}
        }
        ui.add_space(4.0);
        let freq = &mut self.alert.freq;
        stacked(ui, t, tr("Trigger"), full, |ui| {
            let filings = self.sec.is_some();
            let name = |f: Freq| match filings {
                true => crate::filing_alerts::freq_label(f),
                false => tr(f.name()),
            };
            crate::widgets::combo("series-alert-freq")
                .width(full)
                .selected_text(name(*freq))
                .show_ui(ui, |ui| {
                    for f in [Freq::Once, Freq::OncePerBar] {
                        crate::widgets::option_value(ui, freq, f, name(f));
                    }
                });
        });
        ui.add_space(10.0);
        ui.add(
            crate::widgets::area(&mut self.alert.message)
                .hint_text(tr("Something to remember"))
                .desired_rows(1)
                .desired_width(full),
        );
        crate::widgets::form_rule(ui, t);
        crate::widgets::field_label(ui, t, tr("Notify me"));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            crate::widgets::chip(ui, t, &mut self.alert.notify, ph::BELL, tr("Notification"));
            crate::widgets::chip(ui, t, &mut self.alert.mobile, ph::BELL_RINGING, tr("Mobile"));
            crate::widgets::chip(ui, t, &mut self.alert.sound, ph::SPEAKER_HIGH, tr("Sound"));
        });
        if self.alert.mobile && !self.mobile_ready {
            ui.label(
                egui::RichText::new(tr("Set up mobile notifications in Settings → Notifications."))
                    .color(t.text3)
                    .size(11.5),
            );
        }
        if self.alert.mobile {
            mobile_options(ui, t, &mut self.alert, full, self.sec.is_none());
        }
    }

    fn buttons(&mut self, ui: &mut Ui, app: &mut App, editing: bool, done: &mut Done) {
        let t = app.t();
        if !self.error.is_empty() {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(trm(&self.error)).color(t.neg));
        }
        footer_rule(ui, &t);
        ui.horizontal(|ui| {
            if editing && crate::widgets::button(ui, crate::widgets::Kind::Danger, true, None, tr("Delete")).clicked() {
                app.delete_alert(self.alert.id);
                *done = Done::Close;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if editing { tr("Save") } else { tr("Create") };
                if crate::widgets::primary(ui, &format!("  {label}  ")).clicked() {
                    match self.build() {
                        Ok(a) => {
                            if a.mobile && !self.mobile_ready {
                                self.error =
                                    nt!("Set up mobile notifications in Settings → Notifications first.").into();
                                return;
                            }
                            app.save_alert(a);
                            *done = Done::Close;
                        }
                        Err(e) => self.error = e,
                    }
                }
                if crate::widgets::secondary(ui, tr("Cancel")).clicked() {
                    *done = Done::Close;
                }
            });
        });
    }

    fn build(&self) -> Result<Alert, String> {
        let mut a = self.alert.clone();
        a.symbol = String::new();
        a.list = None;
        let mut series = self.series.clone();
        if let Some((cik, what)) = self.sec {
            series = crate::filing_alerts::series(cik, what);
            // Told as soon as it's out.
            a.offset_mins = 0;
        }
        a.condition = match self.kind {
            0 => {
                let value: f64 = self
                    .value_text
                    .trim()
                    .replace(',', ".")
                    .parse()
                    .map_err(|_| nt!("Enter a value.").to_string())?;
                if !value.is_finite() {
                    return Err(nt!("Enter a value.").into());
                }
                Condition::Series {
                    series: self.series.clone(),
                    label: self.label.clone(),
                    op: self.op,
                    value,
                    coverage: self.coverage,
                }
            }
            2 => Condition::Stale {
                series: self.series.clone(),
                label: self.label.clone(),
                hours: self.hours,
                coverage: self.coverage,
            },
            _ => Condition::NewValue {
                series,
                label: self.label.clone(),
                coverage: self.coverage,
            },
        };
        a.active = true;
        Ok(a)
    }
}

fn kind_name(kind: usize) -> String {
    match kind {
        0 => tr("Level").to_string(),
        2 => tr("Data stopped").to_string(),
        _ => tr("New value").to_string(),
    }
}

/// Create / edit an alert on a scheduled macro event: a central-bank
/// decision or a big release at its officially published time, or a
/// FRED calendar release, which publishes a date and no hour. The
/// notice goes out before, at or after the event, as picked under
/// Mobile; one alert carries one moment, so a second moment is a
/// second alert.
pub struct EventAlertForm {
    alert: Alert,
    event: String,
    label: String,
    source: String,
    /// Cached when the form opens (and when the kind changes): a
    /// FRED event reads the local calendar, which must not happen
    /// every frame.
    occurrences: Vec<opentern_engine::events::Occurrence>,
    mobile_ready: bool,
    error: String,
}

impl EventAlertForm {
    fn new(app: &App, event: &str, label: &str, source: &str) -> Self {
        EventAlertForm {
            alert: Alert {
                symbol: String::new(),
                tf: "1D".into(),
                mobile: true,
                freq: Freq::EveryTime,
                priority: Priority::High,
                ..Alert::default()
            },
            event: event.to_string(),
            label: label.to_string(),
            source: source.to_string(),
            occurrences: crate::macro_events::occurrences(event),
            mobile_ready: crate::mobile::ready(&app.store),
            error: String::new(),
        }
    }

    fn edit(app: &App, mut a: Alert) -> Self {
        let (event, label, source) = match &a.condition {
            Condition::Event {
                event, label, source, ..
            } => (event.clone(), label.clone(), source.clone()),
            _ => (String::new(), String::new(), String::new()),
        };
        if a.freq != Freq::Once {
            a.freq = Freq::EveryTime;
        }
        EventAlertForm {
            occurrences: crate::macro_events::occurrences(&event),
            alert: a,
            event,
            label,
            source,
            mobile_ready: crate::mobile::ready(&app.store),
            error: String::new(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) -> Done {
        let editing = self.alert.id != 0;
        let mut done = Done::Keep;
        let title = if editing { tr("Edit alert") } else { tr("Create alert") };
        let max_h = (ui.ctx().content_rect().height() - 210.0).max(200.0);
        let close = frame_icon(ui, t, Some(ph::ALARM), title, 520.0, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .max_height(max_h)
                .show(ui, |ui| self.form(ui, t));
            self.buttons(ui, app, editing, &mut done);
        });
        if close {
            done = Done::Close;
        }
        done
    }

    fn form(&mut self, ui: &mut Ui, t: &Theme) {
        use crate::widgets::stacked;
        let full = ui.available_width();
        let fred = crate::macro_events::is_fred(&self.event);
        // A catalogue event can be swapped for another; a FRED
        // release is the one whose bell was clicked.
        if !fred {
            let event = &mut self.event;
            let label = &mut self.label;
            let source = &mut self.source;
            let occurrences = &mut self.occurrences;
            let selected = crate::macro_events::label_text(event, label);
            stacked(ui, t, tr("Event"), full, |ui| {
                crate::widgets::combo("event-alert-kind")
                    .width(full)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for k in opentern_engine::events::CATALOG {
                            if crate::widgets::option_value(
                                ui,
                                event,
                                k.id.to_string(),
                                crate::macro_events::label_text(k.id, k.label),
                            )
                            .clicked()
                            {
                                *label = k.label.to_string();
                                *source = k.source.to_string();
                                *occurrences = crate::macro_events::occurrences(k.id);
                            }
                        }
                    });
            });
            ui.add_space(4.0);
        } else {
            ui.label(
                egui::RichText::new(self.label.clone())
                    .font(crate::theme::medium(13.5))
                    .color(t.text),
            );
        }
        // Provenance and the next occurrence, in the user's timezone:
        // what this alert is actually waiting for.
        let now = now_ms();
        let next = opentern_engine::events::next_occurrence(&self.occurrences, now);
        let quiet = |ui: &mut Ui, text: String| {
            ui.label(egui::RichText::new(text).color(t.text3).size(11.5));
        };
        match next {
            Some(o) => quiet(
                ui,
                trf!("Next: {} · {}", crate::macro_events::when_text(o), self.source),
            ),
            None => quiet(ui, tr("No upcoming date is known for this event yet.").to_string()),
        }
        if fred {
            quiet(
                ui,
                tr("FRED publishes the date only, no hour: the notice is for that day, never an exact time.")
                    .to_string(),
            );
            quiet(
                ui,
                tr("Also with the computer off, with the dates last synced; a reschedule while it is off is seen when it returns.")
                    .to_string(),
            );
        } else {
            if let Some(k) = opentern_engine::events::kind(&self.event) {
                quiet(ui, crate::macro_events::note_text(k.id));
                if let Some(last) = k.dates.last() {
                    quiet(
                        ui,
                        trf!(
                            "Official schedule checked {}; known until {}.",
                            opentern_engine::events::CHECKED,
                            last
                        ),
                    );
                }
            }
            quiet(
                ui,
                tr("Also with the computer off, once the watcher is set up.").to_string(),
            );
        }
        quiet(
            ui,
            tr("If the computer was off, the notice can arrive up to 12 hours late and says so; after that it is skipped.")
                .to_string(),
        );
        ui.add_space(8.0);
        let freq = &mut self.alert.freq;
        stacked(ui, t, tr("Trigger"), full, |ui| {
            crate::widgets::combo("event-alert-freq")
                .width(full)
                .selected_text(event_freq_name(*freq))
                .show_ui(ui, |ui| {
                    for f in [Freq::EveryTime, Freq::Once] {
                        crate::widgets::option_value(ui, freq, f, event_freq_name(f));
                    }
                });
        });
        ui.add_space(10.0);
        ui.add(
            crate::widgets::area(&mut self.alert.message)
                .hint_text(tr("Something to remember"))
                .desired_rows(1)
                .desired_width(full),
        );
        crate::widgets::form_rule(ui, t);
        crate::widgets::field_label(ui, t, tr("Notify me"));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            crate::widgets::chip(ui, t, &mut self.alert.notify, ph::BELL, tr("Notification"));
            crate::widgets::chip(ui, t, &mut self.alert.mobile, ph::BELL_RINGING, tr("Mobile"));
            crate::widgets::chip(ui, t, &mut self.alert.sound, ph::SPEAKER_HIGH, tr("Sound"));
        });
        if self.alert.mobile && !self.mobile_ready {
            quiet(
                ui,
                tr("Set up mobile notifications in Settings → Notifications.").to_string(),
            );
        }
        if self.alert.mobile {
            mobile_options(ui, t, &mut self.alert, full, true);
            quiet(
                ui,
                tr("One alert, one moment: for a notice before and another after, create a second alert.").to_string(),
            );
        }
    }

    fn buttons(&mut self, ui: &mut Ui, app: &mut App, editing: bool, done: &mut Done) {
        let t = app.t();
        if !self.error.is_empty() {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(trm(&self.error)).color(t.neg));
        }
        footer_rule(ui, &t);
        ui.horizontal(|ui| {
            if editing && crate::widgets::button(ui, crate::widgets::Kind::Danger, true, None, tr("Delete")).clicked() {
                app.delete_alert(self.alert.id);
                *done = Done::Close;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if editing { tr("Save") } else { tr("Create") };
                if crate::widgets::primary(ui, &format!("  {label}  ")).clicked() {
                    if self.alert.mobile && !self.mobile_ready {
                        self.error = nt!("Set up mobile notifications in Settings → Notifications first.").into();
                        return;
                    }
                    app.save_alert(self.build());
                    *done = Done::Close;
                }
                if crate::widgets::secondary(ui, tr("Cancel")).clicked() {
                    *done = Done::Close;
                }
            });
        });
    }

    fn build(&self) -> Alert {
        let mut a = self.alert.clone();
        a.symbol = String::new();
        a.list = None;
        a.condition = Condition::Event {
            event: self.event.clone(),
            label: self.label.clone(),
            source: self.source.clone(),
            coverage: Coverage::WatcherReady,
        };
        a.active = true;
        a
    }
}

fn event_freq_name(freq: Freq) -> String {
    match freq {
        Freq::Once => tr("Only the next one").to_string(),
        _ => tr("Every occurrence").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use crate::dialogs::Modal;
    use crate::drive::Driver;
    use opentern_engine::alerts::Alert;

    /// An indicator is one choice under Watch, its plots a second list.
    #[test]
    fn indicators_group_their_plots() {
        let mut d = Driver::new("alert-groups");
        d.app
            .add_study(opentern_series::builtins::by_id("bb").expect("Bollinger Bands"));
        d.frame(vec![]);
        d.app.open_alert_dialog(None);
        let Some(Modal::Alert(f)) = &d.app.modal else {
            panic!("the alert dialog")
        };
        assert_eq!(f.groups[0], d.app.chart.symbol.ticker(), "the price first");
        let bb = f.groups.iter().position(|g| g == "BB").expect("BB is one choice");
        let plots: Vec<&str> = f
            .sources
            .iter()
            .filter(|s| s.group == bb)
            .map(|s| s.item.as_str())
            .collect();
        assert_eq!(plots.len(), 3, "{plots:?}");
        // The price: a level, or a change in %.
        assert_eq!(f.sources.iter().filter(|s| s.group == 0).count(), 2);
    }

    /// Telegram and email are set up in Settings → Notifications: an
    /// alert can't send to one that isn't, and says where to set it up.
    #[test]
    fn telegram_needs_setting_up_first() {
        let mut d = Driver::new("alert-telegram-setup");
        d.frame(vec![]);
        d.app.open_alert_dialog(None);
        let Some(Modal::Alert(f)) = &mut d.app.modal else {
            panic!("the alert dialog")
        };
        f.telegram_ready = false;
        f.alert.telegram = true;
        // It fades in.
        for _ in 0..30 {
            d.frame(vec![]);
        }
        // The form is taller than the dialog now: gather the texts
        // while scrolling to the bottom, wheel over the dialog's left
        // margin, clear of the message area that would keep it.
        let mut texts = d.texts().join("\n");
        for _ in 0..40 {
            d.scroll(egui::pos2(455.0, 450.0), -15.0);
            texts.push('\n');
            texts.push_str(&d.texts().join("\n"));
        }
        assert!(
            texts.contains("Set up Telegram in Settings → Notifications."),
            "{texts}"
        );
        assert!(!texts.contains("Telegram bot token"), "no setup in the dialog: {texts}");
        let before = d.app.alerts.list.len();
        let r = d
            .all_texts()
            .into_iter()
            .find(|(s, _)| s.trim() == "Create")
            .map(|(_, r)| r)
            .expect("Create");
        d.click(r.center());
        for _ in 0..3 {
            d.frame(vec![]);
        }
        assert_eq!(d.app.alerts.list.len(), before, "not created");
        let texts = d.texts().join("\n");
        assert!(
            texts.contains("Set up Telegram in Settings → Notifications first."),
            "{texts}"
        );
    }

    /// Every symbol in a watchlist: only what works on any symbol is
    /// offered (a change in %, indicators), and "Only once" isn't.
    #[test]
    fn a_watchlist_alert_offers_what_works_everywhere() {
        let mut d = Driver::new("alert-list");
        d.app.add_study(opentern_series::builtins::by_id("rsi").expect("RSI"));
        d.frame(vec![]);
        d.app.open_alert_dialog(None);
        let Some(Modal::Alert(f)) = &mut d.app.modal else {
            panic!("the alert dialog")
        };
        assert_eq!(f.list, None, "this symbol first");
        f.list = Some(0);
        for _ in 0..3 {
            d.frame(vec![]);
        }
        let Some(Modal::Alert(mut f)) = d.app.modal.take() else {
            panic!("still open")
        };
        let src = f.sources[f.sel].cond.clone();
        assert!(
            matches!(src, opentern_engine::alerts::Condition::Move { .. }),
            "{src:?}"
        );
        assert_eq!(f.alert.freq, opentern_engine::alerts::Freq::OncePerBar);
        assert!(!f.sources[0].anywhere, "a price level is the chart's symbol's");
        assert!(
            f.sources
                .iter()
                .any(|s| s.anywhere && matches!(s.cond, opentern_engine::alerts::Condition::Plot { .. }))
        );
        f.pct = 3.0;
        let a = f.build(&src, &d.app).expect("builds");
        let list = a.list.expect("a watchlist alert");
        assert_eq!(list.name, d.app.watchlists[0].name);
        assert_eq!(
            list.symbols.len(),
            d.app.watchlists[0].symbols().len().min(super::MAX_LIST)
        );
        assert!(a.symbol.is_empty());
        assert_eq!(
            a.condition,
            opentern_engine::alerts::Condition::Move {
                dir: opentern_engine::alerts::Dir::Up,
                pct: 3.0,
                bars: 1
            }
        );
        assert_eq!(a.tf, "1D", "the day's change");
        // Back to this symbol: a plain alert again.
        f.list = None;
        let a = f.build(&src, &d.app).expect("builds");
        assert!(a.list.is_none());
        assert_eq!(a.symbol, d.app.chart.symbol.id);
    }

    /// An indicator's Value box picks the price or a number, as a price
    /// alert's picks its unit: "Price" is a menu; the number's caret opens
    /// the same menu to go back.
    #[test]
    fn a_plots_value_is_the_price_or_a_number() {
        use crate::icons::ph;
        let mut d = Driver::new("alert-plot-value");
        d.app.add_study(opentern_series::builtins::by_id("rsi").expect("RSI"));
        d.frame(vec![]);
        d.app.open_alert_dialog(None);
        let Some(Modal::Alert(f)) = &mut d.app.modal else {
            panic!("the alert dialog")
        };
        f.still_intervals(false);
        for _ in 0..30 {
            d.frame(vec![]);
        }
        let vs_price = |d: &Driver| match &d.app.modal {
            Some(Modal::Alert(f)) => f.vs_price,
            _ => panic!("the alert dialog"),
        };
        assert!(!vs_price(&d));
        assert!(d.text_rect("Compared with").is_none(), "no row of its own");
        // The number's caret: the rightmost one in When it's row.
        let row = d.text_rect("Crossing").expect("When it's").center().y;
        let caret = d
            .text_rects(ph::CARET_DOWN)
            .into_iter()
            .filter(|r| (r.center().y - row).abs() < 12.0)
            .max_by(|a, b| a.center().x.total_cmp(&b.center().x))
            .expect("the Value box's caret");
        d.click(caret.center());
        d.frame(vec![]);
        let price = *d.text_rects("Price").last().expect("the menu");
        d.click(price.center());
        d.frame(vec![]);
        assert!(vs_price(&d), "back to the price");
        // "Price" is a menu now: pick a number again.
        let shown = d.text_rect("Price").expect("the Value box");
        d.click(shown.center());
        d.frame(vec![]);
        let value = d.text_rect("A value").expect("the menu");
        d.click(value.center());
        d.frame(vec![]);
        assert!(!vs_price(&d), "a number again");
        assert_eq!(d.app.panics, 0);
    }

    /// A study's alert on several intervals is one alert per interval; an
    /// edited one keeps the first. A price level stays one alert.
    #[test]
    fn an_alert_per_picked_interval() {
        use opentern_engine::alerts::Condition;
        let mut d = Driver::new("alert-intervals");
        d.app.add_study(opentern_series::builtins::by_id("rsi").expect("RSI"));
        d.frame(vec![]);
        d.app.open_alert_dialog(None);
        let Some(Modal::Alert(mut f)) = d.app.modal.take() else {
            panic!("the alert dialog")
        };
        assert_eq!(f.tfs, vec![d.app.chart.tf.label()], "the chart's interval first");
        f.sel = f
            .sources
            .iter()
            .position(|s| matches!(s.cond, Condition::Plot { .. }))
            .expect("RSI's plot");
        f.tfs = vec!["15m".into(), "1h".into()];
        let src = f.sources[f.sel].cond.clone();
        let a = f.build(&src, &d.app).expect("builds");
        let each = f.per_interval(a.clone());
        assert_eq!(each.iter().map(|a| a.tf.as_str()).collect::<Vec<_>>(), ["15m", "1h"]);
        assert!(each.iter().all(|a| a.id == 0 && a.condition == each[0].condition));
        // Edited: it stays itself on its own interval while that's
        // ticked (a 1h alert given 15m too doesn't move to 15m), else on
        // the first.
        let edited = f.per_interval(Alert {
            id: 7,
            tf: "1h".into(),
            ..a.clone()
        });
        let ids: Vec<_> = edited.iter().map(|a| (a.tf.as_str(), a.id)).collect();
        assert_eq!(ids, [("15m", 0), ("1h", 7)]);
        let edited = f.per_interval(Alert {
            id: 7,
            tf: "4h".into(),
            ..a.clone()
        });
        let ids: Vec<_> = edited.iter().map(|a| (a.tf.as_str(), a.id)).collect();
        assert_eq!(ids, [("15m", 7), ("1h", 0)]);
        // A source that can't move intervals: no picker, one alert on
        // the chart's interval.
        f.sources[f.sel].anywhere = false;
        assert!(!f.picks_interval());
        assert_eq!(f.per_interval(a.clone()).len(), 1);
        f.sources[f.sel].anywhere = true;
        // A price level: one alert, whatever was ticked.
        let price = f.sources[0].cond.clone();
        let a = f.build(&price, &d.app).expect("builds");
        assert_eq!(f.per_interval(a).len(), 1);
    }

    /// Editing an alert keeps when it expires, unless its days are
    /// changed (issue #70).
    #[test]
    fn editing_an_alert_keeps_its_expiry() {
        use crate::alerts::now_ms;
        const DAY: i64 = 86_400_000;
        let mut d = Driver::new("alert-keeps-expiry");
        d.frame(vec![]);
        d.app.open_alert_dialog(None);
        let Some(Modal::Alert(f)) = d.app.modal.take() else {
            panic!("the alert dialog")
        };
        let src = f.sources[f.sel].cond.clone();
        let mut a = f.build(&src, &d.app).expect("builds");
        let at = now_ms() + 7 * DAY - 3_600_000;
        a.expires = Some(at);
        let edit = |d: &mut Driver, a: &opentern_engine::alerts::Alert| {
            d.app.open_alert_dialog(Some(a.clone()));
            let Some(Modal::Alert(f)) = d.app.modal.take() else {
                panic!("the alert dialog")
            };
            f
        };
        // Saved as it was: the same moment, shown as 7 days.
        let f = edit(&mut d, &a);
        assert_eq!(f.expire_days, 7);
        let src = f.sources[f.sel].cond.clone();
        assert_eq!(f.build(&src, &d.app).expect("builds").expires, Some(at));
        // The days changed: from now.
        let mut f = edit(&mut d, &a);
        f.expire_days = 3;
        let got = f.build(&src, &d.app).expect("builds").expires.expect("expires");
        assert!((got - (now_ms() + 3 * DAY)).abs() < 60_000, "{got}");
        // Already expired: a fresh 30 days.
        a.expires = Some(now_ms() - DAY);
        let f = edit(&mut d, &a);
        assert_eq!(f.expire_days, 30);
        let got = f.build(&src, &d.app).expect("builds").expires.expect("expires");
        assert!((got - (now_ms() + 30 * DAY)).abs() < 60_000, "{got}");
    }

    /// The unit at the value's end switches the price between a level in
    /// its currency (Crossing…) and a change in % (Moving up…).
    #[test]
    fn the_unit_switches_level_and_percent() {
        use crate::icons::ph;
        use opentern_engine::alerts::Condition;
        let mut d = Driver::new("alert-unit");
        d.frame(vec![]);
        d.app.open_alert_dialog(None);
        for _ in 0..30 {
            d.frame(vec![]);
        }
        let unit = |d: &mut Driver, u: &str| {
            d.all_texts()
                .into_iter()
                .find(|(s, _)| s.starts_with(u) && s.ends_with(ph::CARET_DOWN))
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("the unit {u}"))
        };
        let cond = |d: &Driver| match &d.app.modal {
            Some(Modal::Alert(f)) => f.sources[f.sel].cond.clone(),
            _ => panic!("the alert dialog"),
        };
        assert!(matches!(cond(&d), Condition::Price { .. }));
        assert!(d.texts().iter().any(|s| s == "Crossing"));
        let currency = d.app.chart.symbol.currency.clone();
        let at = unit(&mut d, &currency);
        d.click(at);
        d.frame(vec![]);
        assert!(matches!(cond(&d), Condition::Move { .. }));
        assert!(d.texts().iter().any(|s| s == "Moving up"), "{:?}", d.texts());
        let at = unit(&mut d, "%");
        d.click(at);
        d.frame(vec![]);
        assert!(matches!(cond(&d), Condition::Price { .. }));
    }
}
