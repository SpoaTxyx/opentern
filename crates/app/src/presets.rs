//! Screen presets: a named screen arrangement, applied with one click.
//!
//! A preset is a thin layer over what already exists, not a new layout
//! system: it keeps the row of workspaces (`workspaces::Rows`, so named
//! layouts are referenced and reflect later edits, and an Untitled
//! workspace keeps its charts inline as it does in the row), the window
//! arrangement (`shell::Arrangement`: mode, side panel, bottom panel and
//! their sizes), for Research which market board was showing, and where
//! the main window itself stood (position, size, maximized), so "laptop
//! only" and "with monitor" can each put the window on their screen.
//! A place that is no longer on any screen (the monitor unplugged) is
//! moved back onto a screen that is there, never left out of reach.
//! Everything lives in this computer's settings under `KEY`; nothing
//! leaves the PC and no source is involved.
//!
//! Two presets ship built in, made only of screens and symbols the app
//! already has: "Laptop only" (Bitcoin and Ethereum beside the Coin
//! Metrics MVRV series, watchlist at the side) and "With monitor" (the
//! main charts in this window, an index chart in its own window for the
//! other screen, and the order-flow panel at the side). They are seeded
//! once, into the same list as the user's own, so they can be updated,
//! renamed or deleted like any other preset and never come back.

use crate::app::App;
use crate::chart::{Chart, StudyLook};
use crate::home::View;
use crate::i18n::{tr, trf};
use crate::icons::ph;
use crate::multi::{Grid, LayoutState, WindowState};
use crate::shell::{Arrangement, Mode, Widget};
use crate::theme::{self, Theme};
use crate::widgets as w;
use crate::workspaces::{Row, Rows, UNTITLED};
use egui::{CornerRadius, Stroke, Ui, vec2};
use serde::{Deserialize, Serialize};

/// Settings key: the saved presets (`Presets`).
pub const KEY: &str = "screen_presets";

/// One saved screen.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preset {
    /// Stable across renames, so the active mark follows the preset.
    pub id: u64,
    pub name: String,
    /// One of the two that ship with the app (seeded once, then the
    /// user's to change or delete).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub built_in: bool,
    /// The workspaces as they were: layout ids (by reference, so a
    /// layout edited later shows its edits) or Untitled charts inline.
    pub rows: Rows,
    /// Mode, panels and their sizes.
    pub arrangement: Arrangement,
    /// Research's market board (`Market::key`), when it matters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market: Option<String>,
    /// Where the main window stood. None in presets saved before this
    /// existed (and in the built-ins until the user updates them):
    /// applying those leaves the window where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_window: Option<MainWindow>,
}

/// The main window's place, as a preset remembers it: its normal
/// position and size (outer x/y, inner w/h, in points, as chart
/// windows keep theirs) and whether it was maximized. The rect is
/// None when only "maximized" is known (the app started maximized, so
/// its normal place was never seen).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MainWindow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maximized: bool,
}

/// The smallest the main window goes (its builder's minimum).
const MIN_W: f32 = 1000.0;
const MIN_H: f32 = 640.0;

/// Where a remembered window may actually go: `screens` are the work
/// areas present now (x, y, w, h, in points, primary first) and
/// `monitor` the current monitor's size when the screens themselves
/// are not known (egui only reports that much; on Windows the work
/// areas are enumerated for real). A rect that still reaches a screen
/// — enough of it to grab, its top edge on a screen — stays; one
/// that reaches none (its monitor is gone) is centred on the first
/// screen. Sizes are kept possible: at least the window's minimum,
/// at most a screen. With no screens known the position is kept and
/// only the size is made possible, so a place is never invented.
fn visible_place(window: MainWindow, screens: &[[f32; 4]], monitor: Option<[f32; 2]>) -> MainWindow {
    let Some([x, y, w, h]) = window.rect else {
        return window;
    };
    if ![x, y, w, h].iter().all(|v| v.is_finite()) {
        return MainWindow {
            rect: None,
            maximized: window.maximized,
        };
    }
    let cap = |i: usize| {
        let known = screens
            .iter()
            .map(|s| s[i])
            .fold(monitor.map_or(0.0, |m| m[i - 2]), f32::max);
        if known > 0.0 { known } else { f32::INFINITY }
    };
    let (cap_w, cap_h) = (cap(2), cap(3));
    let w = w.clamp(MIN_W.min(cap_w), cap_w.max(1.0));
    let h = h.clamp(MIN_H.min(cap_h), cap_h.max(1.0));
    if screens.is_empty() {
        return MainWindow {
            rect: Some([x, y, w, h]),
            maximized: window.maximized,
        };
    }
    // Reachable: on some screen, at least a grabbable strip of the
    // window shows and its top edge is on that screen (not above it,
    // where the title bar could never be reached).
    let reachable = screens.iter().any(|s| {
        let overlap_w = (x + w).min(s[0] + s[2]) - x.max(s[0]);
        overlap_w >= 200.0_f32.min(w) && y >= s[1] - 1.0 && y < s[1] + s[3] - 40.0
    });
    if reachable {
        return MainWindow {
            rect: Some([x, y, w, h]),
            maximized: window.maximized,
        };
    }
    let s = screens[0];
    MainWindow {
        rect: Some([
            s[0] + ((s[2] - w) / 2.0).max(0.0),
            s[1] + ((s[3] - h) / 2.0).max(0.0),
            w,
            h,
        ]),
        maximized: window.maximized,
    }
}

/// Every preset, as saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Presets {
    pub version: u32,
    /// The next id to hand out; never reused, even after a delete.
    pub next_id: u64,
    pub list: Vec<Preset>,
    /// The preset last applied, if it still exists.
    pub active: Option<u64>,
    /// The built-ins have been seeded (so deleting them is final).
    pub seeded: bool,
}

impl Default for Presets {
    fn default() -> Self {
        Presets {
            version: 1,
            next_id: 1,
            list: Vec::new(),
            active: None,
            seeded: false,
        }
    }
}

impl Presets {
    /// Reads the saved presets. Anything unreadable (an old build's
    /// shape, a hand-edited value) reads as none: presets must never
    /// keep the app from opening, and the built-ins seed again.
    pub fn parse(json: &str) -> Option<Presets> {
        serde_json::from_str(json).ok()
    }

    fn fresh_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }

    fn find(&self, id: u64) -> Option<&Preset> {
        self.list.iter().find(|p| p.id == id)
    }

    fn find_mut(&mut self, id: u64) -> Option<&mut Preset> {
        self.list.iter_mut().find(|p| p.id == id)
    }

    /// Adds a preset, unless the name is blank. Names need not be
    /// unique: the id is the identity, as with layouts.
    fn add(&mut self, mut preset: Preset) -> Option<u64> {
        preset.name = preset.name.trim().to_string();
        if preset.name.is_empty() {
            return None;
        }
        preset.id = self.fresh_id();
        let id = preset.id;
        self.list.push(preset);
        Some(id)
    }

    fn rename(&mut self, id: u64, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        match self.find_mut(id) {
            Some(p) => {
                p.name = name.to_string();
                true
            }
            None => false,
        }
    }

    fn remove(&mut self, id: u64) -> bool {
        let before = self.list.len();
        self.list.retain(|p| p.id != id);
        if self.active == Some(id) {
            self.active = None;
        }
        self.list.len() != before
    }
}

/// The presets page's passing state: the name being typed for a new
/// preset, and the one being renamed.
#[derive(Default)]
pub struct PresetsUi {
    new_name: String,
    renaming: Option<(u64, String)>,
    /// Where the main window stands now, kept up to date while the top
    /// bar draws: what saving or updating a preset captures. Its
    /// normal place is kept while maximized, minimized or fullscreen,
    /// as chart windows keep theirs (`windows::kept`).
    window: Option<MainWindow>,
}

impl PresetsUi {
    fn note_window(&mut self, info: &egui::ViewportInfo) {
        let aside = info.minimized.unwrap_or(false) || info.fullscreen.unwrap_or(false);
        if aside {
            return;
        }
        let maximized = info.maximized.unwrap_or(false);
        if maximized {
            self.window = Some(MainWindow {
                rect: self.window.and_then(|w| w.rect),
                maximized: true,
            });
            return;
        }
        if let Some(r) = info.outer_rect {
            let inner = info.inner_rect.unwrap_or(r);
            self.window = Some(MainWindow {
                rect: Some([r.left(), r.top(), inner.width(), inner.height()]),
                maximized: false,
            });
        }
    }
}

/// A chart of the built-in presets: an existing symbol, in the app's
/// current chart look, with volume on price charts as a fresh chart has.
fn built_in_chart(
    template: &crate::chart::ChartState,
    symbol: opentern_core::Symbol,
    tf: &str,
    volume: bool,
) -> crate::chart::ChartState {
    let mut c = Chart::new(0, symbol, opentern_core::Timeframe::parse(tf).expect("valid timeframe"));
    c.style = template.style.clone();
    c.ext = template.ext;
    c.apply_timezone();
    if volume && let Some(v) = opentern_series::builtins::by_id("volume") {
        c.add_study(v, &v.default_inputs(), StudyLook::defaults(v), None);
    }
    c.state()
}

fn starter(ticker: &str) -> opentern_core::Symbol {
    opentern_core::starter_watchlist()
        .into_iter()
        .find(|s| s.ticker() == ticker)
        .unwrap_or_else(|| opentern_core::Symbol::bare(ticker))
}

fn one_workspace(name: &str, state: LayoutState) -> Rows {
    Rows {
        current: 0,
        list: vec![Row {
            name: Some(name.to_string()),
            layout: UNTITLED,
            state: Some(state),
        }],
    }
}

/// The two presets that ship with the app, built only from screens and
/// symbols that already exist. Their names are taken in the language in
/// force when they seed; after that they are the user's own names.
fn built_ins(template: &crate::chart::ChartState) -> Vec<Preset> {
    let laptop_name = tr("Laptop only").to_string();
    let monitor_name = tr("With monitor").to_string();

    // Laptop only: crypto on one screen — Bitcoin large, Ethereum and
    // the on-chain MVRV series beside it, watchlist at the side.
    let mut mvrv = opentern_core::Symbol::bare("CM:BTC_MVRV");
    mvrv.description = "Bitcoin MVRV ratio (Coin Metrics)".into();
    let laptop = Preset {
        id: 0,
        name: laptop_name.clone(),
        built_in: true,
        rows: one_workspace(
            &laptop_name,
            LayoutState {
                version: 2,
                grid: Grid::BigLeftTwo,
                sync: Default::default(),
                active: 0,
                cells: None,
                charts: vec![
                    built_in_chart(template, starter("BTCUSDT"), "4h", true),
                    built_in_chart(template, starter("ETHUSDT"), "4h", true),
                    built_in_chart(template, mvrv, "1D", false),
                ],
                windows: Vec::new(),
                drawings: Some(Default::default()),
            },
        ),
        arrangement: Arrangement {
            widget: Some(Widget::Watchlist),
            mode: Mode::Charts,
            overview: false,
            tab: None,
            ..Arrangement::default()
        },
        market: None,
        // No invented place: a built-in remembers one only when the
        // user updates it from where the window really stands.
        main_window: None,
    };

    // With monitor: the main charts in this window, an index chart in
    // its own window to put on the other screen, and the order-flow
    // (order book) panel at the side of this one.
    let monitor = Preset {
        id: 0,
        name: monitor_name.clone(),
        built_in: true,
        rows: one_workspace(
            &monitor_name,
            LayoutState {
                version: 2,
                grid: Grid::TwoCols,
                sync: Default::default(),
                active: 0,
                cells: None,
                charts: vec![
                    built_in_chart(template, starter("BTCUSDT"), "1h", true),
                    built_in_chart(template, starter("ETHUSDT"), "1h", true),
                ],
                windows: vec![WindowState {
                    chart: built_in_chart(template, starter("SPY"), "1D", true),
                    // No place of its own yet: it opens where the system
                    // puts it and the user drags it to the monitor;
                    // updating the preset then remembers where it was.
                    rect: None,
                    maximized: false,
                }],
                drawings: Some(Default::default()),
            },
        ),
        arrangement: Arrangement {
            widget: Some(Widget::Dom),
            mode: Mode::Charts,
            overview: false,
            tab: None,
            ..Arrangement::default()
        },
        market: None,
        // No invented place: a built-in remembers one only when the
        // user updates it from where the window really stands.
        main_window: None,
    };

    vec![laptop, monitor]
}

impl App {
    /// The saved presets, seeding the built-ins the first time (and
    /// saving them, so deleting one is final). Called once at launch,
    /// with the chart look in force so the built-ins wear it.
    pub(crate) fn load_presets(&mut self) {
        let saved = self.store.value(KEY).and_then(|j| Presets::parse(&j));
        self.presets = saved.unwrap_or_default();
        if !self.presets.seeded {
            let template = self.chart.state();
            for preset in built_ins(&template) {
                self.presets.add(preset);
            }
            self.presets.seeded = true;
            self.save_presets();
        }
        // The active mark only counts while that preset exists.
        if self.presets.active.is_some_and(|id| self.presets.find(id).is_none()) {
            self.presets.active = None;
        }
    }

    fn save_presets(&mut self) {
        if let Ok(j) = serde_json::to_string(&self.presets) {
            let _ = self.store.set_value(KEY, &j);
        }
    }

    /// The screen as it stands, as a preset (id assigned on adding).
    fn capture_preset(&self, name: String) -> Preset {
        Preset {
            id: 0,
            name,
            built_in: false,
            rows: self.rows(),
            arrangement: self.layout.clone(),
            market: Some(self.overview.market.key().to_string()),
            main_window: self.presets_ui.window,
        }
    }

    /// Saves the current screen as a new preset. False on a blank name.
    pub(crate) fn save_current_preset(&mut self, name: &str) -> bool {
        let preset = self.capture_preset(name.to_string());
        match self.presets.add(preset) {
            Some(_) => {
                self.save_presets();
                true
            }
            None => false,
        }
    }

    /// Recaptures a preset from the current screen, keeping its name
    /// and identity: how a built-in (or any preset) is adjusted.
    pub(crate) fn update_preset(&mut self, id: u64) -> bool {
        let Some(name) = self.presets.find(id).map(|p| p.name.clone()) else {
            return false;
        };
        let built_in = self.presets.find(id).is_some_and(|p| p.built_in);
        let mut fresh = self.capture_preset(name);
        fresh.id = id;
        fresh.built_in = built_in;
        match self.presets.find_mut(id) {
            Some(p) => {
                *p = fresh;
                self.save_presets();
                true
            }
            None => false,
        }
    }

    pub(crate) fn rename_preset(&mut self, id: u64, name: &str) -> bool {
        if self.presets.rename(id, name) {
            self.save_presets();
            true
        } else {
            false
        }
    }

    pub(crate) fn delete_preset(&mut self, id: u64) -> bool {
        if self.presets.remove(id) {
            self.save_presets();
            true
        } else {
            false
        }
    }

    /// Moves the main window to a preset's remembered place, through
    /// the visibility guard: a place on a screen that is gone lands
    /// centred on a screen that is there. On Windows the present
    /// screens are enumerated (work areas, converted from physical
    /// pixels with this window's scale); elsewhere egui reports only
    /// the current monitor's size, so the position is kept and only
    /// an impossible size is corrected.
    fn place_main_window(&self, ctx: &egui::Context, window: MainWindow) {
        let (screens, monitor) = ctx.input(|i| {
            let info = i.viewport();
            let monitor = info.monitor_size.map(|m| [m.x, m.y]);
            #[cfg(windows)]
            let screens: Vec<[f32; 4]> = {
                let scale = info.native_pixels_per_point.filter(|s| *s > 0.0).unwrap_or(1.0);
                crate::win::work_areas()
                    .into_iter()
                    .map(|[x, y, w, h]| [x as f32 / scale, y as f32 / scale, w as f32 / scale, h as f32 / scale])
                    .collect()
            };
            #[cfg(not(windows))]
            let screens: Vec<[f32; 4]> = Vec::new();
            (screens, monitor)
        });
        let place = visible_place(window, &screens, monitor);
        // Unmaximize first, so the normal place can be set, then
        // maximize again if that is what the preset remembers.
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        if let Some([x, y, w, h]) = place.rect {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(w, h)));
        }
        if place.maximized {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
    }

    /// Puts a preset on screen: the current layout is saved first as
    /// autosave would, then the preset's workspaces, panels and mode
    /// replace them, and the main window goes to the place the preset
    /// remembers (if it remembers one). A workspace whose layout was
    /// deleted since is left out (as `install_rows` already does); if
    /// none is left, the screen stays as it was and this returns false.
    pub(crate) fn apply_preset(&mut self, ctx: &egui::Context, id: u64) -> bool {
        let Some(preset) = self.presets.find(id).cloned() else {
            return false;
        };
        self.save_if_auto();
        self.save_rows(true);
        if !self.install_rows(preset.rows.clone()) {
            return false;
        }
        if let Some(window) = preset.main_window {
            self.place_main_window(ctx, window);
        }
        self.layout = preset.arrangement.clone();
        if let Some(market) = preset
            .market
            .as_deref()
            .and_then(opentern_data::overview::Market::from_key)
        {
            self.overview.market = market;
            self.overview.sector = None;
        }
        self.settings = None;
        // set_mode keeps the legacy overview mirror in step and, in
        // Research, asks for the board.
        self.set_mode(preset.arrangement.effective_mode());
        self.home.view = View::Working {
            block: None,
            id: match preset.arrangement.effective_mode() {
                Mode::Research => "research",
                Mode::Charts => "charts",
            },
        };
        self.presets.active = Some(id);
        self.save_presets();
        self.save_rows(true);
        self.notify(ph::MONITOR, tr("Screen presets"), &preset.name, None);
        true
    }

    /// Opens the presets page (from Home's shortcut and the top bar).
    pub(crate) fn open_presets(&mut self) {
        self.settings = None;
        self.home.view = View::Working {
            block: None,
            id: "presets",
        };
    }

    /// Whether the presets page has the chart area.
    pub(crate) fn presets_open(&self) -> bool {
        self.home.view
            == (View::Working {
                block: None,
                id: "presets",
            })
    }

    /// The top bar's presets button and its quick menu: apply with one
    /// click, or open the page to save and adjust. Drawn in the
    /// right-hand group after the user corner, so the Settings /
    /// snapshot / full-screen columns the window buttons stand over
    /// never move.
    pub(crate) fn presets_button(&mut self, ui: &mut Ui, t: &Theme) {
        // The top bar draws every frame: this is where the window's
        // place is kept current for the next save or update.
        self.presets_ui.note_window(&ui.ctx().input(|i| i.viewport().clone()));
        let resp = w::bar_square(ui, t, ph::MONITOR, tr("Screen presets"), self.presets_open());
        egui::Popup::menu(&resp)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(260.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                let list: Vec<(u64, String, bool)> = self
                    .presets
                    .list
                    .iter()
                    .map(|p| (p.id, p.name.clone(), self.presets.active == Some(p.id)))
                    .collect();
                let mut apply = None;
                for (id, name, active) in list {
                    if w::menu_item(ui, t, Some(ph::MONITOR), &name, "", active).clicked() {
                        apply = Some(id);
                    }
                }
                if !self.presets.list.is_empty() {
                    w::menu_rule(ui, t);
                }
                let mut open = false;
                if w::menu_item(
                    ui,
                    t,
                    Some(ph::FLOPPY_DISK),
                    tr("Save current screen as a preset"),
                    "",
                    false,
                )
                .clicked()
                {
                    open = true;
                }
                if w::menu_item(ui, t, Some(ph::PENCIL_SIMPLE), tr("Manage presets"), "", false).clicked() {
                    open = true;
                }
                if let Some(id) = apply {
                    self.apply_preset(&ui.ctx().clone(), id);
                    ui.close();
                } else if open {
                    self.open_presets();
                    ui.close();
                }
            });
    }

    /// The presets page: save the current screen, and apply, update,
    /// rename or delete each preset. Takes the chart area, like Home;
    /// the screen underneath is untouched until a preset is applied.
    pub(crate) fn presets_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.presets_ui.note_window(&ui.ctx().input(|i| i.viewport().clone()));
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, t.bg);
        let inner = area.shrink2(vec2(28.0, 20.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt("screen-presets")
            .auto_shrink([false; 2])
            .show(&mut child, |ui| {
                if w::secondary(ui, tr("← Home")).clicked() {
                    self.home.go_home();
                    return;
                }
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(tr("Screen presets"))
                        .font(theme::semibold(24.0))
                        .color(t.text),
                );
                ui.label(
                    egui::RichText::new(tr("Saved screen arrangements, like laptop-only and with-monitor"))
                        .color(t.text2)
                        .size(13.0),
                );
                ui.add_space(18.0);

                // Save the screen as it stands, under a name.
                ui.horizontal(|ui| {
                    let field = ui.add(
                        w::field(&mut self.presets_ui.new_name)
                            .hint_text(tr("Preset name"))
                            .desired_width(280.0),
                    );
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let save = w::primary(ui, tr("Save current screen as a preset")).clicked();
                    if (save || enter) && self.save_current_preset(&self.presets_ui.new_name.clone()) {
                        self.presets_ui.new_name.clear();
                    }
                });
                ui.add_space(18.0);

                if self.presets.list.is_empty() {
                    w::empty_state(ui, t, ph::MONITOR, tr("No presets yet"));
                    return;
                }

                enum Act {
                    Apply(u64),
                    Update(u64),
                    Rename(u64),
                    RenameSave(u64, String),
                    RenameCancel,
                    Delete(u64),
                }
                let mut act = None;
                let list = self.presets.list.clone();
                for preset in &list {
                    let active = self.presets.active == Some(preset.id);
                    let rect = egui::Frame::new()
                        .fill(t.card)
                        .stroke(Stroke::new(1.0, if active { t.accent } else { t.border }))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(16, 12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(&preset.name)
                                                .font(theme::semibold(15.0))
                                                .color(t.text),
                                        );
                                        if preset.built_in {
                                            ui.label(egui::RichText::new(tr("Built-in")).color(t.text3).size(11.5));
                                        }
                                        if active {
                                            ui.label(
                                                egui::RichText::new(tr("Active"))
                                                    .font(theme::medium(11.5))
                                                    .color(t.accent_ink()),
                                            );
                                        }
                                    });
                                    ui.label(egui::RichText::new(preset_summary(preset)).color(t.text2).size(12.5));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if w::secondary(ui, tr("Delete")).clicked() {
                                        act = Some(Act::Delete(preset.id));
                                    }
                                    if w::secondary(ui, tr("Rename")).clicked() {
                                        act = Some(Act::Rename(preset.id));
                                    }
                                    if w::secondary(ui, tr("Update with current screen")).clicked() {
                                        act = Some(Act::Update(preset.id));
                                    }
                                    if w::primary(ui, tr("Apply")).clicked() {
                                        act = Some(Act::Apply(preset.id));
                                    }
                                });
                            });
                            // Renaming, in place under the row.
                            if self
                                .presets_ui
                                .renaming
                                .as_ref()
                                .is_some_and(|(id, _)| *id == preset.id)
                            {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let mut text = self
                                        .presets_ui
                                        .renaming
                                        .as_ref()
                                        .map(|(_, text)| text.clone())
                                        .unwrap_or_default();
                                    let field = ui.add(w::field(&mut text).desired_width(280.0));
                                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if field.changed() {
                                        self.presets_ui.renaming = Some((preset.id, text.clone()));
                                    }
                                    if w::primary(ui, tr("Save")).clicked() || enter {
                                        act = Some(Act::RenameSave(preset.id, text));
                                    }
                                    if w::secondary(ui, tr("Cancel")).clicked() {
                                        act = Some(Act::RenameCancel);
                                    }
                                });
                            }
                        })
                        .response
                        .rect;
                    let _ = rect;
                    ui.add_space(10.0);
                }
                match act {
                    Some(Act::Apply(id)) => {
                        self.apply_preset(&ui.ctx().clone(), id);
                    }
                    Some(Act::Update(id)) => {
                        self.update_preset(id);
                    }
                    Some(Act::Rename(id)) => {
                        let name = self.presets.find(id).map(|p| p.name.clone()).unwrap_or_default();
                        self.presets_ui.renaming = Some((id, name));
                    }
                    Some(Act::RenameSave(id, name)) => {
                        if self.rename_preset(id, &name) {
                            self.presets_ui.renaming = None;
                        }
                    }
                    Some(Act::RenameCancel) => {
                        self.presets_ui.renaming = None;
                    }
                    Some(Act::Delete(id)) => {
                        self.delete_preset(id);
                        if self.presets_ui.renaming.as_ref().is_some_and(|(r, _)| *r == id) {
                            self.presets_ui.renaming = None;
                        }
                    }
                    None => {}
                }
            });
    }
}

/// What a preset holds, in one line: its mode, how many workspaces, and
/// the symbols of the workspace it opens on (when they're kept inline;
/// a named layout is named instead, since its charts live there).
fn preset_summary(preset: &Preset) -> String {
    let mode = tr(preset.arrangement.effective_mode().title());
    let n = preset.rows.list.len();
    let workspaces = if n == 1 {
        tr("1 workspace").to_string()
    } else {
        trf!("{n} workspaces", n = n)
    };
    let shown = preset
        .rows
        .list
        .get(preset.rows.current)
        .or_else(|| preset.rows.list.first());
    let detail = shown.and_then(|row| {
        row.state.as_ref().map(|state| {
            let mut symbols: Vec<&str> = state.charts.iter().map(|c| c.symbol.ticker()).collect();
            symbols.extend(state.windows.iter().map(|w| w.chart.symbol.ticker()));
            symbols.join(", ")
        })
    });
    match detail {
        Some(symbols) if !symbols.is_empty() => format!("{mode} · {workspaces} · {symbols}"),
        _ => format!("{mode} · {workspaces}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_presets_round_trip_and_old_shapes_read_as_none() {
        let mut presets = Presets {
            seeded: true,
            ..Presets::default()
        };
        let template = Chart::new(0, starter("BTCUSDT"), opentern_core::Timeframe::parse("1h").unwrap()).state();
        for preset in built_ins(&template) {
            presets.add(preset);
        }
        let json = serde_json::to_string(&presets).unwrap();
        let back = Presets::parse(&json).expect("round trip");
        assert_eq!(back.list.len(), 2);
        assert!(back.seeded);
        assert_eq!(back.list[0].name, "Laptop only");
        assert_eq!(back.list[1].name, "With monitor");
        // Ids are handed out once and never reused.
        assert_ne!(back.list[0].id, back.list[1].id);
        // A value from before presets, or a damaged one, reads as none
        // rather than keeping the app from opening.
        assert!(Presets::parse("{}").is_some(), "missing fields default");
        assert!(Presets::parse("not json").is_none());
        assert!(Presets::parse(r#"{"list":[{"name":1}]}"#).is_none());
        // An arrangement saved before modes existed keeps its meaning
        // inside a preset, as it does on its own.
        let old = r#"{"version":1,"seeded":true,"list":[{"id":7,"name":"Old","rows":{"current":0,"list":[]},"arrangement":{"overview":true}}]}"#;
        let old = Presets::parse(old).expect("old preset");
        assert_eq!(old.list[0].arrangement.effective_mode(), Mode::Research);
        assert_eq!(old.list[0].id, 7);
    }

    #[test]
    fn the_built_ins_use_only_existing_screens_and_symbols() {
        let template = Chart::new(0, starter("BTCUSDT"), opentern_core::Timeframe::parse("1h").unwrap()).state();
        let built = built_ins(&template);
        assert_eq!(built.len(), 2);
        let laptop = &built[0];
        let state = laptop.rows.list[0].state.as_ref().expect("inline charts");
        let symbols: Vec<&str> = state.charts.iter().map(|c| c.symbol.id.as_str()).collect();
        assert_eq!(symbols, ["BINANCE:BTCUSDT", "BINANCE:ETHUSDT", "CM:BTC_MVRV"]);
        assert_eq!(laptop.arrangement.widget, Some(Widget::Watchlist));
        let monitor = &built[1];
        let state = monitor.rows.list[0].state.as_ref().expect("inline charts");
        assert_eq!(state.charts.len(), 2);
        assert_eq!(state.windows.len(), 1, "the index chart has its own window");
        assert_eq!(state.windows[0].chart.symbol.id, "AMEX:SPY");
        assert_eq!(monitor.arrangement.widget, Some(Widget::Dom), "the order-flow panel");
    }

    #[test]
    fn save_apply_update_rename_and_delete_a_preset() {
        let mut d = crate::drive::Driver::new("screen-presets");
        // The built-ins seeded once, into the same list as the user's.
        assert_eq!(d.app.presets.list.len(), 2);
        assert!(d.app.presets.list.iter().all(|p| p.built_in));

        // Save the current screen under a name; a blank name saves none.
        assert!(!d.app.save_current_preset("   "));
        assert!(d.app.save_current_preset("My screen"));
        assert_eq!(d.app.presets.list.len(), 3);
        let mine = d.app.presets.list[2].id;
        let saved_symbol = d.app.chart.symbol.id.clone();
        let saved_widget = d.app.layout.widget;

        // Move away from it, then apply: workspace, symbol, panel and
        // mode come back, and the preset is the active one.
        d.app.layout.widget = Some(Widget::Alerts);
        d.app.set_mode(Mode::Research);
        assert!(d.app.apply_preset(&d.ctx.clone(), mine));
        assert_eq!(d.app.chart.symbol.id, saved_symbol);
        assert_eq!(d.app.layout.widget, saved_widget);
        assert_eq!(d.app.mode(), Mode::Charts);
        assert_eq!(d.app.presets.active, Some(mine));
        assert!(!d.app.presets_open(), "applying leaves the presets page");

        // Update recaptures the screen as it now stands.
        d.app.layout.widget = Some(Widget::Calendar);
        assert!(d.app.update_preset(mine));
        d.app.layout.widget = Some(Widget::Watchlist);
        assert!(d.app.apply_preset(&d.ctx.clone(), mine));
        assert_eq!(d.app.layout.widget, Some(Widget::Calendar));

        // Rename keeps the identity; a blank name changes nothing.
        assert!(d.app.rename_preset(mine, "Renamed"));
        assert!(!d.app.rename_preset(mine, " "));
        assert_eq!(d.app.presets.find(mine).map(|p| p.name.as_str()), Some("Renamed"));
        assert_eq!(d.app.presets.active, Some(mine));

        // It all persisted: a fresh read of the settings value agrees.
        let stored = d.app.store.value(KEY).expect("saved");
        let back = Presets::parse(&stored).expect("readable");
        assert_eq!(back.list.len(), 3);
        assert_eq!(back.active, Some(mine));

        // Delete removes it and clears the active mark; the built-ins
        // can be deleted too and do not seed again.
        assert!(d.app.delete_preset(mine));
        assert_eq!(d.app.presets.active, None);
        let built_in = d.app.presets.list[0].id;
        assert!(d.app.delete_preset(built_in));
        d.app.load_presets();
        assert_eq!(d.app.presets.list.len(), 1, "a deleted built-in stays deleted");
    }

    #[test]
    fn applying_a_built_in_puts_its_charts_on_screen() {
        let mut d = crate::drive::Driver::new("screen-presets-built-in");
        let laptop = d.app.presets.list[0].id;
        assert!(d.app.apply_preset(&d.ctx.clone(), laptop));
        assert_eq!(d.app.chart.symbol.id, "BINANCE:BTCUSDT");
        assert_eq!(d.app.chart_count(), 3);
        assert_eq!(d.app.layout.widget, Some(Widget::Watchlist));
        let monitor = d.app.presets.list[1].id;
        assert!(d.app.apply_preset(&d.ctx.clone(), monitor));
        assert_eq!(d.app.chart_count(), 3, "two in the grid and the index in its window");
        assert_eq!(d.app.layout.widget, Some(Widget::Dom));
        // A preset that no longer exists changes nothing.
        assert!(!d.app.apply_preset(&d.ctx.clone(), 999_999));
        assert_eq!(d.app.chart.symbol.id, "BINANCE:BTCUSDT");
    }

    #[test]
    fn a_place_on_a_gone_screen_lands_on_a_screen_that_is_there() {
        let laptop = [0.0, 0.0, 1920.0, 1040.0];
        let monitor = [1920.0, 0.0, 2560.0, 1400.0];
        let on_monitor = MainWindow {
            rect: Some([2100.0, 100.0, 1600.0, 1000.0]),
            maximized: false,
        };
        // Both screens present: the place is kept as remembered.
        assert_eq!(visible_place(on_monitor, &[laptop, monitor], None), on_monitor);
        // Monitor unplugged: centred on the laptop, size kept, never
        // left where it cannot be reached.
        let moved = visible_place(on_monitor, &[laptop], None);
        assert_eq!(moved.rect, Some([160.0, 20.0, 1600.0, 1000.0]));
        // Above the screen (title bar unreachable) or barely a sliver
        // showing counts as gone too.
        for rect in [
            [100.0, -500.0, 1200.0, 800.0],
            [1900.0, 100.0, 1200.0, 800.0],
            [-5000.0, 100.0, 1200.0, 800.0],
        ] {
            let p = visible_place(
                MainWindow {
                    rect: Some(rect),
                    maximized: true,
                },
                &[laptop],
                None,
            );
            let [x, y, w, h] = p.rect.expect("a place");
            assert!(
                x >= 0.0 && y >= 0.0 && x + w <= 1920.0 && y + h <= 1040.0,
                "{rect:?} -> {p:?}"
            );
            assert!(p.maximized, "maximized survives the move");
        }
        // An impossible size is made possible, not kept.
        let huge = visible_place(
            MainWindow {
                rect: Some([0.0, 0.0, 9000.0, 9000.0]),
                maximized: false,
            },
            &[laptop],
            None,
        );
        assert_eq!(huge.rect, Some([0.0, 0.0, 1920.0, 1040.0]));
        // No screens known (egui alone): position kept, size capped
        // to the monitor it reports.
        let capped = visible_place(on_monitor, &[], Some([1920.0, 1040.0]));
        assert_eq!(capped.rect, Some([2100.0, 100.0, 1600.0, 1000.0]));
        // Maximized with no normal place known stays just that.
        let max_only = MainWindow {
            rect: None,
            maximized: true,
        };
        assert_eq!(visible_place(max_only, &[laptop], None), max_only);
    }

    #[test]
    fn saving_captures_the_window_and_applying_puts_it_back() {
        let mut d = crate::drive::Driver::new("screen-presets-window");
        // The built-ins remember no invented place.
        assert!(d.app.presets.list.iter().all(|p| p.main_window.is_none()));
        // Where the window stands, as the top bar keeps it.
        let place = MainWindow {
            rect: Some([120.0, 60.0, 1440.0, 900.0]),
            maximized: false,
        };
        d.app.presets_ui.window = Some(place);
        assert!(d.app.save_current_preset("Placed"));
        let mine = d.app.presets.list[2].id;
        assert_eq!(d.app.presets.list[2].main_window, Some(place));
        // It round-trips through the saved settings.
        let stored = d.app.store.value(KEY).expect("saved");
        let back = Presets::parse(&stored).expect("readable");
        assert_eq!(back.list[2].main_window, Some(place));
        // Applying asks the window to go there.
        d.window_cmds.clear();
        assert!(d.app.apply_preset(&d.ctx.clone(), mine));
        d.frame(vec![]);
        // On Windows the guard sees the runner's real screens and may
        // clamp a place bigger than them; elsewhere the place is kept
        // as remembered. Either way the window is asked to move and
        // resize.
        #[cfg(not(windows))]
        {
            assert!(
                d.window_cmds
                    .contains(&egui::ViewportCommand::OuterPosition(egui::pos2(120.0, 60.0))),
                "moved: {:?}",
                d.window_cmds
            );
            assert!(
                d.window_cmds
                    .contains(&egui::ViewportCommand::InnerSize(vec2(1440.0, 900.0))),
                "resized: {:?}",
                d.window_cmds
            );
        }
        #[cfg(windows)]
        {
            assert!(
                d.window_cmds
                    .iter()
                    .any(|c| matches!(c, egui::ViewportCommand::OuterPosition(_))),
                "moved: {:?}",
                d.window_cmds
            );
            assert!(
                d.window_cmds
                    .iter()
                    .any(|c| matches!(c, egui::ViewportCommand::InnerSize(_))),
                "resized: {:?}",
                d.window_cmds
            );
        }
        // Updating a built-in captures the place too; before that,
        // applying it never moves the window.
        let laptop = d.app.presets.list[0].id;
        d.window_cmds.clear();
        assert!(d.app.apply_preset(&d.ctx.clone(), laptop));
        d.frame(vec![]);
        assert!(
            !d.window_cmds
                .iter()
                .any(|c| matches!(c, egui::ViewportCommand::OuterPosition(_))),
            "no invented place: {:?}",
            d.window_cmds
        );
        assert!(d.app.update_preset(laptop));
        assert_eq!(d.app.presets.find(laptop).and_then(|p| p.main_window), Some(place));
        // A preset saved before places existed applies as before.
        let old = r#"{"version":1,"seeded":true,"list":[{"id":7,"name":"Old","rows":{"current":0,"list":[]},"arrangement":{}}]}"#;
        let old = Presets::parse(old).expect("old preset");
        assert_eq!(old.list[0].main_window, None);
    }

    #[test]
    fn the_window_place_is_kept_while_maximized_or_aside() {
        let mut ui = PresetsUi::default();
        let info = |rect: [f32; 4], maximized: bool, minimized: bool| egui::ViewportInfo {
            outer_rect: Some(egui::Rect::from_min_size(
                egui::pos2(rect[0], rect[1]),
                vec2(rect[2], rect[3]),
            )),
            inner_rect: Some(egui::Rect::from_min_size(
                egui::pos2(rect[0], rect[1]),
                vec2(rect[2], rect[3]),
            )),
            maximized: Some(maximized),
            minimized: Some(minimized),
            ..Default::default()
        };
        ui.note_window(&info([100.0, 80.0, 1440.0, 900.0], false, false));
        assert_eq!(
            ui.window,
            Some(MainWindow {
                rect: Some([100.0, 80.0, 1440.0, 900.0]),
                maximized: false
            })
        );
        // Maximized: the normal place is kept, the flag is set.
        ui.note_window(&info([0.0, 0.0, 1920.0, 1040.0], true, false));
        assert_eq!(
            ui.window,
            Some(MainWindow {
                rect: Some([100.0, 80.0, 1440.0, 900.0]),
                maximized: true
            })
        );
        // Minimized: nothing changes.
        ui.note_window(&info([-32000.0, -32000.0, 160.0, 28.0], false, true));
        assert!(ui.window.is_some_and(|w| w.maximized));
    }

    #[test]
    fn the_presets_page_paints_its_presets() {
        let mut d = crate::drive::Driver::new("screen-presets-page");
        d.app.open_presets();
        assert!(d.app.presets_open());
        let texts = d.texts();
        for want in [
            "Screen presets",
            "Laptop only",
            "With monitor",
            "Apply",
            "Save current screen",
        ] {
            assert!(texts.iter().any(|x| x.contains(want)), "presets page shows {want}");
        }
    }
}
