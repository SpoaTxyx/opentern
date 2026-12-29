//! The news page: official headlines (the Fed, the ECB, Spain's CNMV) by
//! day, newest first. A click opens the publisher's page; the text is
//! never copied here. `headlines` gives another page the top few.

use super::clipped;
use crate::app::App;
use crate::i18n::{nt, tr};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, Layout, Rect, Sense, Ui, pos2, vec2};
use opentern_data::history::History;
use opentern_data::official_news::{Item, Kind, Outlet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BAR_H: f32 = 44.0;
const DAY_H: f32 = 34.0;
const ROW_H: f32 = 46.0;
/// Past this a headline is hard to follow across the page.
const WIDEST: f32 = 1100.0;
/// How many headlines the page holds.
const KEEP: usize = 1500;
/// How often an open page looks for new ones, and until there are any.
const CHECK: Duration = Duration::from_secs(20);
const CHECK_EMPTY: Duration = Duration::from_secs(4);

#[derive(Default)]
pub struct News {
    /// Whose headlines; `None` for everyone's.
    pub outlet: Option<Outlet>,
    /// Shows companies' daily buyback notices too.
    pub buybacks: bool,
    pub find: String,
    pub items: Option<Arc<Vec<Item>>>,
    slot: Arc<Mutex<Option<Vec<Item>>>>,
    reading: Arc<AtomicBool>,
    checked: Option<Instant>,
}

fn outlet_name(o: Outlet) -> &'static str {
    match o {
        Outlet::Fed => nt!("Federal Reserve"),
        Outlet::Ecb => nt!("ECB"),
        Outlet::Cnmv => "CNMV",
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Press => nt!("Press release"),
        Kind::Speech => nt!("Speech"),
        Kind::Interview => nt!("Interview"),
        Kind::Inside => nt!("Inside information"),
        Kind::Company => nt!("Relevant information"),
    }
}

impl News {
    fn shows(&self, i: &Item) -> bool {
        let find = self.find.trim().to_lowercase();
        self.outlet.is_none_or(|o| o == i.outlet)
            && (self.buybacks || !i.routine())
            && (find.is_empty()
                || [&i.who, &i.title, &i.topic]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&find)))
    }

    /// The newest `n` worth a place on a summary: no buyback notices.
    pub fn headlines(&self, n: usize) -> Vec<Item> {
        let all = self.items.as_deref().map(Vec::as_slice).unwrap_or_default();
        all.iter().filter(|i| !i.routine()).take(n).cloned().collect()
    }
}

/// "Today", "Yesterday" or the date.
fn day_name(day: jiff::civil::Date, today: jiff::civil::Date) -> String {
    if day == today {
        return tr("Today").into();
    }
    if today.yesterday().is_ok_and(|y| y == day) {
        return tr("Yesterday").into();
    }
    match day.to_zoned(jiff::tz::TimeZone::UTC) {
        Ok(z) => crate::i18n::date(&z, "%-d %b %Y"),
        Err(_) => day.to_string(),
    }
}

fn local(ms: i64) -> Option<jiff::Zoned> {
    let ts = jiff::Timestamp::from_millisecond(ms).ok()?;
    Some(ts.to_zoned(jiff::tz::TimeZone::system()))
}

/// One headline in `r`: its time, the headline, and who says it about
/// whom. `dated` gives the day instead of the time when it isn't today's
/// (a list with no day over it). True when it was clicked.
pub(crate) fn headline(ui: &mut Ui, t: &Theme, r: Rect, i: &Item, dated: bool) -> bool {
    let resp = ui
        .interact(r, ui.id().with(("headline", i.outlet, &i.key)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(
        r,
        6,
        crate::motion::with_alpha(t.hover_wash(), crate::motion::hover(&resp)),
    );
    let (y1, y2) = (r.top() + 15.0, r.top() + 32.0);
    if let Some(z) = local(i.time) {
        ui.painter().text(
            pos2(r.left() + 12.0, y1),
            Align2::LEFT_CENTER,
            if dated && z.date() != jiff::Zoned::now().date() {
                crate::i18n::date(&z, "%-d %b")
            } else {
                z.strftime("%H:%M").to_string()
            },
            theme::regular(12.0),
            t.text3,
        );
    }
    let x = r.left() + 62.0;
    let room = r.right() - 12.0 - x;
    let cut = clipped(
        ui,
        pos2(x, y1),
        Align2::LEFT_CENTER,
        &i.title,
        theme::medium(13.0),
        t.text,
        room,
    );
    // Inside information can move the price: it stands out.
    let mut at = x;
    if i.kind == Kind::Inside {
        let g = ui
            .painter()
            .layout_no_wrap(tr(kind_name(i.kind)).into(), theme::medium(11.0), t.accent_ink());
        let tag = Rect::from_min_size(pos2(at, y2 - 8.0), vec2(g.size().x + 12.0, 16.0));
        ui.painter().rect_filled(tag, 5, t.accent_soft());
        ui.painter().galley(tag.center() - g.size() / 2.0, g, t.accent_ink());
        at = tag.right() + 7.0;
    }
    let about = match i.kind {
        Kind::Inside => format!("{} · {}", tr(outlet_name(i.outlet)), i.who),
        Kind::Company => format!("{} · {} · {}", tr(outlet_name(i.outlet)), i.who, i.topic),
        Kind::Press | Kind::Speech | Kind::Interview => {
            format!("{} · {}", tr(outlet_name(i.outlet)), tr(kind_name(i.kind)))
        }
    };
    let cut2 = clipped(
        ui,
        pos2(at, y2),
        Align2::LEFT_CENTER,
        &about,
        theme::regular(11.5),
        t.text3,
        r.right() - 12.0 - at,
    );
    if cut || cut2 {
        let mut whole = i.title.clone();
        if cut2 {
            whole = format!("{whole}\n{about}");
        }
        return resp.on_hover_text(whole).clicked();
    }
    resp.clicked()
}

impl App {
    /// Takes what the background read left, and asks for another now and
    /// then. Any page showing headlines calls it.
    pub(crate) fn news_poll(&mut self, ctx: &egui::Context) {
        let n = &mut self.research.news;
        if let Some(v) = n.slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
            n.items = Some(Arc::new(v));
        }
        let every = if n.items.as_ref().is_some_and(|v| !v.is_empty()) {
            CHECK
        } else {
            CHECK_EMPTY
        };
        ctx.request_repaint_after(every);
        if n.checked.is_some_and(|at| at.elapsed() < every) || n.reading.swap(true, Ordering::AcqRel) {
            return;
        }
        n.checked = Some(Instant::now());
        let (slot, reading) = (n.slot.clone(), n.reading.clone());
        let (path, ctx) = (self.history_path(), ctx.clone());
        let spawned = std::thread::Builder::new().name("news-read".into()).spawn(move || {
            if let Ok(h) = History::open_at(&path) {
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(h.news(KEEP));
            }
            reading.store(false, Ordering::Release);
            ctx.request_repaint();
        });
        if spawned.is_err() {
            self.research.news.reading.store(false, Ordering::Release);
        }
    }

    pub(super) fn news_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.news_poll(ui.ctx());
        let area = ui.max_rect();
        let bar = Rect::from_min_size(area.min, vec2(area.width(), BAR_H));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(bar.intersect(ui.clip_rect()));
        self.news_bar(&mut c, t);

        let body = Rect::from_min_max(pos2(area.left() + 10.0, bar.bottom()), area.max);
        let Some(items) = self.research.news.items.clone() else {
            ui.put(
                Rect::from_center_size(body.center(), vec2(30.0, 30.0)),
                egui::Spinner::new().size(22.0).color(t.text3),
            );
            return;
        };
        let shown: Vec<&Item> = items.iter().filter(|i| self.research.news.shows(i)).collect();
        let mut open = None;
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        egui::ScrollArea::vertical()
            .id_salt(("research-news", self.research.news.outlet))
            .auto_shrink([false; 2])
            .show(&mut c, |ui| {
                if shown.is_empty() {
                    ui.add_space(body.height() * 0.3);
                    w::empty_state(ui, t, ph::NEWSPAPER, tr("No headlines right now."));
                    return;
                }
                let width = (ui.available_width() - 10.0).min(WIDEST);
                let top = ui.cursor().min;
                let today = jiff::Zoned::now().date();
                let (mut y, mut last) = (top.y, None);
                for i in shown {
                    let day = local(i.time).map(|z| z.date());
                    if day != last {
                        last = day;
                        if let Some(d) = day {
                            ui.painter().text(
                                pos2(top.x + 12.0, y + DAY_H - 12.0),
                                Align2::LEFT_CENTER,
                                day_name(d, today),
                                theme::semibold(13.0),
                                t.text2,
                            );
                        }
                        y += DAY_H;
                    }
                    let r = Rect::from_min_size(pos2(top.x, y), vec2(width, ROW_H));
                    y += ROW_H;
                    if ui.is_rect_visible(r) && headline(ui, t, r, i, false) {
                        open = Some(i.link.clone());
                    }
                }
                ui.allocate_rect(Rect::from_min_size(top, vec2(width, y - top.y + 10.0)), Sense::hover());
            });
        if let Some(link) = open {
            crate::app::open_url(&link);
        }
    }

    fn news_bar(&mut self, ui: &mut Ui, t: &Theme) {
        let n = &mut self.research.news;
        let mut tabs = vec![(None, tr("All"))];
        tabs.extend(Outlet::ALL.map(|o| (Some(o), tr(outlet_name(o)))));
        let room = ui.available_width() - 330.0;
        super::tabs_or_menu(ui, t, "news-outlet", &mut n.outlet, &tabs, room);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.available_width() > 150.0 {
                w::search_field(ui, t, &mut n.find, tr("Search headlines"), 170.0);
            }
            ui.add_space(6.0);
            w::checkbox(ui, &mut n.buybacks, tr("Buybacks"));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(outlet: Outlet, who: &str, topic: &str) -> Item {
        Item {
            key: format!("{who}{topic}"),
            outlet,
            kind: Kind::Company,
            who: who.into(),
            title: "T".into(),
            topic: topic.into(),
            link: "https://example.com".into(),
            time: 0,
        }
    }

    #[test]
    fn filters_and_top_headlines() {
        let mut n = News {
            items: Some(Arc::new(vec![
                item(Outlet::Cnmv, "Uno", "Programas de recompra de acciones"),
                item(Outlet::Cnmv, "Dos", "Dividendos"),
                item(Outlet::Fed, "", ""),
            ])),
            ..Default::default()
        };
        let count = |n: &News| n.items.as_ref().unwrap().iter().filter(|i| n.shows(i)).count();
        assert_eq!(count(&n), 2);
        n.buybacks = true;
        assert_eq!(count(&n), 3);
        n.outlet = Some(Outlet::Cnmv);
        n.find = " dividendos".into();
        assert_eq!(count(&n), 1);
        let top = n.headlines(1);
        assert_eq!(top[0].who, "Dos");
    }

    #[test]
    fn days_are_named() {
        let d = jiff::civil::date(2026, 3, 1);
        assert_eq!(day_name(d, d), "Today");
        assert_eq!(day_name(jiff::civil::date(2026, 2, 28), d), "Yesterday");
    }
}
