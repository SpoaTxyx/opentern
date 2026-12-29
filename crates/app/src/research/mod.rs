//! Research's pages: the market map (`overview.rs`), and beside it the
//! ones drawn from the local history database: the macro boards, the
//! yield curves and a company's accounts. Reading the database happens on
//! a background thread; the page draws the last thing read.

pub(crate) mod company_page;
mod curve_page;
mod macro_page;
pub mod recession;
pub mod specs;

use crate::app::App;
use crate::i18n::{nt, tr};
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Color32, Layout, Pos2, Rect, Stroke, Ui, pos2, vec2};
use opentern_data::board::{self, Reading};
use opentern_data::curves;
use opentern_data::history::{self, History};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The row of page tabs over every Research page.
pub const TABS_H: f32 = 44.0;
/// How often an open page asks whether the database has something new.
const CHECK: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// The heatmap and its charts.
    #[default]
    Map,
    Macro,
    Curve,
    Company,
}

impl Page {
    pub const ALL: [Page; 4] = [Page::Map, Page::Macro, Page::Curve, Page::Company];

    pub fn title(self) -> &'static str {
        match self {
            Page::Map => nt!("Market map"),
            Page::Macro => nt!("Macro"),
            Page::Curve => nt!("Yield curves"),
            Page::Company => nt!("Company"),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Page::Map => "map",
            Page::Macro => "macro",
            Page::Curve => "curve",
            Page::Company => "company",
        }
    }

    pub fn from_key(s: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|p| p.key() == s)
    }
}

/// Everything the pages show from the database, read in one go.
#[derive(Default)]
pub struct Loaded {
    stamp: (i64, i64),
    /// By chart symbol (`FRED:UNRATE`).
    pub readings: HashMap<&'static str, Reading>,
    /// Upcoming US release dates (FRED's calendar).
    pub releases: Vec<opentern_data::fred::Release>,
    pub curves: HashMap<curves::Kind, curves::Curve>,
}

#[derive(Default)]
pub struct Research {
    pub page: Page,
    pub board: specs::Board,
    /// Typed in the macro page's search.
    pub filter: String,
    pub curve: curve_page::CurveState,
    pub company: company_page::CompanyState,
    recessions: recession::Recessions,
    pub loaded: Option<Arc<Loaded>>,
    slot: Arc<Mutex<Option<Loaded>>>,
    reading: Arc<std::sync::atomic::AtomicBool>,
    checked: Option<Instant>,
}

impl Research {
    pub fn load(store: &opentern_core::Store) -> Research {
        let v: serde_json::Value = store
            .value("research")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Research {
            page: v["page"].as_str().and_then(Page::from_key).unwrap_or_default(),
            board: v["board"].as_str().and_then(specs::Board::from_key).unwrap_or_default(),
            ..Default::default()
        }
    }

    fn json(&self) -> String {
        serde_json::json!({ "page": self.page.key(), "board": self.board.key() }).to_string()
    }
}

/// Reads every board. `None` when nothing changed since `have`.
fn read(path: &std::path::Path, have: Option<(i64, i64)>) -> Option<Loaded> {
    let h = History::open_at(path).ok()?;
    let stamp = h.stamp();
    if have == Some(stamp) {
        return None;
    }
    let today = history::today_utc(opentern_data::provider_now_ms());
    let readings = specs::Board::ALL
        .into_iter()
        .flat_map(|b| b.groups())
        .flat_map(|g| g.rows)
        .filter_map(|r| Some((r.id, board::read(&h, r.id, r.view, &today)?)))
        .collect();
    Some(Loaded {
        stamp,
        readings,
        releases: h.upcoming_releases(&today, 8),
        curves: curves::Kind::ALL
            .into_iter()
            .map(|k| (k, curves::read(&h, k)))
            .filter(|(_, c)| !c.tenors.is_empty())
            .collect(),
    })
}

impl App {
    pub(crate) fn save_research(&mut self) {
        let _ = self.store.set_value("research", &self.research.json());
    }

    /// Opens a Research page.
    pub(crate) fn open_research(&mut self, page: Page) {
        self.research.page = page;
        self.save_research();
        self.set_mode(crate::shell::Mode::Research);
    }

    /// The history database: the app's own, or beside the workspace in
    /// headless runs, so a test never reads (or writes) the real one.
    pub(crate) fn history_path(&self) -> PathBuf {
        if std::env::var_os("OPENTERN_HEADLESS").is_some() {
            self.store.dir().join("history.db")
        } else {
            history::path()
        }
    }

    /// Takes what the background read left, and asks for another when a
    /// sync has stored something since.
    fn research_poll(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        if let Some(l) = self.research.slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
            self.research.loaded = Some(Arc::new(l));
        }
        let due = self.research.checked.is_none_or(|at| at.elapsed() >= CHECK);
        if due && !self.research.reading.swap(true, Ordering::AcqRel) {
            self.research.checked = Some(Instant::now());
            let (slot, reading) = (self.research.slot.clone(), self.research.reading.clone());
            let have = self.research.loaded.as_ref().map(|l| l.stamp);
            let (path, ctx) = (self.history_path(), ctx.clone());
            let spawned = std::thread::Builder::new().name("research-read".into()).spawn(move || {
                if let Some(l) = read(&path, have) {
                    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(l);
                }
                reading.store(false, Ordering::Release);
                ctx.request_repaint();
            });
            if spawned.is_err() {
                self.research.reading.store(false, Ordering::Release);
            }
        }
        ctx.request_repaint_after(CHECK);
    }

    /// The row of page tabs.
    fn research_tabs(&mut self, ui: &mut Ui, t: &Theme, head: Rect) {
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(head.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(head.intersect(ui.clip_rect()));
        let mut page = self.research.page;
        let tabs = Page::ALL.map(|p| (p, tr(p.title())));
        if tabs_or_menu(&mut c, t, "research-page", &mut page, &tabs, head.width() - 20.0) {
            self.research.page = page;
            self.save_research();
        }
    }

    /// Research mode's area: the page tabs, then the page.
    pub(crate) fn research_area(&mut self, ui: &mut Ui, t: &Theme) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, t.bg);
        let head = Rect::from_min_size(area.min, vec2(area.width(), TABS_H));
        self.research_tabs(ui, t, head);
        let body = Rect::from_min_max(pos2(area.left(), head.bottom()), area.max);
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        match self.research.page {
            Page::Map => self.research_page(&mut c, t),
            Page::Macro => {
                self.research_poll(ui.ctx());
                self.macro_page(&mut c, t);
            }
            Page::Curve => {
                self.research_poll(ui.ctx());
                self.curve_page(&mut c, t);
            }
            Page::Company => self.company_page(&mut c, t),
        }
        // Esc: out of Research (the map has its own way back out).
        if self.research.page != Page::Map
            && self.modal.is_none()
            && ui.ctx().memory(|m| m.focused().is_none())
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.set_overview(false);
        }
    }
}

/// Tabs in a row, or a menu of them where the row wouldn't fit `max_w`.
pub(crate) fn tabs_or_menu<V: PartialEq + Copy>(
    ui: &mut Ui,
    t: &Theme,
    id: &str,
    current: &mut V,
    options: &[(V, &str)],
    max_w: f32,
) -> bool {
    // As `segmented_within` lays them out at its tightest.
    let least: f32 = options
        .iter()
        .map(|(_, s)| w::widest(ui, theme::medium(12.5), [*s]) + 12.0)
        .sum();
    if least + 6.0 <= max_w {
        return w::segmented_within(ui, t, current, options, max_w);
    }
    let before = *current;
    let label = options.iter().find(|(v, _)| v == current).map_or("", |(_, s)| *s);
    w::combo(id).selected_text(label).width(170.0).show_ui(ui, |ui| {
        for (v, s) in options {
            w::option_value(ui, current, *v, *s);
        }
    });
    *current != before
}

/// A card's surface, as Home's.
pub(super) fn card(ui: &Ui, t: &Theme, r: Rect) {
    ui.painter().rect(
        r,
        egui::CornerRadius::same(10),
        t.card,
        Stroke::new(1.0, t.border),
        egui::StrokeKind::Inside,
    );
}

/// Text cut to `max_w`, painted; true when it had to be cut.
pub(super) fn clipped(
    ui: &Ui,
    at: Pos2,
    align: egui::Align2,
    text: &str,
    font: egui::FontId,
    col: Color32,
    max_w: f32,
) -> bool {
    let shown = crate::format::elide_to(ui.painter(), text, &font, max_w);
    let cut = shown != text;
    ui.painter().text(at, align, shown, font, col);
    cut
}

/// A quiet line in place of content that hasn't arrived.
pub(super) fn quiet(ui: &mut Ui, t: &Theme, text: &str) {
    ui.label(egui::RichText::new(text).font(theme::regular(12.5)).color(t.text3));
}
