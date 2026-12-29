//! Research's pages: what matters at a glance, the world and a market's
//! tables (`front.rs`), its charts and map (`overview.rs`), and the ones
//! drawn from the local history database: the macro boards, the yield
//! curves and a company's accounts. Reading the database happens on
//! a background thread; the page draws the last thing read.

mod after_page;
mod calendar_page;
pub(crate) mod company_page;
mod compare;
mod curve_page;
pub(crate) mod filings_page;
mod macro_page;
pub(crate) use macro_page::{day, moved, written};
pub(crate) mod news;
mod options_page;
mod panel_page;
pub(crate) mod portfolio;
pub mod recession;
pub(crate) mod relate_page;
mod rounds;
pub mod specs;

use crate::app::App;
use crate::changes::Seen;
use crate::i18n::nt;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Color32, Pos2, Rect, Stroke, Ui};
use opentern_data::board::{self, Reading};
use opentern_data::curves;
use opentern_data::history::{self, History};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often an open page asks whether the database has something new.
const CHECK: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// What matters at a glance (`front.rs`): Research opens here.
    #[default]
    Front,
    World,
    /// Sectors and stocks as a table.
    Table,
    Charts,
    /// The heatmap.
    Map,
    Macro,
    Curve,
    Company,
    /// What's about to be published, and what just was.
    Calendar,
    /// The person's own holdings.
    Portfolio,
    /// Bitcoin's and Ether's options.
    Options,
    /// Two series against each other.
    Relate,
    /// Money raised privately, from Form D (`rounds.rs`).
    Rounds,
    /// Headlines from the Fed, the ECB and the CNMV.
    News,
}

impl Page {
    /// In the order of the second row, the everyday ones first: a narrow
    /// window keeps the first and puts the rest under "More".
    pub const ALL: [Page; 14] = [
        Page::Front,
        Page::World,
        Page::Table,
        Page::Map,
        Page::Macro,
        Page::Calendar,
        Page::News,
        Page::Company,
        Page::Portfolio,
        Page::Charts,
        Page::Curve,
        Page::Options,
        Page::Relate,
        Page::Rounds,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::Front => nt!("Summary"),
            Page::World => nt!("World"),
            Page::Table => nt!("Sectors"),
            Page::Charts => nt!("Performance"),
            Page::Map => nt!("Heatmap"),
            Page::Macro => nt!("Macro"),
            Page::Curve => nt!("Yield curves"),
            Page::Company => nt!("Company"),
            Page::Calendar => nt!("Calendar"),
            Page::Portfolio => nt!("Portfolio"),
            Page::Options => nt!("Crypto options"),
            Page::Relate => nt!("Relationships"),
            Page::Rounds => nt!("Private rounds"),
            Page::News => nt!("News"),
        }
    }
}

/// Everything the pages show from the database, read in one go.
#[derive(Default)]
pub struct Loaded {
    pub(crate) stamp: (i64, i64),
    /// By chart symbol (`FRED:UNRATE`).
    pub readings: HashMap<&'static str, Reading>,
    /// Upcoming US release dates (FRED's calendar).
    /// FRED's calendar for the releases the app follows, the last weeks'
    /// included, oldest first.
    pub releases: Vec<opentern_data::fred::Release>,
    /// When each series on a board was last downloaded (ms).
    pub updated: HashMap<&'static str, i64>,
    pub curves: HashMap<curves::Kind, curves::Curve>,
    /// The rows read from another source than their own, and which: a
    /// FRED series without FRED's data (`board::stand_in`).
    pub stand_ins: HashMap<&'static str, &'static str>,
}

impl Loaded {
    /// The stored series a row's figures came from.
    pub fn symbol(&self, row: &'static str) -> &'static str {
        self.stand_ins.get(row).copied().unwrap_or(row)
    }

    /// A chart symbol moved to the source its row is read from
    /// (`FRED:CPIAUCSL.YOY` to `BLS:CPI.YOY`), if it is another.
    fn own_symbol(&self, symbol: &str) -> Option<String> {
        let (base, rest) = symbol.split_once('.').unwrap_or((symbol, ""));
        let own = self.stand_ins.get(base)?;
        Some(if rest.is_empty() {
            own.to_string()
        } else {
            format!("{own}.{rest}")
        })
    }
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
    pub news: news::News,
    pub rounds: rounds::Rounds,
    pub portfolio: portfolio::Portfolio,
    pub options: options_page::Options,
    pub relate: relate_page::Relate,
    pub after: after_page::After,
    pub panels: panel_page::Panels,
    pub loaded: Option<Arc<Loaded>>,
    /// The newest reading seen of each series.
    pub seen: Seen,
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
            board: v["board"].as_str().and_then(specs::Board::from_key).unwrap_or_default(),
            seen: Seen::from_json(store.value(Seen::KEY).as_deref()),
            ..Default::default()
        }
    }

    fn json(&self) -> String {
        serde_json::json!({ "board": self.board.key() }).to_string()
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
    let mut stand_ins = HashMap::new();
    let readings = specs::Board::ALL
        .into_iter()
        .flat_map(|b| b.groups())
        .flat_map(|g| g.rows)
        .filter_map(|r| {
            let own = board::read(&h, r.id, r.view, &today);
            let reading = own.or_else(|| {
                let other = board::stand_in(r.id)?;
                let reading = board::read(&h, other, r.view, &today)?;
                stand_ins.insert(r.id, other);
                Some(reading)
            })?;
            Some((r.id, reading))
        })
        .collect();
    let updated = specs::Board::ALL
        .into_iter()
        .flat_map(|b| b.groups())
        .flat_map(|g| g.rows)
        .map(|r| {
            let from = stand_ins.get(r.id).copied().unwrap_or(r.id);
            (r.id, h.updated_at(board::key(from)))
        })
        .collect();
    Some(Loaded {
        stamp,
        readings,
        releases: h
            .upcoming_releases(&history::add_days(&today, -calendar_page::BACK_DAYS), 10_000)
            .into_iter()
            .filter(|r| calendar_page::followed(&r.name))
            .collect(),
        updated,
        curves: curves::Kind::ALL
            .into_iter()
            .map(|k| (k, curves::read(&h, k)))
            .filter(|(_, c)| !c.tenors.is_empty())
            .collect(),
        stand_ins,
    })
}

impl App {
    pub(crate) fn save_research(&mut self) {
        let _ = self.store.set_value("research", &self.research.json());
    }

    /// Opens a Research page.
    pub(crate) fn open_research(&mut self, page: Page) {
        self.research.page = page;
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
    pub(crate) fn research_poll(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        if let Some(l) = self.research.slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
            // Which series have a reading that wasn't there last time, for
            // the summary's "What has changed".
            let seen = &mut self.research.seen;
            let read = l.readings.iter().map(|(id, r)| (*id, r.date.as_str()));
            if seen.note(read, opentern_data::provider_now_ms()) {
                let _ = self.store.set_value(Seen::KEY, &seen.json());
            }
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

    /// Research mode's area: the page picked in the window's second row
    /// (`shell.rs`).
    pub(crate) fn research_area(&mut self, ui: &mut Ui, t: &Theme) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, t.bg);
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area));
        c.set_clip_rect(area.intersect(ui.clip_rect()));
        match self.research.page {
            Page::Front => self.front_page(&mut c, t),
            Page::World => self.world_page(&mut c, t),
            Page::Table => self.table_page(&mut c, t),
            Page::Charts | Page::Map => self.research_page(&mut c, t),
            Page::Macro => {
                self.research_poll(ui.ctx());
                self.macro_page(&mut c, t);
            }
            Page::Curve => {
                self.research_poll(ui.ctx());
                self.curve_page(&mut c, t);
            }
            Page::Company => self.company_page(&mut c, t),
            Page::Calendar => {
                self.research_poll(ui.ctx());
                self.calendar_page(&mut c, t);
            }
            Page::Portfolio => self.portfolio_page(&mut c, t),
            Page::Options => self.options_page(&mut c, t),
            Page::Relate => self.relate_page(&mut c, t),
            Page::Rounds => self.rounds_page(&mut c, t),
            Page::News => self.news_page(&mut c, t),
        }
        self.research_escape(&c);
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

/// A figure: its name, its value and colour, and what it means ("" for
/// none).
pub(super) type Figure = (&'static str, String, Color32, &'static str);

/// Four or eight figures in a card, in one row or two; returns where it
/// ends.
pub(super) fn figures(ui: &mut Ui, t: &Theme, at: Pos2, width: f32, figures: &[Figure]) -> f32 {
    use crate::i18n::tr;
    use egui::{Align2, Sense, pos2, vec2};
    let cols = if width > 1200.0 { figures.len() } else { 4 };
    let r = Rect::from_min_size(at, vec2(width, 58.0 * figures.len().div_ceil(cols) as f32));
    card(ui, t, r);
    let w1 = r.width() / cols as f32;
    for (i, (label, value, col, tip)) in figures.iter().enumerate() {
        let at = Rect::from_min_size(
            pos2(r.left() + (i % cols) as f32 * w1, r.top() + (i / cols) as f32 * 56.0),
            vec2(w1, 58.0),
        );
        let resp = ui.interact(at, ui.id().with(("figure", i)), Sense::hover());
        let line = |ui: &Ui, dy: f32, s: &str, font, col| {
            let at = pos2(at.left() + 14.0, at.top() + dy);
            clipped(ui, at, Align2::LEFT_CENTER, s, font, col, w1 - 18.0)
        };
        let cut = line(ui, 18.0, label, theme::regular(11.5), t.text3);
        let cut = line(ui, 39.0, value, theme::semibold(14.0), *col) || cut;
        let mut tips = Vec::new();
        if cut {
            tips.push(format!("{label}: {value}"));
        }
        if !tip.is_empty() {
            tips.push(tr(tip).to_string());
        }
        if !tips.is_empty() {
            resp.on_hover_text(tips.join("\n"));
        }
    }
    r.bottom()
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
