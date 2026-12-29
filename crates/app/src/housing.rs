//! Real estate: house prices and rents by place, from the local
//! history database (`opentern_data::housing`). One table per
//! source, the whole country first; a row opens its chart.

use crate::app::App;
use crate::i18n::{nt, tr, trf};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align2, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_core::Symbol;
use opentern_data::history::History;
use opentern_data::housing::{self, Feed, Reading};
use std::cmp::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const TABS: [(Feed, &str); 5] = [
    (Feed::Regions, nt!("Spain · sale prices")),
    (Feed::Appraised, nt!("Spain · €/m²")),
    (Feed::Rent, nt!("Spain · rents")),
    (Feed::States, nt!("US states")),
    (Feed::Metros, nt!("US cities")),
];

const ROW: f32 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Col {
    Place,
    Value,
    Year,
    FiveYears,
}

/// What a read brings back: the feed, its rows, and why its last
/// download failed.
type Answer = (Feed, Vec<Reading>, Option<String>);

/// The page's state for this launch.
pub struct Housing {
    feed: Feed,
    sort: (Col, bool),
    find: String,
    rows: Vec<Reading>,
    /// Why the source's last download failed, if it did.
    error: Option<String>,
    /// Which feed `rows` are for, and when they were read.
    read: Option<(Feed, Instant)>,
    reading: Option<Receiver<Answer>>,
}

impl Default for Housing {
    fn default() -> Self {
        Housing {
            feed: Feed::Regions,
            sort: (Col::Year, true),
            find: String::new(),
            rows: Vec::new(),
            error: None,
            read: None,
            reading: None,
        }
    }
}

impl Housing {
    /// Reads the shown feed off the UI thread: on opening it, then now
    /// and then, since the download runs on its own.
    fn refresh(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.reading
            && let Ok((feed, rows, error)) = rx.try_recv()
        {
            self.reading = None;
            if feed == self.feed {
                (self.rows, self.error) = (rows, error);
                self.read = Some((feed, Instant::now()));
            }
        }
        let every = Duration::from_secs(if self.rows.is_empty() { 5 } else { 60 });
        let due = self
            .read
            .is_none_or(|(feed, at)| feed != self.feed || at.elapsed() >= every);
        if due && self.reading.is_none() {
            let (tx, rx) = channel();
            let (feed, ctx) = (self.feed, ctx.clone());
            let spawned = std::thread::Builder::new().name("housing-read".into()).spawn(move || {
                let (rows, error) = match History::open() {
                    Ok(h) => (housing::readings(&h, feed), h.sync_status(feed.source_id()).1),
                    Err(e) => (Vec::new(), Some(e.to_string())),
                };
                let _ = tx.send((feed, rows, error));
                ctx.request_repaint();
            });
            self.reading = spawned.is_ok().then_some(rx);
        }
        ctx.request_repaint_after(every);
    }

    fn sort_by(&mut self, col: Col) {
        // Names start at A, figures at the highest.
        let down = if self.sort.0 == col {
            !self.sort.1
        } else {
            col != Col::Place
        };
        self.sort = (col, down);
    }

    /// The rows to show, in order.
    fn shown(&self) -> Vec<&Reading> {
        let find = plain(self.find.trim());
        let mut rows: Vec<&Reading> = self
            .rows
            .iter()
            .filter(|r| find.is_empty() || plain(tr(&r.place)).contains(&find) || plain(&r.place).contains(&find))
            .collect();
        rows.sort_by(|a, b| order(a, b, self.sort));
        rows
    }
}

/// The country first, then by the column; a missing figure goes last
/// whichever way the column runs.
fn order(a: &Reading, b: &Reading, (col, down): (Col, bool)) -> Ordering {
    let by = |x: Option<f64>, y: Option<f64>| match (x, y) {
        (Some(x), Some(y)) if down => y.total_cmp(&x),
        (Some(x), Some(y)) => x.total_cmp(&y),
        (x, y) => y.is_some().cmp(&x.is_some()),
    };
    let names = plain(&a.place).cmp(&plain(&b.place));
    let col = match col {
        Col::Place if down => names.reverse(),
        Col::Place => names,
        Col::Value => by(Some(a.value), Some(b.value)),
        Col::Year => by(a.year, b.year),
        Col::FiveYears => by(a.five_years, b.five_years),
    };
    b.national.cmp(&a.national).then(col).then(names)
}

/// Lower case without Spanish accents, for finding and sorting names.
pub(crate) fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' => 'a',
            'é' | 'è' => 'e',
            'í' => 'i',
            'ó' | 'ò' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

pub(crate) fn percent(v: Option<f64>) -> String {
    v.map_or("—".into(), crate::format::signed_pct)
}

fn value(feed: Feed, v: f64) -> String {
    match feed {
        Feed::Appraised => format!("{} €", crate::format::grouped(v, 0)),
        _ => crate::format::grouped(v, 1),
    }
}

impl App {
    /// The Real estate page has the screen (its door is in use, and no
    /// chart opened from it or Settings took over).
    pub(crate) fn housing_open(&self) -> bool {
        self.home.is_real_estate() && self.mode() == crate::shell::Mode::Research && self.settings.is_none()
    }

    /// For screenshots: `OPENTERN_STILL=housing[:<tab number>]`.
    pub(crate) fn housing_still(&mut self, tab: &str) {
        if let Some(opt) = crate::home::options(crate::home::Block::Markets)
            .iter()
            .find(|o| o.id == "real-estate")
        {
            self.open_home_option(crate::home::Block::Markets, opt);
        }
        if let Some((feed, _)) = tab.parse::<usize>().ok().and_then(|i| TABS.get(i)) {
            self.housing.feed = *feed;
        }
    }

    pub(crate) fn housing_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.housing.refresh(ui.ctx());
        let area = ui.max_rect().shrink2(vec2(28.0, 20.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.set_clip_rect(area.intersect(ui.clip_rect()));
        let ui = &mut child;
        ui.label(
            egui::RichText::new(tr("Real estate"))
                .font(theme::semibold(24.0))
                .color(t.text),
        );
        ui.add_space(10.0);
        let tabs = TABS.map(|(feed, name)| (feed, tr(name)));
        if w::segmented_within(ui, t, &mut self.housing.feed, &tabs, area.width()) {
            self.housing.rows.clear();
            self.housing.error = None;
            self.housing.refresh(ui.ctx());
        }
        ui.add_space(12.0);
        let feed = self.housing.feed;
        if self.housing.rows.is_empty() {
            ui.add_space(40.0);
            match &self.housing.error {
                Some(e) => {
                    w::empty_state(ui, t, ph::WARNING, tr("The last download failed"));
                    ui.vertical_centered(|ui| ui.label(egui::RichText::new(e).color(t.text2).size(12.5)));
                }
                None => w::empty_state(ui, t, ph::BARN, tr("Waiting for the first download")),
            }
            return;
        }
        highlights(ui, t, &self.housing.rows);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            w::search_field(ui, t, &mut self.housing.find, tr("Find a place"), 220.0);
            ui.add_space(8.0);
            let newest = self.housing.rows.iter().map(|r| r.date.as_str()).max().unwrap_or("");
            ui.label(
                egui::RichText::new(format!(
                    "{} · {} · {}",
                    housing::period(feed, newest),
                    feed.source(),
                    tr(kind(feed))
                ))
                .color(t.text2)
                .size(12.0),
            )
            .on_hover_text(feed.licence());
        });
        ui.add_space(8.0);

        let width = ui.available_width();
        // Right edges of the figures; the line takes what's left.
        let cols = [
            (Col::Value, width * 0.50),
            (Col::Year, width * 0.64),
            (Col::FiveYears, width * 0.78),
        ];
        let (head, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
        let sort = self.housing.sort;
        let title = |col| match col {
            Col::Place => tr("Place"),
            Col::Value if feed == Feed::Appraised => "€/m²",
            Col::Value => tr("Index"),
            Col::Year => tr("1 year"),
            Col::FiveYears => tr("5 years"),
        };
        let mut picked = None;
        for (col, x) in std::iter::once((Col::Place, 10.0)).chain(cols) {
            let on = sort.0 == col;
            let arrow = if !on {
                ""
            } else if sort.1 {
                " ↓"
            } else {
                " ↑"
            };
            let left = col == Col::Place;
            let rect = Rect::from_min_max(
                pos2(head.left() + if left { 0.0 } else { x - width * 0.13 }, head.top()),
                pos2(head.left() + if left { width * 0.3 } else { x + 4.0 }, head.bottom()),
            );
            let resp = ui
                .interact(rect, ui.id().with(("housing-head", col as u8)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            ui.painter().text(
                pos2(head.left() + x, head.center().y),
                if left {
                    Align2::LEFT_CENTER
                } else {
                    Align2::RIGHT_CENTER
                },
                format!("{}{arrow}", title(col)),
                theme::medium(12.0),
                if on || resp.hovered() { t.text } else { t.text3 },
            );
            if resp.clicked() {
                picked = Some(col);
            }
        }
        ui.painter().text(
            pos2(head.right() - 10.0, head.center().y),
            Align2::RIGHT_CENTER,
            tr("Last 10 years"),
            theme::medium(12.0),
            t.text3,
        );
        if let Some(col) = picked {
            self.housing.sort_by(col);
        }
        w::hdivider(ui, t, width);

        let mut open = None;
        let shown = self.housing.shown();
        if shown.is_empty() {
            w::empty_state(ui, t, ph::MAGNIFYING_GLASS, tr("No place by that name"));
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt(("housing", feed.url()))
            .auto_shrink([false; 2])
            .show_rows(ui, ROW, shown.len(), |ui, range| {
                for r in &shown[range] {
                    let (rect, resp) = ui.allocate_exact_size(vec2(width, ROW), Sense::click());
                    let p = ui.painter();
                    if resp.hovered() {
                        p.rect_filled(rect, CornerRadius::same(6), t.hover_wash());
                    }
                    let y = rect.center().y;
                    let place = p.with_clip_rect(
                        Rect::from_min_max(rect.min, pos2(rect.left() + width * 0.38, rect.bottom()))
                            .intersect(p.clip_rect()),
                    );
                    place.text(
                        pos2(rect.left() + 10.0, y),
                        Align2::LEFT_CENTER,
                        name(r),
                        if r.national {
                            theme::semibold(13.0)
                        } else {
                            theme::regular(13.0)
                        },
                        t.text,
                    );
                    for (col, x) in cols {
                        let (text, color) = match col {
                            Col::Year => (percent(r.year), change_color(t, r.year)),
                            Col::FiveYears => (percent(r.five_years), change_color(t, r.five_years)),
                            _ => (value(feed, r.value), t.text),
                        };
                        p.text(
                            pos2(rect.left() + x, y),
                            Align2::RIGHT_CENTER,
                            text,
                            theme::regular(13.0),
                            color,
                        );
                    }
                    let line = Rect::from_min_max(
                        pos2(rect.left() + width * 0.82, rect.top() + 6.0),
                        pos2(rect.right() - 10.0, rect.bottom() - 6.0),
                    );
                    sparkline(p, line, &r.recent, t.text2);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open = Some((r.id.clone(), name(r).to_string()));
                    }
                }
            });
        if let Some((id, place)) = open {
            self.open_symbol(Symbol {
                description: housing::series(&id).map_or(place, |s| s.name.clone()),
                kind: opentern_core::AssetKind::Index,
                timezone: "UTC".into(),
                ..Symbol::bare(&id)
            });
            // Quarterly and yearly figures have no hourly bars.
            if let Some(tf) = opentern_core::Timeframe::parse("1M") {
                self.set_interval(tf);
            }
        }
    }
}

/// What the feed's figures are, in a few words.
fn kind(feed: Feed) -> &'static str {
    match feed {
        Feed::Regions => nt!("Sale price index, quarterly"),
        Feed::Appraised => nt!("Appraised value, not sale prices, quarterly"),
        Feed::Rent => nt!("Rent index, yearly"),
        Feed::States | Feed::Metros => nt!("Sale price index, seasonally adjusted, quarterly"),
    }
}

/// The country is translated; its places keep their own names.
fn name(r: &Reading) -> &str {
    if r.national { tr(nt!("Spain")) } else { &r.place }
}

pub(crate) fn change_color(t: &Theme, v: Option<f64>) -> egui::Color32 {
    match v {
        Some(v) if v > 0.0 => t.up(),
        Some(v) if v < 0.0 => t.down(),
        _ => t.text2,
    }
}

/// The year in three figures: the country (or how many places rose),
/// and the places that rose most and least.
fn highlights(ui: &mut Ui, t: &Theme, rows: &[Reading]) {
    let places: Vec<(&Reading, f64)> = rows
        .iter()
        .filter(|r| !r.national)
        .filter_map(|r| Some((r, r.year?)))
        .collect();
    let most = places.iter().max_by(|a, b| a.1.total_cmp(&b.1));
    let least = places.iter().min_by(|a, b| a.1.total_cmp(&b.1));
    let (Some(most), Some(least)) = (most, least) else {
        return;
    };
    let country = rows.iter().find(|r| r.national);
    let first = match country.and_then(|r| Some((r, r.year?))) {
        Some((r, year)) => (
            tr("Whole country, 1 year"),
            percent(Some(year)),
            name(r).to_string(),
            Some(year),
        ),
        None => {
            let up = places.iter().filter(|(_, y)| *y > 0.0).count();
            (
                tr("Places rising, 1 year"),
                trf!("{up} of {total}", up = up, total = places.len()),
                String::new(),
                None,
            )
        }
    };
    let cards = [
        first,
        (
            tr("Strongest, 1 year"),
            percent(Some(most.1)),
            most.0.place.clone(),
            Some(most.1),
        ),
        (
            tr("Weakest, 1 year"),
            percent(Some(least.1)),
            least.0.place.clone(),
            Some(least.1),
        ),
    ];
    let gap = 12.0;
    let width = (ui.available_width() - gap * 2.0) / 3.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (title, figure, place, change) in cards {
            let color = if change.is_some() {
                change_color(t, change)
            } else {
                t.text
            };
            figure_card(ui, t, width, (title, &figure, &place), color);
        }
    });
}

/// A figure worth a card: what it is, the figure, and whose it is.
pub(crate) fn figure_card(
    ui: &mut Ui,
    t: &Theme,
    width: f32,
    (title, figure, note): (&str, &str, &str),
    color: egui::Color32,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 74.0), Sense::hover());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, CornerRadius::same(10), t.card);
    let at = |y: f32| pos2(rect.left() + 14.0, rect.top() + y);
    p.text(at(12.0), Align2::LEFT_TOP, title, theme::regular(11.5), t.text2);
    p.text(at(27.0), Align2::LEFT_TOP, figure, theme::semibold(18.0), color);
    p.text(at(51.0), Align2::LEFT_TOP, note, theme::regular(12.0), t.text);
}

fn sparkline(p: &egui::Painter, rect: Rect, values: &[f64], color: egui::Color32) {
    let (lo, hi) = values
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    if values.len() < 2 || hi <= lo {
        return;
    }
    let points = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            pos2(
                rect.left() + rect.width() * i as f32 / (values.len() - 1) as f32,
                rect.bottom() - rect.height() * ((v - lo) / (hi - lo)) as f32,
            )
        })
        .collect();
    p.add(egui::Shape::line(points, Stroke::new(1.3, color)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(place: &str, national: bool, year: Option<f64>) -> Reading {
        Reading {
            id: place.into(),
            place: place.into(),
            national,
            date: "2026-07-01".into(),
            value: 100.0,
            year,
            five_years: None,
            recent: Vec::new(),
        }
    }

    #[test]
    fn the_country_stays_first_and_missing_figures_last() {
        let mut page = Housing {
            rows: vec![
                row("Ávila", false, Some(3.0)),
                row("Zamora", false, None),
                row("Spain", true, Some(5.0)),
                row("Málaga", false, Some(12.0)),
            ],
            ..Default::default()
        };
        let names = |p: &Housing| p.shown().iter().map(|r| r.place.clone()).collect::<Vec<_>>();
        assert_eq!(names(&page), ["Spain", "Málaga", "Ávila", "Zamora"]);
        page.sort_by(Col::Year);
        assert_eq!(names(&page), ["Spain", "Ávila", "Málaga", "Zamora"]);
        page.sort_by(Col::Place);
        assert_eq!(names(&page), ["Spain", "Ávila", "Málaga", "Zamora"]);
        page.find = "malaga".into();
        assert_eq!(names(&page), ["Málaga"], "found without the accent");
    }

    #[test]
    fn a_picked_place_shows_its_chart_and_the_door_comes_back() {
        let mut d = crate::drive::Driver::new("housing-pick");
        d.app.housing_still("");
        assert!(d.app.housing_open());
        d.app.open_symbol(Symbol::bare("FHFA:CA"));
        assert!(!d.app.housing_open(), "the chart has the screen");
        assert_eq!(d.app.chart.symbol.id, "FHFA:CA");
        d.app.housing_still("");
        assert!(d.app.housing_open());
    }
}
