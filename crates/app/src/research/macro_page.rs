//! The macro page: one board per area (United States, euro area, Spain,
//! world, crypto), each a set of cards listing its series with the last
//! five years as a line, the latest value, its change since the previous
//! reading and since a year ago, and where it stands in ten years. A
//! click opens the series' chart, the bell an alert on it.

use super::specs::{Board, Group, Row, Unit};
use super::{card, clipped, quiet};
use crate::app::App;
use crate::i18n::{tr, trf};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, CornerRadius, Layout, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_data::board::{Reading, View, chart_symbol};

const BAR_H: f32 = 44.0;
const ROW_H: f32 = 26.0;
const HEAD_H: f32 = 34.0;
const GAP: f32 = 12.0;
/// A card is at least this wide; the page fits as many side by side as
/// it can.
const CARD_W: f32 = 430.0;
/// From here a card also has room for the yearly change.
const YEAR_W: f32 = 500.0;
/// Shares of the last ten years that count as an extreme.
const LOW: f64 = 5.0;
const HIGH: f64 = 95.0;

/// What a click on the board asks for.
enum Ask {
    Chart(&'static Row),
    Bell(&'static Row),
    Event(String, String, String),
}

/// `value` as the row writes it.
pub(crate) fn written(unit: Unit, value: f64) -> String {
    let minus = |s: String| s.replacen('-', "\u{2212}", 1);
    minus(match unit {
        Unit::Pct => format!("{value:.2}%"),
        Unit::Fine => format!("{value:.4}%"),
        Unit::Num(d) => crate::format::grouped(value, d),
        Unit::Big(prefix, one) => {
            let v = value * one;
            let sign = if v < 0.0 { "-" } else { "" };
            format!("{sign}{prefix}{}", crate::format::compact(v.abs()))
        }
    })
}

/// A change, signed, without the percent sign: a rate moves in points.
pub(crate) fn moved(unit: Unit, change: f64) -> String {
    let s = match unit {
        Unit::Pct => format!("{change:.2}"),
        Unit::Fine => format!("{change:.4}"),
        _ => written(unit, change).replacen('\u{2212}', "-", 1),
    };
    // Rounded away: no sign, or "-0.00" reads as a fall.
    if !s.chars().any(|c| c.is_ascii_digit() && c != '0') {
        return "0".into();
    }
    match s.strip_prefix('-') {
        Some(rest) => format!("\u{2212}{rest}"),
        None => format!("+{s}"),
    }
}

/// A stored date for reading: the day for daily and weekly data, the
/// month for the rest.
pub(crate) fn day(date: &str) -> String {
    let Ok(d) = date.parse::<jiff::civil::Date>() else {
        return date.to_string();
    };
    match d.to_zoned(jiff::tz::TimeZone::UTC) {
        Ok(z) => crate::i18n::date(&z, "%-d %b %Y"),
        Err(_) => date.to_string(),
    }
}

impl App {
    pub(super) fn macro_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.panel_load();
        if self.research.panels.on {
            self.panel_page(ui, t);
            return;
        }
        let area = ui.max_rect();
        let bar = Rect::from_min_size(area.min, vec2(area.width(), BAR_H));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(bar.intersect(ui.clip_rect()));
        self.macro_bar(&mut c, t);

        let body = Rect::from_min_max(pos2(area.left() + 10.0, bar.bottom()), area.max);
        let Some(loaded) = self.research.loaded.clone() else {
            ui.put(
                Rect::from_center_size(body.center(), vec2(30.0, 30.0)),
                egui::Spinner::new().size(22.0).color(t.text3),
            );
            return;
        };
        let board = self.research.board;
        let find = self.research.filter.trim().to_lowercase();
        // A search looks through every board.
        let groups: Vec<(&'static Group, Vec<&'static Row>)> = Board::ALL
            .into_iter()
            .filter(|b| *b == board || !find.is_empty())
            .flat_map(|b| b.groups())
            .map(|g| {
                let rows = g
                    .rows
                    .iter()
                    .filter(|r| loaded.readings.contains_key(r.id))
                    .filter(|r| {
                        find.is_empty()
                            || [tr(r.name), r.name, r.id, tr(g.name)]
                                .iter()
                                .any(|s| s.to_lowercase().contains(&find))
                    })
                    .collect::<Vec<_>>();
                (g, rows)
            })
            .filter(|(_, rows)| !rows.is_empty())
            .collect();
        let missing = board
            .groups()
            .iter()
            .flat_map(|g| g.rows)
            .filter(|r| !loaded.readings.contains_key(r.id))
            .count();

        let mut ask = None;
        let mut key = false;
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        egui::ScrollArea::vertical()
            .id_salt(("macro", board, find.is_empty()))
            .auto_shrink([false; 2])
            .show(&mut c, |ui| {
                let width = ui.available_width() - 10.0;
                if groups.is_empty() && !find.is_empty() {
                    ui.add_space(body.height() * 0.3);
                    w::empty_state(ui, t, ph::MAGNIFYING_GLASS, tr("No series found"));
                    return;
                }
                let events = find.is_empty() && matches!(board, Board::Us | Board::Euro | Board::Spain);
                let cols = ((width + GAP) / (CARD_W + GAP)).floor().clamp(1.0, 4.0) as usize;
                let card_w = (width - GAP * (cols as f32 - 1.0)) / cols as f32;
                let top = ui.cursor().min;
                let mut heights = vec![0.0f32; cols];
                let mut place = |h: f32| {
                    // The shortest column takes the next card.
                    let i = (0..cols)
                        .min_by(|a, b| heights[*a].total_cmp(&heights[*b]))
                        .unwrap_or(0);
                    let at = pos2(top.x + i as f32 * (card_w + GAP), top.y + heights[i]);
                    heights[i] += h + GAP;
                    Rect::from_min_size(at, vec2(card_w, h))
                };
                if missing > 0 && find.is_empty() {
                    let r = place(notice_height(board));
                    key |= self.missing_card(ui, t, r, board, missing);
                }
                if events {
                    let rows = event_rows(board, &loaded.releases);
                    if !rows.is_empty() {
                        let r = place(HEAD_H + rows.len() as f32 * ROW_H + 8.0);
                        event_card(ui, t, r, &rows, &mut ask);
                    }
                }
                for (g, rows) in &groups {
                    let r = place(HEAD_H + rows.len() as f32 * ROW_H + 8.0);
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    card(ui, t, r);
                    group_head(ui, t, r, tr(g.name));
                    for (i, row) in rows.iter().enumerate() {
                        let line = Rect::from_min_size(
                            pos2(r.left() + 1.0, r.top() + HEAD_H + i as f32 * ROW_H),
                            vec2(r.width() - 2.0, ROW_H),
                        );
                        if let Some(reading) = loaded.readings.get(row.id) {
                            series_row(ui, t, line, row, loaded.symbol(row.id), reading, &mut ask);
                        }
                    }
                }
                let h = heights.iter().copied().fold(0.0, f32::max);
                ui.allocate_rect(Rect::from_min_size(top, vec2(width, h)), Sense::hover());
            });
        if key {
            self.show_settings(crate::settings::Cat::Providers);
        }
        match ask {
            Some(Ask::Chart(row)) => self.open_series(&chart_symbol(row.id, row.view)),
            Some(Ask::Bell(row)) => {
                let raw = loaded.readings.get(row.id).map(|r| r.raw);
                let id = loaded.symbol(row.id);
                let coverage = crate::external::series_coverage(id);
                self.open_series_alert_dialog(id, tr(row.name), raw, coverage);
            }
            Some(Ask::Event(event, label, source)) => self.open_event_alert_dialog(&event, &label, &source),
            None => {}
        }
    }

    /// Opens a stored series' chart, on days if the chart was on a
    /// shorter interval than any stored series has.
    pub(crate) fn open_series(&mut self, symbol: &str) {
        // A row that shows another source's figures opens theirs.
        let own = self.research.loaded.as_ref().and_then(|l| l.own_symbol(symbol));
        let symbol = own.as_deref().unwrap_or(symbol);
        self.open_symbol_synced(opentern_core::Symbol::bare(symbol));
        if self.chart.tf.is_intraday()
            && let Some(day) = opentern_core::Timeframe::parse("1D")
        {
            self.set_interval_synced(day);
        }
    }

    /// The boards, and last the person's own panels.
    pub(super) fn macro_bar(&mut self, ui: &mut Ui, t: &Theme) {
        let own = self.research.panels.on;
        let mut board = (!own).then_some(self.research.board);
        let mut tabs = Board::ALL.map(|b| (Some(b), tr(b.label()))).to_vec();
        tabs.push((None, tr("My panels")));
        let room = ui.available_width() - if own { 0.0 } else { 200.0 };
        if super::tabs_or_menu(ui, t, "macro-board", &mut board, &tabs, room) {
            self.research.panels.on = board.is_none();
            self.panel_save();
            if let Some(b) = board {
                self.research.board = b;
            }
            self.research.filter.clear();
            self.save_research();
        }
        if own {
            return;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.available_width() > 150.0 {
                w::search_field(ui, t, &mut self.research.filter, tr("Search series"), 170.0);
            }
        });
    }

    /// What isn't in the database yet, and the way to bring it.
    fn missing_card(&self, ui: &mut Ui, t: &Theme, r: Rect, board: Board, missing: usize) -> bool {
        card(ui, t, r);
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r.shrink2(vec2(14.0, 10.0)))
                .layout(Layout::top_down(Align::LEFT)),
        );
        let title = if missing == 1 {
            tr("1 series without data yet").to_string()
        } else {
            trf!("{missing} series without data yet")
        };
        c.label(egui::RichText::new(title).font(theme::medium(13.0)).color(t.text));
        quiet(
            &mut c,
            t,
            match board {
                Board::Us => tr("Most come from FRED, with a free key of yours."),
                Board::Crypto => {
                    tr("CryptoQuant and BGeometrics need a free key of yours; the rest download by themselves.")
                }
                Board::World => tr("Energy needs a free EIA key of yours; the rest download by themselves."),
                _ => tr("They download by themselves, no key needed."),
            },
        );
        if matches!(board, Board::Us | Board::Crypto | Board::World) {
            c.add_space(2.0);
            return w::text_link(&mut c, t, tr("Open Data providers")).clicked();
        }
        false
    }
}

fn notice_height(board: Board) -> f32 {
    if matches!(board, Board::Us | Board::Crypto | Board::World) {
        92.0
    } else {
        62.0
    }
}

fn group_head(ui: &Ui, t: &Theme, r: Rect, name: &str) {
    let y = r.top() + HEAD_H / 2.0 + 1.0;
    let c = Columns::of(Rect::from_min_size(r.min, vec2(r.width(), ROW_H)));
    clipped(
        ui,
        pos2(r.left() + 14.0, y),
        Align2::LEFT_CENTER,
        name,
        theme::semibold(13.0),
        t.text,
        c.value - 70.0 - r.left() - 14.0,
    );
    let label = |x: f32, s: &str| {
        ui.painter()
            .text(pos2(x, y), Align2::RIGHT_CENTER, s, theme::regular(11.0), t.text3)
    };
    label(c.change, tr("Change"));
    if let Some(x) = c.year {
        label(x, tr("1 year"));
    }
    label(c.track.1, tr("10 years"));
}

/// Where a row's columns end (numbers are right-aligned).
struct Columns {
    name_w: f32,
    spark: (f32, f32),
    value: f32,
    change: f32,
    year: Option<f32>,
    track: (f32, f32),
}

impl Columns {
    fn of(r: Rect) -> Columns {
        let right = r.right() - 14.0;
        let track = (right - 46.0, right);
        let year = (r.width() >= YEAR_W).then_some(track.0 - 12.0);
        // Room for "−$221.49B" in each.
        let change = year.map_or(track.0 - 12.0, |x| x - 74.0);
        let value = change - 76.0;
        let spark_r = value - 70.0;
        let spark = (spark_r - 58.0, spark_r);
        Columns {
            name_w: spark.0 - 10.0 - r.left() - 14.0,
            spark,
            value,
            change,
            year,
            track,
        }
    }
}

fn series_row(ui: &mut Ui, t: &Theme, r: Rect, row: &'static Row, id: &str, v: &Reading, ask: &mut Option<Ask>) {
    let resp = ui
        .interact(r, ui.id().with(("series", row.id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let over = ui.rect_contains_pointer(r);
    let c = Columns::of(r);
    let y = r.center().y;
    if over {
        ui.painter().rect_filled(r, 0, t.hover_wash());
    }
    clipped(
        ui,
        pos2(r.left() + 13.0, y),
        Align2::LEFT_CENTER,
        tr(row.name),
        theme::regular(12.5),
        if v.late { t.text3 } else { t.text2 },
        c.name_w,
    );
    // The bell takes the line's place under the pointer.
    let bell = Rect::from_center_size(pos2(c.spark.1 - 10.0, y), vec2(22.0, 22.0));
    let mut on_bell = false;
    if over {
        let b = ui.interact(bell, ui.id().with(("bell", row.id)), Sense::click());
        on_bell = b.hovered();
        let b = w::tool_button_look(ui, t, b, ph::ALARM, tr("Alert on this data"), false);
        if b.clicked() {
            *ask = Some(Ask::Bell(row));
        }
    } else {
        spark(
            ui,
            t,
            Rect::from_x_y_ranges(c.spark.0..=c.spark.1, r.top() + 5.0..=r.bottom() - 5.0),
            &v.spark,
        );
    }
    let p = ui.painter();
    p.text(
        pos2(c.value, y),
        Align2::RIGHT_CENTER,
        written(row.unit, v.value),
        theme::medium(12.5),
        if v.late { t.text3 } else { t.text },
    );
    let delta = |x: f32, d: Option<f64>| {
        let s = d.map_or("—".to_string(), |d| moved(row.unit, d));
        p.text(pos2(x, y), Align2::RIGHT_CENTER, s, theme::regular(12.0), t.text2);
    };
    delta(c.change, v.change);
    if let Some(x) = c.year {
        delta(x, v.year);
    }
    if let Some(pc) = v.percentile {
        let x = |f: f32| c.track.0 + (c.track.1 - c.track.0) * f;
        p.line_segment([pos2(x(0.0), y), pos2(x(1.0), y)], Stroke::new(2.0, t.border));
        let extreme = !(LOW..=HIGH).contains(&pc);
        let col = if extreme { t.accent } else { t.text2 };
        p.circle_filled(pos2(x(pc as f32 / 100.0), y), 3.5, col);
    }
    if resp.clicked() && ask.is_none() {
        *ask = Some(Ask::Chart(row));
    }
    if !on_bell {
        resp.on_hover_ui(|ui| reading_tip(ui, t, row, id, v));
    }
}

/// The whole of a reading: its date, its ten years and its source.
fn reading_tip(ui: &mut Ui, t: &Theme, row: &Row, id: &str, v: &Reading) {
    ui.set_max_width(330.0);
    let line = |ui: &mut Ui, s: String| {
        ui.label(egui::RichText::new(s).font(theme::regular(12.0)).color(t.text2));
    };
    ui.label(
        egui::RichText::new(tr(row.name))
            .font(theme::medium(13.0))
            .color(t.text),
    );
    line(ui, format!("{} · {}", written(row.unit, v.value), day(&v.date)));
    if v.late {
        ui.label(
            egui::RichText::new(tr("Nothing newer has arrived for a while"))
                .font(theme::regular(12.0))
                .color(t.warn),
        );
    }
    if let Some(y) = v.year {
        line(ui, trf!("{} since a year earlier", moved(row.unit, y)));
    }
    if let (Some(pc), Some((lo, hi))) = (v.percentile, v.range) {
        line(
            ui,
            trf!(
                "Since {}: from {} to {}; above {:.0}% of readings",
                day(&v.since),
                written(row.unit, lo),
                written(row.unit, hi),
                pc
            ),
        );
    }
    let sym = opentern_core::Symbol::bare(id);
    let source = opentern_data::registry::provenance_for(&sym).provider;
    ui.label(
        egui::RichText::new(match row.view {
            View::Yoy => format!("{} · {source} · {}", id, tr("yearly change calculated here")),
            View::Step => format!("{} · {source} · {}", id, tr("change calculated here")),
            View::Level => format!("{} · {source}", id),
        })
        .font(theme::regular(11.5))
        .color(t.text3),
    );
}

/// A small line, its last point marked. The zero line shows when the
/// values cross it.
pub(super) fn spark(ui: &Ui, t: &Theme, r: Rect, v: &[f32]) {
    if v.len() < 2 {
        return;
    }
    let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
    let span = (hi - lo).max(f32::EPSILON);
    let flat = hi - lo <= f32::EPSILON * hi.abs().max(1.0);
    let y = |x: f32| {
        if flat {
            r.center().y
        } else {
            r.bottom() - r.height() * (x - lo) / span
        }
    };
    let p = ui.painter();
    if lo < 0.0 && hi > 0.0 {
        p.line_segment(
            [pos2(r.left(), y(0.0)), pos2(r.right(), y(0.0))],
            Stroke::new(1.0, t.border),
        );
    }
    let step = r.width() / (v.len() - 1) as f32;
    let pts: Vec<_> = v
        .iter()
        .enumerate()
        .map(|(i, x)| pos2(r.left() + i as f32 * step, y(*x)))
        .collect();
    let end = pts[pts.len() - 1];
    p.add(egui::Shape::line(pts, Stroke::new(1.3, t.text3)));
    p.circle_filled(end, 2.0, t.accent);
}

/// A date on the calendar card: when, what, a tooltip, and the alert it
/// makes (event, label, source).
struct EventRow {
    when: String,
    what: String,
    tip: String,
    alert: (String, String, String),
}

/// What's coming for a board's area, soonest first within each source.
fn event_rows(board: Board, releases: &[opentern_data::fred::Release]) -> Vec<EventRow> {
    let us = board == Board::Us;
    let mut out: Vec<EventRow> = crate::macro_events::upcoming(crate::alerts::now_ms(), 12)
        .into_iter()
        .filter(|(k, _)| k.id.starts_with("ECB:") != us)
        .take(4)
        .map(|(k, o)| EventRow {
            when: crate::macro_events::when_text(&o),
            what: crate::macro_events::label_text(k.id, k.label),
            tip: format!("{}\n{}", k.source, crate::macro_events::note_text(k.id)),
            alert: (k.id.to_string(), k.label.to_string(), k.source.to_string()),
        })
        .collect();
    if us {
        let today = opentern_data::history::today_utc(crate::alerts::now_ms());
        // The CPI and the jobs report are above, with their hour.
        let more = releases
            .iter()
            .filter(|r| r.date >= today && r.name != "Consumer Price Index" && r.name != "Employment Situation")
            .take(8);
        out.extend(more.map(|r| EventRow {
            when: day(&r.date),
            what: super::calendar_page::release_name(&r.name),
            tip: tr("FRED gives the date only, no hour.").to_string(),
            alert: (format!("FRED:{}", r.name), r.name.clone(), "FRED calendar".to_string()),
        }));
    }
    out
}

fn event_card(ui: &mut Ui, t: &Theme, r: Rect, rows: &[EventRow], ask: &mut Option<Ask>) {
    card(ui, t, r);
    ui.painter().text(
        pos2(r.left() + 14.0, r.top() + HEAD_H / 2.0 + 1.0),
        Align2::LEFT_CENTER,
        tr("Coming up"),
        theme::semibold(13.0),
        t.text,
    );
    for (i, e) in rows.iter().enumerate() {
        let line = Rect::from_min_size(
            pos2(r.left() + 1.0, r.top() + HEAD_H + i as f32 * ROW_H),
            vec2(r.width() - 2.0, ROW_H),
        );
        let resp = ui
            .interact(line, ui.id().with(("event", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            ui.painter().rect_filled(line, CornerRadius::ZERO, t.hover_wash());
        }
        let when = ui
            .painter()
            .text(
                pos2(line.right() - 13.0, line.center().y),
                Align2::RIGHT_CENTER,
                &e.when,
                theme::regular(12.0),
                t.text2,
            )
            .left();
        clipped(
            ui,
            pos2(line.left() + 13.0, line.center().y),
            Align2::LEFT_CENTER,
            &e.what,
            theme::regular(12.5),
            t.text2,
            when - line.left() - 26.0,
        );
        if resp.clicked() {
            let (a, b, c) = e.alert.clone();
            *ask = Some(Ask::Event(a, b, c));
        }
        resp.on_hover_text(format!("{}\n{}\n{}", e.what, e.tip, tr("Click for an alert")));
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
    fn numbers_read_as_people_write_them() {
        assert_eq!(written(Unit::Pct, -0.5), "\u{2212}0.50%");
        assert_eq!(written(Unit::Big("$", 1e6), 6_612_000.0), "$6.61T");
        assert_eq!(written(Unit::Big("€", 1e6), -480_000.0), "\u{2212}€480B");
        assert_eq!(written(Unit::Big("", 1e3), 150.0), "150K");
        assert_eq!(moved(Unit::Pct, 0.25), "+0.25");
        assert_eq!(moved(Unit::Pct, -0.001), "0");
        assert_eq!(moved(Unit::Big("", 1.0), -12_000.0), "\u{2212}12K");
    }

    /// Every macro series the app stores has a place on a board, once,
    /// and every row is a series that exists.
    #[test]
    fn the_boards_hold_every_macro_series_once() {
        let rows: Vec<&str> = Board::ALL
            .iter()
            .flat_map(|b| b.groups())
            .flat_map(|g| g.rows)
            .map(|r| r.id)
            .collect();
        let mut unique = rows.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), rows.len());
        for i in opentern_data::registry::macro_catalog() {
            assert!(rows.contains(&i.id.as_str()), "{} is on no board", i.id);
        }
        let dir = std::env::temp_dir().join(format!("opentern-boards-{}", std::process::id()));
        let mut h = History::open_at(&dir.join("history.db")).unwrap();
        h.register_catalog().unwrap();
        h.register_europe_catalog().unwrap();
        h.register_onchain_catalog().unwrap();
        h.register_defi_catalog().unwrap();
        h.register_eia_catalog().unwrap();
        h.register_fiscaldata_catalog().unwrap();
        h.register_imf_catalog().unwrap();
        h.register_cryptoquant_catalog().unwrap();
        h.register_nyfed_catalog().unwrap();
        h.register_cot_catalog().unwrap();
        h.register_bis_catalog().unwrap();
        h.register_deribit_catalog().unwrap();
        h.register_risk_catalog().unwrap();
        h.register_central_banks_catalog().unwrap();
        h.register_bls_catalog().unwrap();
        h.register_oecd_catalog().unwrap();
        h.register_world_bank_catalog().unwrap();
        h.register_fear_greed_catalog().unwrap();
        h.register_factors_catalog().unwrap();
        h.register_growthepie_catalog().unwrap();
        h.register_japan_catalog().unwrap();
        h.register_psd_catalog().unwrap();
        h.register_ofr_catalog().unwrap();
        for id in rows {
            assert!(
                !h.frequency(opentern_data::board::key(id)).is_empty(),
                "{id} is not a stored series"
            );
        }
        drop(h);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_board_lists_what_is_stored_and_a_click_opens_its_chart() {
        let mut d = Driver::new("macro-board");
        let mut h = History::open_at(&d.dir.join("history.db")).unwrap();
        h.register_catalog().unwrap();
        let today = jiff::Zoned::now().date().first_of_month();
        let obs: Vec<Observation> = (0..36)
            .rev()
            .map(|i| Observation {
                date: today.checked_sub(jiff::Span::new().months(i)).unwrap().to_string(),
                value: 4.0 + f64::from(36 - i) / 100.0,
                published: None,
            })
            .collect();
        h.store("UNRATE", &obs, 1).unwrap();
        drop(h);
        d.app.open_research(Page::Macro);
        d.wait(|a| a.research.loaded.as_ref().is_some_and(|l| !l.readings.is_empty()));
        let texts = d.texts();
        for want in ["Unemployment rate", "4.36%", "+0.01", "Coming up"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        assert!(!texts.iter().any(|x| x.contains("Payrolls")), "nothing stored, no row");
        // Search looks through every board.
        d.app.research.board = Board::Spain;
        d.app.research.filter = "unemployment".into();
        let at = d.text_rect("Unemployment rate").expect("found from another board");
        d.click(at.center());
        assert_eq!(d.app.chart.symbol.id, "FRED:UNRATE");
        assert!(!d.app.chart.tf.is_intraday());
        assert!(!d.app.overview_open());
    }

    #[test]
    fn without_freds_data_a_row_shows_the_bls_figure() {
        let mut d = Driver::new("macro-stand-in");
        let mut h = History::open_at(&d.dir.join("history.db")).unwrap();
        h.register_catalog().unwrap();
        h.register_bls_catalog().unwrap();
        let today = jiff::Zoned::now().date().first_of_month();
        let rate = |now: f64| -> Vec<Observation> {
            (0..30)
                .rev()
                .map(|i| Observation {
                    date: today.checked_sub(jiff::Span::new().months(i)).unwrap().to_string(),
                    value: if i == 0 { now } else { 3.0 },
                    published: None,
                })
                .collect()
        };
        h.store("BLS:UNEMPLOYMENT", &rate(4.13), 1).unwrap();
        h.store("BLS:PARTICIPATION", &rate(61.77), 1).unwrap();
        // FRED's own wins where it's there.
        h.store("CIVPART", &rate(62.55), 1).unwrap();
        drop(h);
        d.app.open_research(crate::research::Page::Macro);
        d.app.research.board = Board::Us;
        d.wait(|a| a.research.loaded.as_ref().is_some_and(|l| !l.readings.is_empty()));
        let texts = d.texts();
        assert!(texts.iter().any(|x| x == "62.55%"), "{texts:?}");
        assert!(!texts.iter().any(|x| x == "61.77%"), "{texts:?}");
        let at = d.text_rect("4.13%").unwrap();
        d.click(at.center());
        assert_eq!(d.app.chart.symbol.id, "BLS:UNEMPLOYMENT");
    }
}
