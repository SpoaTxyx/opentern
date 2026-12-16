//! Settings → Export and import: moves watchlists, layouts, scripts and the
//! rest to another device as a file. The work is in
//! `opentern_core::transfer`; this is the page and its flows. Importing
//! restarts the app (see `transfer`'s module doc).

use crate::app::App;
use crate::i18n::{msg, nt, tr, trf, trm};
use crate::icons::ph;
use crate::motion;
use crate::theme::{self, Theme};
use crate::widgets::{self, Kind};
use crossbeam_channel::{Receiver, bounded};
use egui::{Align2, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_core::transfer::{self, Item, Manifest, Mode};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Export,
    Import,
    Backup,
}

pub(crate) struct Review {
    path: PathBuf,
    /// Where it came from: the file's name.
    source: String,
    manifest: Manifest,
    /// What's really in it, not what the manifest claims.
    seen: transfer::Inspection,
    picks: BTreeMap<Item, bool>,
    mode: Mode,
    staging: Option<Receiver<Result<(), String>>>,
    /// Staged: the app is restarting. The buttons stay off from the first
    /// press until then, so a second press can't start it again.
    restarting: bool,
    error: Option<String>,
}

enum Flow {
    Idle,
    /// A system file dialog is open.
    PickingSave(Receiver<Option<PathBuf>>),
    PickingOpen(Receiver<Option<PathBuf>>),
    /// The export file is being written.
    Saving(Receiver<Result<PathBuf, String>>),
    Review(Box<Review>),
}

pub struct Transfer {
    pub view: View,
    picks: BTreeMap<Item, bool>,
    counts: BTreeMap<Item, usize>,
    flow: Flow,
    /// The export just saved.
    saved: Option<PathBuf>,
    error: Option<String>,
    dir: PathBuf,
}

impl Drop for Transfer {
    /// Settings closed: the working copies go.
    fn drop(&mut self) {
        transfer::remove_working_files(&self.dir);
    }
}

fn all_on() -> BTreeMap<Item, bool> {
    Item::ALL.into_iter().map(|i| (i, true)).collect()
}

fn icon(item: Item) -> &'static str {
    match item {
        Item::Watchlists => ph::LIST_BULLETS,
        Item::Layouts => ph::LAYOUT,
        Item::Drawings => ph::PENCIL_SIMPLE_LINE,
        Item::Templates => ph::STACK,
        Item::Favorites => ph::STAR,
        Item::Alerts => ph::BELL,
        Item::Indices => ph::CHART_PIE_SLICE,
        Item::Paper => ph::WALLET,
        Item::Scripts => ph::CODE,
        Item::Screener => ph::FUNNEL,
        Item::Lab => ph::FLASK,
    }
}

/// A plain sentence in the page's quiet style.
pub(crate) fn line(ui: &mut Ui, t: &Theme, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text.into())
            .font(theme::regular(12.5))
            .color(t.text2),
    );
}

impl Transfer {
    pub fn new(app: &mut App) -> Transfer {
        app.save_for_transfer();
        let dir = app.store.dir().to_path_buf();
        // Whatever a crash or a file still in use left behind.
        transfer::remove_working_files(&dir);
        Transfer {
            view: View::Export,
            picks: all_on(),
            counts: transfer::counts(&dir).unwrap_or_default(),
            flow: Flow::Idle,
            saved: None,
            error: None,
            dir,
        }
    }

    fn selected(&self) -> Vec<Item> {
        Item::ALL
            .into_iter()
            .filter(|i| self.picks.get(i).copied().unwrap_or(true))
            .collect()
    }

    fn refresh(&mut self, app: &mut App) {
        app.save_for_transfer();
        self.counts = transfer::counts(&self.dir).unwrap_or_default();
    }

    // ----------------------------------------------------------- the actions

    /// Asks where to save, then exports.
    fn start_export(&mut self, app: &mut App) {
        if crate::app::headless() {
            return;
        }
        self.saved = None;
        self.error = None;
        self.refresh(app);
        let name = format!(
            "opentern-{}.{}",
            jiff::Zoned::now().strftime("%Y-%m-%d"),
            transfer::EXTENSION
        );
        let (tx, rx) = bounded(1);
        // Made here (some platforms need the UI thread), awaited on another.
        let fut = rfd::AsyncFileDialog::new()
            .set_title(tr("Export"))
            .set_file_name(&name)
            .add_filter(tr("Opentern export"), &[transfer::EXTENSION])
            .save_file();
        let ctx = app.egui_ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(pollster::block_on(fut).map(|h| h.path().to_path_buf()));
            ctx.request_repaint();
        });
        self.flow = Flow::PickingSave(rx);
    }

    /// Writes the export to `path`, off the UI thread.
    pub(crate) fn export_to(&mut self, app: &App, path: PathBuf) {
        let path = if path.extension().is_some_and(|e| e == transfer::EXTENSION) {
            path
        } else {
            let mut s = path.into_os_string();
            s.push(".");
            s.push(transfer::EXTENSION);
            PathBuf::from(s)
        };
        let (tx, rx) = bounded(1);
        let (dir, items, ctx) = (self.dir.clone(), self.selected(), app.egui_ctx.clone());
        std::thread::spawn(move || {
            let r = transfer::export(&dir, &items, &path)
                .map(|_| path)
                .map_err(|e| msg!("Couldn't export: {e}"));
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.flow = Flow::Saving(rx);
    }

    fn start_open(&mut self, app: &App) {
        if crate::app::headless() {
            return;
        }
        self.error = None;
        let (tx, rx) = bounded(1);
        let fut = rfd::AsyncFileDialog::new()
            .set_title(tr("Import"))
            .add_filter(tr("Opentern export"), &[transfer::EXTENSION])
            .pick_file();
        let ctx = app.egui_ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(pollster::block_on(fut).map(|h| h.path().to_path_buf()));
            ctx.request_repaint();
        });
        self.flow = Flow::PickingOpen(rx);
    }

    /// Opens a file for review.
    pub(crate) fn open_file(&mut self, path: &Path) {
        let source = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.review(path, source);
    }

    fn review(&mut self, path: &Path, source: String) {
        self.view = View::Import;
        match Review::open(path, source) {
            Ok(r) => {
                self.error = None;
                self.flow = Flow::Review(Box::new(r));
            }
            Err(e) => {
                self.error = Some(e);
                self.flow = Flow::Idle;
            }
        }
    }

    /// Verifies the file, backs up what's here, stages the import.
    fn start_staging(r: &mut Review, dir: &Path, ctx: &egui::Context) {
        let items: Vec<Item> = r.picks.iter().filter(|(_, on)| **on).map(|(i, _)| *i).collect();
        let (tx, rx) = bounded(1);
        let (dir, path, mode, ctx) = (dir.to_path_buf(), r.path.clone(), r.mode, ctx.clone());
        std::thread::spawn(move || {
            let result = transfer::stage(&dir, &path, &items, mode).map_err(|e| e.to_string());
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        r.error = None;
        r.staging = Some(rx);
    }

    // ------------------------------------------------------------- the frame

    /// Applies what's arrived from the worker threads.
    fn poll(&mut self, app: &mut App, ctx: &egui::Context) {
        let mut next = None;
        match &mut self.flow {
            Flow::Idle => {}
            Flow::PickingSave(rx) => match rx.try_recv() {
                Ok(Some(path)) => {
                    self.flow = Flow::Idle;
                    self.export_to(app, path);
                    return;
                }
                Ok(None) | Err(crossbeam_channel::TryRecvError::Disconnected) => next = Some(Flow::Idle),
                Err(_) => {}
            },
            Flow::PickingOpen(rx) => match rx.try_recv() {
                Ok(Some(path)) => {
                    self.flow = Flow::Idle;
                    self.open_file(&path);
                    return;
                }
                Ok(None) | Err(crossbeam_channel::TryRecvError::Disconnected) => next = Some(Flow::Idle),
                Err(_) => {}
            },
            Flow::Saving(rx) => match rx.try_recv() {
                Ok(Ok(path)) => {
                    self.saved = Some(path);
                    next = Some(Flow::Idle);
                }
                Ok(Err(e)) => {
                    self.error = Some(e);
                    next = Some(Flow::Idle);
                }
                Err(crossbeam_channel::TryRecvError::Disconnected) => {
                    self.error = Some(nt!("Couldn't export.").into());
                    next = Some(Flow::Idle);
                }
                Err(_) => {}
            },
            Flow::Review(r) => {
                if r.staged() {
                    app.updater.relaunch(ctx);
                }
            }
        }
        if let Some(f) = next {
            self.flow = f;
        }
    }

    pub fn page(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) {
        self.poll(app, ui.ctx());
        // A file dropped anywhere on the page opens for review.
        if matches!(self.flow, Flow::Idle) {
            let dropped = ui
                .ctx()
                .input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
            if let Some(path) = dropped {
                self.open_file(&path);
            }
        }
        match &self.flow {
            Flow::Review(_) => self.review_page(ui, app, t),
            _ => {
                let before = self.view;
                widgets::segmented(
                    ui,
                    t,
                    &mut self.view,
                    &[
                        (View::Export, tr("Export")),
                        (View::Import, tr("Import")),
                        (View::Backup, tr("Backup")),
                    ],
                );
                if before != self.view {
                    self.saved = None;
                    self.error = None;
                }
                ui.add_space(18.0);
                match self.view {
                    View::Export => self.export_page(ui, app, t),
                    View::Import => self.import_page(ui, app, t),
                    View::Backup => app.backup_page(ui, t),
                }
            }
        }
    }

    fn busy(&self) -> bool {
        !matches!(self.flow, Flow::Idle)
    }

    fn export_page(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) {
        let rows: Vec<(Item, usize)> = Item::ALL
            .into_iter()
            .map(|i| (i, self.counts.get(&i).copied().unwrap_or(0)))
            .collect();
        // A short window scrolls the list, so the buttons stay in view.
        let footer = 118.0;
        let room = (ui.clip_rect().bottom() - ui.cursor().top() - footer).max(170.0);
        egui::ScrollArea::vertical()
            .id_salt("transfer-items")
            .max_height(room)
            .auto_shrink([false, true])
            .show(ui, |ui| pick_list(ui, t, &rows, &mut self.picks));
        ui.add_space(10.0);
        line(ui, t, tr("API keys and passwords aren't included."));
        let unsaved = app.editor.docs.iter().filter(|d| d.dirty()).count();
        if unsaved > 0 && self.picks.get(&Item::Scripts).copied().unwrap_or(true) {
            ui.add_space(4.0);
            line(
                ui,
                t,
                if unsaved == 1 {
                    tr("1 script has unsaved changes. Save it to include them.").to_string()
                } else {
                    trf!("{unsaved} scripts have unsaved changes. Save them to include them.")
                },
            );
        }
        ui.add_space(14.0);
        let any = self.picks.values().any(|on| *on);
        let idle = !self.busy();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let saving = matches!(self.flow, Flow::Saving(_));
            let label = if saving { tr("Exporting") } else { tr("Export") };
            if widgets::button(ui, Kind::Primary, any && idle, Some(ph::DOWNLOAD_SIMPLE), label).clicked()
                && any
                && idle
            {
                self.start_export(app);
            }
        });
        if let Some(path) = self.saved.clone() {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    egui::RichText::new(ph::CHECK_CIRCLE)
                        .font(theme::regular(16.0))
                        .color(t.accent),
                );
                line(ui, t, trf!("Saved to {}", crate::settings::shorten_home(&path)));
                if widgets::secondary(ui, tr("Show in folder")).clicked()
                    && let Some(parent) = path.parent()
                {
                    crate::app::open_path(&parent.join("."));
                }
            });
        }
        if let Some(e) = self.error.clone() {
            ui.add_space(12.0);
            line(ui, t, trm(&e));
        }
    }

    fn import_page(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) {
        let idle = !self.busy();
        let w = ui.available_width();
        // The same card as before, on its own: half width when there's room,
        // the full pane in a narrow one.
        let card = vec2(if w >= 460.0 { (w - 12.0) / 2.0 } else { w }, 158.0);
        let mut open = false;
        let (r, _) = ui.allocate_exact_size(card, Sense::hover());
        let p = ui.painter();
        p.rect(
            r,
            CornerRadius::same(12),
            t.card,
            Stroke::new(1.0, t.border.gamma_multiply(0.7)),
            egui::StrokeKind::Inside,
        );
        p.text(
            pos2(r.center().x, r.top() + 42.0),
            Align2::CENTER_CENTER,
            ph::FILE_ARROW_UP,
            theme::regular(30.0),
            t.text2,
        );
        p.text(
            pos2(r.center().x, r.top() + 78.0),
            Align2::CENTER_CENTER,
            tr("From a file"),
            theme::medium(14.0),
            t.text,
        );
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(pos2(r.left(), r.top() + 100.0), r.max))
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        if widgets::button(&mut c, Kind::Secondary, idle, None, tr("Choose file")).clicked()
            && idle
        {
            open = true;
        }
        if open {
            self.start_open(app);
        }
        if let Some(e) = self.error.clone() {
            ui.add_space(14.0);
            line(ui, t, trm(&e));
        }
    }

    fn review_page(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) {
        let dir = self.dir.clone();
        let Flow::Review(r) = &mut self.flow else { return };
        if r.show(ui, app, t, &dir, tr("Import and restart"), tr("Cancel")) {
            self.flow = Flow::Idle;
        }
    }
}

impl Review {
    /// A file to look at before importing it, or why it can't be.
    pub(crate) fn open(path: &Path, source: String) -> Result<Review, String> {
        let manifest = transfer::read_manifest(path).map_err(|e| e.to_string())?;
        let picks = manifest.present().into_iter().map(|(i, _)| (i, true)).collect();
        Ok(Review {
            path: path.to_path_buf(),
            source,
            manifest,
            seen: transfer::inspect(path),
            picks,
            mode: Mode::Merge,
            staging: None,
            restarting: false,
            error: None,
        })
    }

    /// True once the import is staged (the app then restarts).
    pub(crate) fn staged(&mut self) -> bool {
        let Some(rx) = &self.staging else { return false };
        match rx.try_recv() {
            Ok(Ok(())) => {
                self.staging = None;
                self.restarting = true;
                return true;
            }
            Ok(Err(e)) => {
                self.staging = None;
                self.error = Some(e);
            }
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                self.staging = None;
                self.error = Some(nt!("Couldn't get the import ready.").into());
            }
            Err(_) => {}
        }
        false
    }

    /// What's in the file, the choices, and the two buttons. True when
    /// `cancel` was pressed.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        app: &mut App,
        t: &Theme,
        dir: &Path,
        accept: &str,
        cancel: &str,
    ) -> bool {
        let r = self;
        let mut cancelled = false;
        ui.label(
            egui::RichText::new(trf!("Import from {}", r.source))
                .font(theme::semibold(15.0))
                .color(t.text),
        );
        ui.add_space(2.0);
        let when = jiff::Timestamp::from_millisecond(r.manifest.created)
            .map(|ts| {
                ts.to_zoned(jiff::tz::TimeZone::system())
                    .strftime("%-d %b %Y, %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        line(ui, t, trf!("Exported {when} · Opentern {}", r.manifest.app));
        ui.add_space(14.0);
        let rows = r.manifest.present();
        if rows.is_empty() {
            line(ui, t, tr("This file has nothing in it to import."));
        } else {
            pick_list(ui, t, &rows, &mut r.picks);
            ui.add_space(16.0);
            widgets::segmented(
                ui,
                t,
                &mut r.mode,
                &[(Mode::Merge, tr("Merge")), (Mode::Replace, tr("Replace"))],
            );
            ui.add_space(8.0);
            line(
                ui,
                t,
                match r.mode {
                    Mode::Merge => {
                        tr("Keeps what's here and updates anything with the same name. A backup is saved first.")
                    }
                    Mode::Replace => tr("Removes what's here for the items ticked above. A backup is saved first."),
                },
            );
            let warn = |ui: &mut Ui, text: String| {
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        egui::RichText::new(ph::WARNING)
                            .font(theme::regular(14.0))
                            .color(t.warn),
                    );
                    line(ui, t, text);
                });
            };
            let on = |item: Item| r.picks.get(&item).copied().unwrap_or(false);
            if r.seen.python > 0 && on(Item::Scripts) {
                let what = if r.seen.python == 1 {
                    tr("This file has a Python script").to_string()
                } else {
                    trf!("This file has {} Python scripts", r.seen.python)
                };
                warn(
                    ui,
                    trf!(
                        "{what}, and Python has full access to this computer. Nothing will run until you press Run in the Script Editor."
                    ),
                );
            }
            if !r.seen.webhook_hosts.is_empty() && on(Item::Alerts) {
                warn(
                    ui,
                    trf!("Alerts in this file send to {}.", r.seen.webhook_hosts.join(", ")),
                );
            }
        }
        if let Some(e) = &r.error {
            ui.add_space(10.0);
            line(ui, t, trm(e));
        }
        // Another window would keep the old data open across the import.
        let other_window = app.app_lock.is_none() && !crate::app::headless();
        if other_window {
            ui.add_space(10.0);
            line(ui, t, tr("Opentern is open in another window. Close it, then import."));
        }
        ui.add_space(16.0);
        let staging = r.staging.is_some() || r.restarting;
        let any = r.picks.values().any(|on| *on);
        let can = any && !staging && !other_window;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (kind, label) = match (r.mode, staging) {
                (_, true) => (Kind::Primary, tr("Importing")),
                (Mode::Merge, _) => (Kind::Primary, accept),
                (Mode::Replace, _) => (Kind::Danger, tr("Replace and restart")),
            };
            if widgets::button(ui, kind, can, None, label).clicked() && can {
                Transfer::start_staging(r, dir, ui.ctx());
            }
            if widgets::button(ui, Kind::Secondary, !staging, None, cancel).clicked() && !staging {
                cancelled = true;
            }
            // What it's doing, from the first press to the restart.
            if staging {
                ui.add_space(6.0);
                ui.add(egui::Spinner::new().size(13.0).color(t.text3));
                let what = if r.restarting {
                    tr("Restarting")
                } else {
                    tr("Saving a backup")
                };
                line(ui, t, what);
            }
        });
        cancelled
    }
}

impl App {
    /// Saves what's only in memory, so what's exported is what's on screen.
    pub(crate) fn save_for_transfer(&mut self) {
        self.save_layout_now();
        self.each_chart(|a| a.save_drawings(true));
        self.save_watchlists();
        self.save_paper_now();
        self.refresh_alert_context();
    }

    /// What the last import did (once, at launch).
    pub(crate) fn import_outcome(&mut self) {
        // Left by a run that ended mid-transfer.
        transfer::remove_working_files(self.store.dir());
        let Some(json) = self.store.value(transfer::RESULT_KEY).filter(|v| !v.is_empty()) else {
            return;
        };
        let _ = self.store.set_value(transfer::RESULT_KEY, "");
        let Ok(o) = serde_json::from_str::<transfer::Outcome>(&json) else {
            return;
        };
        let backups = o.backup.parent().map(|d| d.join("."));
        match o.error {
            None => self.notify(
                ph::CHECK_CIRCLE,
                nt!("Import finished"),
                nt!("What was here is saved in the backups folder."),
                backups,
            ),
            Some(e) => self.notify(ph::WARNING, nt!("Couldn't import"), &e, backups),
        }
    }

    /// `OPENTERN_STILL=transfer:<what>`, with `settings:transfer`, for
    /// screenshots.
    pub(crate) fn transfer_still(&mut self, what: &str) {
        let mut page = self
            .settings
            .take()
            .unwrap_or_else(|| crate::settings::SettingsPage::new(crate::settings::Cat::Transfer));
        page.cat = crate::settings::Cat::Transfer;
        let mut x = page.transfer.take().unwrap_or_else(|| Transfer::new(self));
        let (head, arg) = what.split_once(':').unwrap_or((what, ""));
        let arg = arg.to_string();
        match head {
            "import" => x.view = View::Import,
            // The routine backup, on, into a sample folder.
            "backup" => {
                x.view = View::Backup;
                let folder = self.store.dir().join("Google Drive").join("Opentern");
                let _ = std::fs::create_dir_all(&folder);
                self.backup.folder = Some(folder);
                self.backup.on = true;
                self.backup.every = transfer::Every::Weekly;
                self.backup.last = Some(jiff::Zoned::now().date());
            }
            "saved" => x.saved = Some(self.store.dir().join("opentern-export.opentern")),
            "review" => x.open_file(Path::new(&arg)),
            // Trying the whole restart: review a file and import it, merged.
            "import-now" => {
                x.open_file(Path::new(&arg));
                let (dir, ctx) = (x.dir.clone(), self.egui_ctx.clone());
                if let Flow::Review(r) = &mut x.flow {
                    Transfer::start_staging(r, &dir, &ctx);
                }
            }
            _ => {}
        }
        page.transfer = Some(x);
        self.settings = Some(page);
    }
}

// --------------------------------------------------------------------- pieces

/// The items with their checkboxes: a card of two columns when there's room.
/// A whole row toggles, not only its box.
fn pick_list(ui: &mut Ui, t: &Theme, rows: &[(Item, usize)], picks: &mut BTreeMap<Item, bool>) {
    let all = rows.iter().all(|(i, _)| picks.get(i).copied().unwrap_or(true));
    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    ui.painter().text(
        pos2(head.left(), head.center().y),
        Align2::LEFT_CENTER,
        tr("INCLUDE"),
        theme::semibold(11.0),
        t.text3,
    );
    let label = if all { tr("Select none") } else { tr("Select all") };
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), theme::medium(12.0), t.text2);
    let hit = Rect::from_min_max(pos2(head.right() - g.size().x - 8.0, head.top()), head.max);
    let resp = ui
        .interact(hit, ui.id().with("select-all"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let col = motion::lerp_color(t.text2, t.text, motion::hover(&resp));
    ui.painter().galley(
        pos2(head.right() - g.size().x, head.center().y - g.size().y / 2.0),
        g,
        col,
    );
    if resp.clicked() {
        for (i, _) in rows {
            picks.insert(*i, !all);
        }
    }
    ui.add_space(4.0);

    let w = ui.available_width();
    let cols = if w >= 500.0 { 2 } else { 1 };
    let row_h = 40.0;
    let n_rows = rows.len().div_ceil(cols);
    let (card, _) = ui.allocate_exact_size(vec2(w, n_rows as f32 * row_h + 8.0), Sense::hover());
    ui.painter().rect(
        card,
        CornerRadius::same(12),
        t.card,
        Stroke::new(1.0, t.border.gamma_multiply(0.7)),
        egui::StrokeKind::Inside,
    );
    let inner = card.shrink2(vec2(6.0, 4.0));
    let cell_w = inner.width() / cols as f32;
    for (k, (item, count)) in rows.iter().enumerate() {
        // Down the first column, then the second.
        let col = k / n_rows;
        let row = k % n_rows;
        let r = Rect::from_min_size(
            pos2(inner.left() + col as f32 * cell_w, inner.top() + row as f32 * row_h),
            vec2(cell_w, row_h),
        )
        .shrink2(vec2(2.0, 1.0));
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new(("pick-rect", *item)), r));
        let id = ui.id().with(("pick", item.title()));
        let resp = ui
            .interact(r, id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hov = motion::toggle(ui.ctx(), id.with("h"), ui.rect_contains_pointer(r), motion::MICRO);
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::same(8), motion::with_alpha(t.hover_wash(), hov));
        let on = picks.entry(*item).or_insert(true);
        let text_col = if *on { t.text } else { t.text3 };
        p.text(
            pos2(r.left() + 42.0, r.center().y),
            Align2::CENTER_CENTER,
            icon(*item),
            theme::regular(15.0),
            if *on { t.text2 } else { t.text3 },
        );
        p.text(
            pos2(r.left() + 58.0, r.center().y),
            Align2::LEFT_CENTER,
            tr(item.title()),
            theme::regular(13.0),
            text_col,
        );
        if !item.is_setting() {
            p.text(
                pos2(r.right() - 10.0, r.center().y),
                Align2::RIGHT_CENTER,
                count.to_string(),
                theme::regular(12.5),
                t.text3,
            );
        }
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    pos2(r.left() + 10.0, r.center().y - 12.0),
                    vec2(20.0, 24.0),
                ))
                .id_salt(("pick-box", item.title())),
        );
        let box_clicked = widgets::checkbox(&mut c, on, "").clicked();
        if resp.clicked() && !box_clicked {
            *on = !*on;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;
    use crate::settings::Cat;

    fn with_page<R>(d: &mut Driver, f: impl FnOnce(&mut Transfer, &mut App) -> R) -> R {
        let mut page = d.app.settings.take().expect("settings open");
        let mut x = page.transfer.take().unwrap_or_else(|| Transfer::new(&mut d.app));
        let r = f(&mut x, &mut d.app);
        page.transfer = Some(x);
        d.app.settings = Some(page);
        r
    }

    /// Runs frames until `f` says so.
    fn until(d: &mut Driver, other: Option<&mut Driver>, what: &str, f: impl Fn(&Transfer) -> bool) {
        let start = std::time::Instant::now();
        let mut other = other;
        loop {
            d.frame(Vec::new());
            if let Some(o) = other.as_deref_mut() {
                o.frame(Vec::new());
            }
            if f(d.app.settings.as_ref().unwrap().transfer.as_ref().unwrap()) {
                return;
            }
            assert!(start.elapsed().as_secs() < 30, "timed out waiting for: {what}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn seed(d: &mut Driver) {
        d.app.watchlists[0].name = "From the desktop".into();
        d.app.save_watchlists();
        d.app.layout_name = "Desktop layout".into();
        let dir = d.app.scripts_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("mine.pine"),
            "//@version=6\nindicator(\"Mine\")\nplot(close)\n",
        )
        .unwrap();
    }

    fn open_page(d: &mut Driver) {
        d.app.open_settings(Cat::Transfer);
        d.frame(Vec::new());
        d.frame(Vec::new());
    }

    #[test]
    fn the_page_shows_every_item_ticked_with_counts() {
        let mut d = Driver::new("transfer-page");
        seed(&mut d);
        open_page(&mut d);
        let texts = d.texts().join("\n");
        for item in Item::ALL {
            assert!(texts.contains(item.title()), "{} missing in {texts}", item.title());
        }
        assert!(!texts.contains("Send to another device"), "{texts}");
        assert!(texts.contains("Export"), "{texts}");
        with_page(&mut d, |x, _| {
            assert_eq!(x.selected().len(), Item::ALL.len(), "everything starts ticked");
            assert_eq!(x.counts[&Item::Scripts], 1);
            assert_eq!(x.counts[&Item::Watchlists], 1, "the starter list counts once saved");
            assert_eq!(x.counts[&Item::Layouts], 1, "the current layout counts once saved");
        });
    }

    #[test]
    fn export_file_import_file_end_to_end() {
        let mut from = Driver::new("transfer-file-from");
        seed(&mut from);
        open_page(&mut from);
        let out = from.dir.join("my-export"); // no extension: one is added
        with_page(&mut from, |x, app| {
            x.picks.insert(Item::Paper, false);
            x.export_to(app, out.clone());
        });
        until(&mut from, None, "the file to save", |x| x.saved.is_some());
        let file = out.with_extension(transfer::EXTENSION);
        assert!(file.exists());
        let m = transfer::read_manifest(&file).unwrap();
        assert!(!m.items.contains_key("paper"), "unticked stays out");
        assert!(m.items["scripts"] == 1);

        let mut to = Driver::new("transfer-file-to");
        open_page(&mut to);
        with_page(&mut to, |x, _| x.open_file(&file));
        to.frame(Vec::new());
        let texts = to.texts().join("\n");
        assert!(texts.contains("Import from my-export.opentern"), "{texts}");
        assert!(texts.contains("Import and restart"), "{texts}");
        assert!(texts.contains("Merge") && texts.contains("Replace"), "{texts}");
        assert!(!texts.contains("Paper accounts"), "only what's in the file: {texts}");

        // Replace asks more plainly.
        with_page(&mut to, |x, _| {
            if let Flow::Review(r) = &mut x.flow {
                r.mode = Mode::Replace;
            }
        });
        to.frame(Vec::new());
        assert!(to.texts().join("\n").contains("Replace and restart"));

        with_page(&mut to, |x, app| {
            let dir = x.dir.clone();
            let Flow::Review(r) = &mut x.flow else {
                panic!("no review")
            };
            Transfer::start_staging(r, &dir, &app.egui_ctx);
        });
        until(
            &mut to,
            None,
            "the import to be staged",
            |x| matches!(&x.flow, Flow::Review(r) if r.staging.is_none()),
        );
        assert!(to.app.updater.relaunching(), "the app restarts itself");
        // Until it does, it says so, and another press does nothing.
        let texts = to.texts().join("\n");
        assert!(texts.contains("Restarting"), "{texts}");
        press(&mut to, "Importing");
        to.frame(Vec::new());
        assert!(
            matches!(&to.app.settings.as_ref().unwrap().transfer.as_ref().unwrap().flow,
            Flow::Review(r) if r.staging.is_none() && r.restarting)
        );
        let dir = to.dir.clone();
        assert!(transfer::pending(&dir));

        // What the next start does.
        transfer::apply_pending(&dir);
        let reopened = Driver::open(dir.clone());
        assert_eq!(reopened.app.watchlists[0].name, "From the desktop");
        assert_eq!(reopened.app.layout_name, "Desktop layout");
        assert!(reopened.app.scripts_dir().join("mine.pine").exists());
        assert_eq!(reopened.app.script_files(), ["mine.pine"]);
        assert_eq!(
            reopened.app.notes.list.first().map(|n| n.title.as_str()),
            Some("Import finished"),
            "the app reports it once"
        );
        assert!(reopened.app.onboarding.is_none());
        drop(reopened);
        let again = Driver::open(dir);
        assert!(again.app.notes.list.is_empty(), "and only once");
    }

    fn press(d: &mut Driver, text: &str) {
        let r = d
            .text_rect(text)
            .unwrap_or_else(|| panic!("no {text:?} in {:?}", d.texts()));
        d.click(r.center());
        d.frame(Vec::new());
    }

    #[test]
    fn a_click_anywhere_on_a_row_toggles_it_once() {
        let mut d = Driver::new("transfer-rows");
        open_page(&mut d);
        let rect = |d: &Driver, item: Item| {
            d.app
                .egui_ctx
                .data(|x| x.get_temp::<Rect>(egui::Id::new(("pick-rect", item))))
                .expect("row drawn")
        };
        let on = |d: &Driver, item: Item| d.app.settings.as_ref().unwrap().transfer.as_ref().unwrap().picks[&item];
        let r = rect(&d, Item::Paper);
        assert!(on(&d, Item::Paper));
        // On the row's text.
        d.click(pos2(r.left() + 90.0, r.center().y));
        d.frame(Vec::new());
        assert!(!on(&d, Item::Paper), "the row turned it off");
        // On the box itself.
        d.click(pos2(r.left() + 18.0, r.center().y));
        d.frame(Vec::new());
        assert!(on(&d, Item::Paper), "the box turned it on, exactly once");
        // Its neighbours didn't move.
        assert!(Item::ALL.iter().all(|i| on(&d, *i)));
    }

    #[test]
    fn a_file_that_isnt_ours_says_so_and_stays_on_the_page() {
        let mut d = Driver::new("transfer-bad-file");
        open_page(&mut d);
        let bad = d.dir.join("holiday.opentern");
        std::fs::write(&bad, "photos").unwrap();
        with_page(&mut d, |x, _| x.open_file(&bad));
        d.frame(Vec::new());
        let texts = d.texts().join("\n");
        assert!(texts.contains("That isn't an Opentern export file."), "{texts}");
        assert!(texts.contains("Choose file"), "{texts}");
    }

    #[test]
    fn the_scripts_list_matches_the_editors() {
        // `core` has its own walk (it can't see `Lang`): same files.
        let mut d = Driver::new("transfer-scripts");
        let root = d.app.scripts_dir();
        std::fs::create_dir_all(root.join("sub/deep")).unwrap();
        std::fs::create_dir_all(root.join("__pycache__")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for f in [
            "a.pine",
            "b.py",
            "c.luau",
            "d.lua",
            "e.js",
            "f.ts",
            "sub/g.pine",
            "sub/deep/h.py",
            "notes.txt",
            "data.csv",
            "__pycache__/x.py",
            ".git/hook.py",
            ".hidden.pine",
        ] {
            std::fs::write(root.join(f), "x").unwrap();
        }
        let editor = d.app.script_files();
        open_page(&mut d);
        with_page(&mut d, |x, _| {
            assert_eq!(x.counts[&Item::Scripts], editor.len(), "{editor:?}");
        });
        let out = d.dir.join("scripts-only.opentern");
        transfer::export(&d.dir, &[Item::Scripts], &out).unwrap();
        let to = tempdir_near(&d);
        transfer::apply(&to, &out, &[Item::Scripts], Mode::Merge).unwrap();
        let (mut got, _) = crate::scripting::scan_scripts(&to.join("scripts"));
        got.sort();
        let mut want = editor;
        want.sort();
        assert_eq!(got, want);
    }

    fn tempdir_near(d: &Driver) -> PathBuf {
        let p = d
            .dir
            .with_file_name(format!("{}-to", d.dir.file_name().unwrap().to_string_lossy()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }
}
