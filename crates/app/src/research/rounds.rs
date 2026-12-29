//! Private rounds: what companies and funds raised in the US without a
//! public offering, from the SEC's Form D notices stored in the local
//! database (`opentern_data::form_d`). A row opens its filing.

use crate::app::App;
use crate::housing::{change_color, figure_card, percent, plain};
use crate::i18n::{nt, tr, trf, trm};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align2, CornerRadius, Rect, Sense, Ui, pos2, vec2};
use opentern_data::form_d::{self, Industry, Notice, Quarter};
use opentern_data::history::History;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum View {
    #[default]
    Companies,
    Funds,
    Industries,
}

const TABS: [(View, &str); 3] = [
    (View::Companies, nt!("Companies")),
    (View::Funds, nt!("Funds")),
    (View::Industries, nt!("By industry")),
];

const ROW: f32 = 30.0;

/// The newest stored quarter and the ones before it.
#[derive(Default)]
struct Data {
    quarters: Vec<Quarter>,
    companies: Vec<Notice>,
    funds: Vec<Notice>,
    industries: Vec<Industry>,
    /// Why the last download failed, if it did.
    error: Option<String>,
}

impl Data {
    fn read(path: &std::path::Path) -> Data {
        let h = match History::open_at(path) {
            Ok(h) => h,
            Err(e) => {
                return Data {
                    error: Some(e.to_string()),
                    ..Data::default()
                };
            }
        };
        let quarters = form_d::totals(&h);
        let error = h.sync_status(form_d::SOURCE).1;
        let Some(last) = quarters.last().map(|q| q.quarter.clone()) else {
            return Data {
                error,
                ..Data::default()
            };
        };
        Data {
            companies: form_d::notices(&h, &last, false),
            funds: form_d::notices(&h, &last, true),
            industries: form_d::industries(&h, &last),
            quarters,
            error,
        }
    }
}

/// The page's state for this launch.
#[derive(Default)]
pub struct Rounds {
    view: View,
    find: String,
    data: Data,
    read: Option<Instant>,
    reading: Option<Receiver<Data>>,
}

impl Rounds {
    /// Reads the database off the UI thread: on opening the page, then
    /// until the first download is in.
    fn refresh(&mut self, path: std::path::PathBuf, ctx: &egui::Context) {
        if let Some(rx) = &self.reading
            && let Ok(data) = rx.try_recv()
        {
            (self.data, self.read, self.reading) = (data, Some(Instant::now()), None);
        }
        let every = Duration::from_secs(if self.data.quarters.is_empty() { 5 } else { 600 });
        if self.reading.is_none() && self.read.is_none_or(|at| at.elapsed() >= every) {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            let spawned = std::thread::Builder::new().name("rounds-read".into()).spawn(move || {
                let _ = tx.send(Data::read(&path));
                ctx.request_repaint();
            });
            self.reading = spawned.is_ok().then_some(rx);
        }
        ctx.request_repaint_after(every);
    }
}

/// `2026q3` as people write it: `2026 Q3`.
fn quarter_name(q: &str) -> String {
    q.replace('q', " Q")
}

fn dollars(v: f64) -> String {
    format!("${}", crate::format::compact(v))
}

/// One column: its title, where it ends (or starts, for text), and
/// whether it's text.
type Column<'a> = (&'a str, f32, bool);

impl App {
    /// For screenshots: `OPENTERN_STILL=rounds[:<tab number>]`.
    pub(crate) fn rounds_still(&mut self, tab: &str) {
        self.open_research(super::Page::Rounds);
        if let Some((view, _)) = tab.parse::<usize>().ok().and_then(|i| TABS.get(i)) {
            self.research.rounds.view = *view;
        }
    }

    pub(crate) fn rounds_page(&mut self, ui: &mut Ui, t: &Theme) {
        let path = self.history_path();
        self.research.rounds.refresh(path, ui.ctx());
        let area = ui.max_rect().shrink2(vec2(28.0, 20.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.set_clip_rect(area.intersect(ui.clip_rect()));
        let ui = &mut child;
        ui.label(
            egui::RichText::new(tr("Private rounds"))
                .font(theme::semibold(24.0))
                .color(t.text),
        );
        ui.add_space(10.0);
        let state = &mut self.research.rounds;
        let Some(last) = state.data.quarters.last().cloned() else {
            ui.add_space(40.0);
            match &state.data.error {
                Some(e) if e == opentern_data::sec::REFUSED => {
                    w::empty_state(ui, t, ph::CLOUD_SLASH, &trm(e));
                    ui.vertical_centered(|ui| {
                        ui.set_max_width(420.0);
                        self.sec_contact(ui, t);
                    });
                }
                Some(e) => {
                    w::empty_state(ui, t, ph::WARNING, tr("The last download failed"));
                    ui.vertical_centered(|ui| ui.label(egui::RichText::new(trm(e)).color(t.text2).size(12.5)));
                }
                None => w::empty_state(ui, t, ph::HANDSHAKE, tr("Waiting for the first download")),
            }
            return;
        };
        cards(ui, t, &state.data, &last);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            w::segmented(ui, t, &mut state.view, &TABS.map(|(v, name)| (v, tr(name))));
            if state.view != View::Industries {
                ui.add_space(8.0);
                w::search_field(ui, t, &mut state.find, tr("Find a company, industry or place"), 260.0);
            }
        });
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(format!(
                "{} · SEC Form D · {}",
                quarter_name(&last.quarter),
                tr("New notices as filed, later sales not included")
            ))
            .color(t.text2)
            .size(12.0),
        );
        ui.add_space(6.0);
        if state.view == View::Industries {
            industries(ui, t, &state.data.industries);
            return;
        }
        let find = plain(state.find.trim());
        let shown: Vec<&Notice> = if state.view == View::Funds {
            &state.data.funds
        } else {
            &state.data.companies
        }
        .iter()
        .filter(|n| {
            find.is_empty()
                || [&n.issuer, &n.industry, &n.place]
                    .iter()
                    .any(|x| plain(x).contains(&find))
        })
        .collect();
        notices(ui, t, &shown, state.view);
    }
}

/// The quarter in figures, and the money raised each quarter.
fn cards(ui: &mut Ui, t: &Theme, data: &Data, last: &Quarter) {
    let before = form_d::year_before(&last.quarter).and_then(|q| data.quarters.iter().find(|x| x.quarter == q));
    let change = before
        .filter(|b| b.sold > 0.0)
        .map(|b| (last.sold / b.sold - 1.0) * 100.0);
    let gap = 12.0;
    let width = (ui.available_width() - gap * 3.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        figure_card(
            ui,
            t,
            width,
            (
                tr("Raised by companies"),
                &dollars(last.sold),
                &quarter_name(&last.quarter),
            ),
            t.text,
        );
        figure_card(
            ui,
            t,
            width,
            (
                tr("Against a year earlier"),
                &percent(change),
                &trf!("{n} rounds", n = crate::format::grouped(last.notices as f64, 0)),
            ),
            change_color(t, change),
        );
        if let Some(top) = data.industries.first() {
            figure_card(
                ui,
                t,
                width,
                (tr("Largest industry"), &dollars(top.sold), &top.name),
                t.text,
            );
        }
        let (rect, _) = ui.allocate_exact_size(vec2(width, 74.0), Sense::hover());
        bars(ui, t, rect, &data.quarters);
    });
}

/// Money raised by companies each stored quarter; hovering a bar names it.
fn bars(ui: &Ui, t: &Theme, rect: Rect, quarters: &[Quarter]) {
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, CornerRadius::same(10), t.card);
    p.text(
        rect.left_top() + vec2(14.0, 12.0),
        Align2::LEFT_TOP,
        tr("Raised each quarter"),
        theme::regular(11.5),
        t.text2,
    );
    let plot = Rect::from_min_max(rect.min + vec2(14.0, 30.0), rect.max - vec2(14.0, 10.0));
    let recent = &quarters[quarters.len().saturating_sub(8)..];
    let top = recent.iter().map(|q| q.sold).fold(0.0, f64::max);
    if top <= 0.0 {
        return;
    }
    let step = plot.width() / recent.len() as f32;
    for (i, q) in recent.iter().enumerate() {
        let left = plot.left() + step * i as f32;
        let slot = Rect::from_min_max(pos2(left, plot.top()), pos2(left + step, plot.bottom()));
        let resp = ui.interact(slot, ui.id().with(("round-bar", i)), Sense::hover());
        let height = (plot.height() * (q.sold / top) as f32).max(1.0);
        let bar = Rect::from_min_max(
            pos2(left + 2.0, plot.bottom() - height),
            pos2(left + step - 2.0, plot.bottom()),
        );
        let on = i + 1 == recent.len() || resp.hovered();
        p.rect_filled(bar, CornerRadius::same(2), if on { t.accent } else { t.text3 });
        resp.on_hover_text(format!("{} · {}", quarter_name(&q.quarter), dollars(q.sold)));
    }
}

fn header(ui: &mut Ui, t: &Theme, width: f32, columns: &[Column<'_>]) {
    let (head, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    for (title, x, text) in columns {
        let align = if *text {
            Align2::LEFT_CENTER
        } else {
            Align2::RIGHT_CENTER
        };
        ui.painter().text(
            pos2(head.left() + x, head.center().y),
            align,
            title,
            theme::medium(12.0),
            t.text3,
        );
    }
    w::hdivider(ui, t, width);
    ui.spacing_mut().item_spacing.y = 0.0;
}

/// Paints a row's cells, each text one kept clear of the next column.
fn cells(ui: &Ui, rect: Rect, columns: &[Column<'_>], values: &[(String, egui::Color32)]) {
    for (i, ((_, x, text), (value, color))) in columns.iter().zip(values).enumerate() {
        let p = if *text {
            // Up to the next text column, or short of the figures.
            let end = match columns.get(i + 1) {
                Some((_, next, true)) => *next - 8.0,
                Some((_, next, false)) => *next - rect.width() * 0.10,
                None => rect.width(),
            };
            let clip = Rect::from_min_max(rect.min, pos2(rect.left() + end, rect.bottom()));
            ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()))
        } else {
            ui.painter().clone()
        };
        let align = if *text {
            Align2::LEFT_CENTER
        } else {
            Align2::RIGHT_CENTER
        };
        p.text(
            pos2(rect.left() + x, rect.center().y),
            align,
            value,
            theme::regular(13.0),
            *color,
        );
    }
}

fn notices(ui: &mut Ui, t: &Theme, shown: &[&Notice], view: View) {
    let width = ui.available_width();
    let mut columns = vec![
        (tr("Name"), 10.0, true),
        (tr("Industry"), width * 0.32, true),
        (tr("Place"), width * 0.49, true),
        (tr("Raised"), width * 0.71, false),
        (tr("Offering"), width * 0.845, false),
        (tr("Investors"), width - 16.0, false),
    ];
    // Beside the watchlist on a small window, the place gives way.
    let narrow = width < 640.0;
    if narrow {
        columns.remove(2);
    }
    header(ui, t, width, &columns);
    if shown.is_empty() {
        w::empty_state(ui, t, ph::MAGNIFYING_GLASS, tr("No rounds match"));
    }
    egui::ScrollArea::vertical()
        .id_salt(("rounds", view as u8))
        .auto_shrink([false; 2])
        .show_rows(ui, ROW, shown.len(), |ui, range| {
            for n in &shown[range] {
                let (rect, resp) = ui.allocate_exact_size(vec2(width, ROW), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(6), t.hover_wash());
                }
                // A filing with nothing sold yet is a round just opened.
                let sold = if n.sold > 0.0 { dollars(n.sold) } else { "—".into() };
                let mut values = vec![
                    (n.issuer.clone(), t.text),
                    (n.industry.clone(), t.text2),
                    (n.place.clone(), t.text2),
                    (sold, t.text),
                    (n.offered.map_or_else(|| tr("Indefinite").to_string(), dollars), t.text2),
                    (crate::format::grouped(n.investors as f64, 0), t.text2),
                ];
                if narrow {
                    values.remove(2);
                }
                cells(ui, rect, &columns, &values);
                let resp = resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(trf!("Filed {date}: open it on the SEC's site", date = n.filed.clone()));
                if resp.clicked() {
                    crate::app::open_url(&n.url());
                }
            }
        });
}

fn industries(ui: &mut Ui, t: &Theme, rows: &[Industry]) {
    let width = ui.available_width();
    let columns = [
        (tr("Industry"), 10.0, true),
        (tr("Rounds"), width * 0.46, false),
        (tr("Raised"), width * 0.62, false),
        (tr("1 year"), width * 0.78, false),
    ];
    header(ui, t, width, &columns);
    let top = rows.iter().map(|r| r.sold).fold(0.0, f64::max).max(1.0);
    egui::ScrollArea::vertical()
        .id_salt("round-industries")
        .auto_shrink([false; 2])
        .show_rows(ui, ROW, rows.len(), |ui, range| {
            for r in &rows[range] {
                let (rect, _) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
                let change = r.year_ago.filter(|y| *y > 0.0).map(|y| (r.sold / y - 1.0) * 100.0);
                let values = [
                    (r.name.clone(), t.text),
                    (crate::format::grouped(r.notices as f64, 0), t.text2),
                    (dollars(r.sold), t.text),
                    (percent(change), change_color(t, change)),
                ];
                cells(ui, rect, &columns, &values);
                let room = width * 0.18;
                let bar = Rect::from_min_size(
                    pos2(rect.left() + width * 0.81, rect.center().y - 4.0),
                    vec2((room * (r.sold / top) as f32).max(1.0), 8.0),
                );
                ui.painter().rect_filled(bar, CornerRadius::same(2), t.accent);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_shows_the_newest_quarter() {
        let dir = std::env::temp_dir().join(format!("opendesk-rounds-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut h = History::open_at(&dir.join("history.db")).unwrap();
        form_d::sample(&mut h, &["2025q3", "2026q3"]).unwrap();
        let mut d = crate::drive::Driver::new("rounds");
        d.app.rounds_still("");
        assert_eq!(d.app.research.page, crate::research::Page::Rounds);
        d.app.research.rounds.data = Data {
            quarters: form_d::totals(&h),
            companies: form_d::notices(&h, "2026q3", false),
            funds: form_d::notices(&h, "2026q3", true),
            industries: form_d::industries(&h, "2026q3"),
            error: None,
        };
        d.app.research.rounds.read = Some(Instant::now());
        let texts = d.texts();
        for want in ["Sample Company 1", "2026 Q3", "30 rounds", "$50M"] {
            assert!(texts.iter().any(|x| x.contains(want)), "{want} in {texts:?}");
        }
        d.app.research.rounds.find = "sample company 3".into();
        let texts = d.texts();
        assert!(texts.iter().any(|x| x == "Sample Company 3"));
        assert!(!texts.iter().any(|x| x == "Sample Company 1"));
        d.app.research.rounds.view = View::Industries;
        assert!(d.texts().iter().any(|x| x == "Biotechnology"));
    }
}
