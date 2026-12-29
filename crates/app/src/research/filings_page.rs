//! A US company's executives, directors and largest owners: what they've
//! bought and sold of its stock in the market in the last year, and the
//! company's latest filings (`opentern_data::filings`).

use super::card;
use super::company_page::{CONTACT, name_line};
use super::curve_page::nice_step;
use crate::app::App;
use crate::i18n::{nt, tr, trf};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align2, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_data::company::{self, Company};
use opentern_data::filings::{self, Filing, Filings, Trade};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

const GAP: f32 = 12.0;
const HEAD_H: f32 = 34.0;
const ROW_H: f32 = 28.0;
const CHART_H: f32 = 270.0;

type Answer = (u64, Result<Arc<Filings>, String>);

#[derive(Default)]
pub struct State {
    /// The company shown or asked for (its SEC number), and its filings.
    of: Option<u64>,
    got: Option<Result<Arc<Filings>, String>>,
    slot: Arc<Mutex<Option<Answer>>>,
}

/// "COOK TIMOTHY D" as people write it: capitals only at the start.
pub(crate) fn person(s: &str) -> String {
    if s.chars().any(char::is_lowercase) {
        return s.to_string();
    }
    let mut start = true;
    s.chars()
        .map(|c| {
            let out = if start { c } else { c.to_lowercase().next().unwrap_or(c) };
            start = !c.is_alphanumeric();
            out
        })
        .collect()
}

/// What they are in the company. A post is as filed, in English.
pub(crate) fn role(x: &Trade) -> String {
    // What some write in the box when the post is in a note.
    let given = x.title.trim();
    if !given.is_empty() && !given.eq_ignore_ascii_case("see remarks") {
        return given.to_string();
    }
    if x.director {
        tr("Director").to_string()
    } else if x.owner {
        tr("Owns over 10%").to_string()
    } else {
        tr("Executive").to_string()
    }
}

/// What a filing is, in plain words: its form, and an 8-K's subject.
pub(crate) fn about(f: &Filing) -> String {
    let form = match f.form.as_str() {
        "8-K" => {
            let subject = |code: &str| {
                Some(match code {
                    "1.01" => nt!("New important contract"),
                    "1.02" => nt!("Important contract ended"),
                    "1.03" => nt!("Bankruptcy"),
                    "1.05" => nt!("Cyberattack"),
                    "2.01" => nt!("Bought or sold a business"),
                    "2.02" => nt!("Results"),
                    "2.03" => nt!("New debt"),
                    "2.04" => nt!("Debt called in early"),
                    "2.05" => nt!("Closures or layoffs"),
                    "2.06" => nt!("Assets written down"),
                    "3.01" => nt!("Delisting notice"),
                    "3.02" => nt!("New shares sold"),
                    "4.01" => nt!("Change of auditor"),
                    "4.02" => nt!("Past accounts can't be relied on"),
                    "5.01" => nt!("Change of control"),
                    "5.02" => nt!("Changes in executives or directors"),
                    "5.03" => nt!("Changes in its bylaws"),
                    "5.07" => nt!("Shareholders' vote"),
                    "7.01" | "8.01" => nt!("Announcement"),
                    _ => return None,
                })
            };
            let mut all: Vec<&str> = Vec::new();
            for s in f.items.split(',').filter_map(|c| subject(c.trim())).map(tr) {
                if !all.contains(&s) {
                    all.push(s);
                }
            }
            if all.is_empty() {
                all.push(tr("Announcement"));
            }
            return all.join(", ");
        }
        "10-K" | "20-F" | "40-F" => nt!("Annual report"),
        "10-Q" => nt!("Quarterly report"),
        "6-K" => nt!("Announcement"),
        "DEF 14A" => nt!("Shareholders' meeting and executives' pay"),
        "S-1" => nt!("New shares registered"),
        "S-4" => nt!("Merger or exchange of shares"),
        "SC 13D" | "SCHEDULE 13D" => nt!("Someone holds over 5%"),
        "SC TO-T" => nt!("Takeover bid"),
        "NT 10-K" | "NT 10-Q" => nt!("Its accounts will be late"),
        _ => return f.form.clone(),
    };
    tr(form).to_string()
}

pub(crate) fn dollars(v: f64) -> String {
    format!("${}", crate::format::compact(v))
}

/// Bought and sold in dollars by month, the twelve up to `last`
/// ("2026-12"), oldest first.
fn months(trades: &[Trade], last: &str) -> Vec<(String, f64, f64)> {
    let mut out = Vec::new();
    let Some((mut y, mut m)) = last
        .split_once('-')
        .and_then(|(y, m)| Some((y.parse::<i32>().ok()?, m.parse::<i32>().ok()?)))
    else {
        return out;
    };
    for _ in 0..12 {
        let key = format!("{y:04}-{m:02}");
        let of = |buy: bool| -> f64 {
            trades
                .iter()
                .filter(|t| t.date.starts_with(&key) && (t.shares > 0.0) == buy)
                .map(|t| t.amount().abs())
                .sum()
        };
        out.push((key.clone(), of(true), of(false)));
        (y, m) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
    }
    out.reverse();
    out
}

impl App {
    /// Asks for the company's filings; false while there's nothing to
    /// show, with the wait or the reason drawn.
    pub(super) fn filings_ready(&mut self, ui: &mut Ui, t: &Theme, c: &Company) -> bool {
        let s = &mut self.research.company.filings;
        if let Some((cik, r)) = s.slot.lock().unwrap_or_else(|e| e.into_inner()).take()
            && s.of == Some(cik)
        {
            s.got = Some(r);
        }
        if s.of != Some(c.cik) {
            self.filings_ask(ui.ctx(), c.cik);
        }
        match self.research.company.filings.got.clone() {
            Some(Ok(_)) => true,
            Some(Err(e)) => {
                if self.company_error(ui, t, &e) {
                    self.filings_ask(ui.ctx(), c.cik);
                }
                false
            }
            None => {
                let at = Rect::from_center_size(ui.max_rect().center(), vec2(30.0, 30.0));
                ui.put(at, egui::Spinner::new().size(22.0).color(t.text3));
                false
            }
        }
    }

    fn filings_ask(&mut self, ctx: &egui::Context, cik: u64) {
        let contact = self.store.value(CONTACT);
        let home = self.history_path();
        let dir = company::folder(home.parent().unwrap_or(std::path::Path::new(".")));
        let s = &mut self.research.company.filings;
        (s.of, s.got) = (Some(cik), None);
        let (slot, ctx, demo) = (s.slot.clone(), ctx.clone(), self.demo);
        let _ = std::thread::Builder::new().name("sec-filings".into()).spawn(move || {
            let r = filings::load(&dir, cik, contact.as_deref(), demo);
            let r = r.map(Arc::new).map_err(|e| e.to_string());
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some((cik, r));
            ctx.request_repaint();
        });
    }

    pub(super) fn filings_body(&mut self, ui: &mut Ui, t: &Theme, c: &Company) {
        let Some(Ok(f)) = self.research.company.filings.got.clone() else {
            return;
        };
        let width = ui.available_width() - 10.0;
        let top = ui.cursor().min;
        name_line(ui, t, top, c);
        let mut y = top.y + 38.0;

        let sum = |of: &dyn Fn(&&Trade) -> bool| -> f64 { f.trades.iter().filter(of).map(|x| x.amount().abs()).sum() };
        let (bought, sold) = (sum(&|x| x.shares > 0.0), sum(&|x| x.shares < 0.0));
        let planned = sum(&|x| x.shares < 0.0 && x.planned);
        let people = |buy: bool| {
            let names: BTreeSet<&str> = f
                .trades
                .iter()
                .filter(|x| (x.shares > 0.0) == buy)
                .map(|x| x.who.as_str())
                .collect();
            names.len()
        };
        let figures: [super::Figure; 4] = [
            (
                tr("Bought in the market"),
                dollars(bought),
                if bought > 0.0 { t.pos } else { t.text },
                nt!(
                    "With their own money, by executives, directors and owners of over 10%. Shares given as pay don't count"
                ),
            ),
            (
                tr("Sold in the market"),
                dollars(sold),
                if sold > 0.0 { t.neg } else { t.text },
                nt!("Sales to pay taxes on shares given as pay don't count"),
            ),
            (
                tr("People buying and selling"),
                format!("{} / {}", people(true), people(false)),
                t.text,
                "",
            ),
            (
                tr("Sales arranged in advance"),
                if sold > 0.0 {
                    format!("{:.0}%", planned / sold * 100.0)
                } else {
                    "—".into()
                },
                t.text,
                nt!("Set up months before by a fixed plan, so they say less about what the seller thinks now"),
            ),
        ];
        y = super::figures(ui, t, pos2(top.x, y), width, &figures) + GAP;

        let side = width > 760.0;
        let w1 = if side { ((width - GAP) * 0.55).round() } else { width };
        let r = Rect::from_min_size(pos2(top.x, y), vec2(w1, CHART_H));
        let last = opentern_data::history::today_utc(opentern_data::provider_now_ms());
        month_chart(ui, t, r, &months(&f.trades, &last[..7]), &f.since);
        let r = if side {
            Rect::from_min_size(pos2(r.right() + GAP, y), vec2(width - w1 - GAP, CHART_H))
        } else {
            r.translate(vec2(0.0, CHART_H + GAP))
        };
        latest(ui, t, r, &f.latest);
        y = r.bottom() + GAP;

        y = trades_table(ui, t, pos2(top.x, y), width, &f) + GAP;
        let mut foot = trf!("Source: SEC EDGAR, since {}.", super::day(&f.since));
        if f.unread > 0 {
            foot = format!("{foot} {}", trf!("Notices that couldn't be read: {}.", f.unread));
        }
        ui.painter().text(
            pos2(top.x + 4.0, y + 4.0),
            Align2::LEFT_CENTER,
            foot,
            theme::regular(11.5),
            if f.unread > 0 { t.warn } else { t.text3 },
        );
        y += 24.0;
        ui.allocate_rect(Rect::from_min_max(top, pos2(top.x + width, y)), Sense::hover());
    }
}

fn title(ui: &Ui, t: &Theme, r: Rect, s: &str) {
    let at = pos2(r.left() + 14.0, r.top() + HEAD_H / 2.0 + 1.0);
    ui.painter()
        .text(at, Align2::LEFT_CENTER, s, theme::semibold(13.0), t.text);
}

/// Purchases above the line and sales below it, by month.
fn month_chart(ui: &mut Ui, t: &Theme, r: Rect, m: &[(String, f64, f64)], since: &str) {
    card(ui, t, r);
    title(ui, t, r, tr("Purchases and sales by month"));
    let resp = ui.interact(r, ui.id().with("filings-months"), Sense::hover());
    let p = ui.painter().clone();
    let plot = Rect::from_min_max(
        pos2(r.left() + 58.0, r.top() + HEAD_H + 10.0),
        pos2(r.right() - 14.0, r.bottom() - 28.0),
    );
    let (up, down) = m.iter().fold((0.0f64, 0.0f64), |(a, b), x| (a.max(x.1), b.max(x.2)));
    if up + down <= 0.0 {
        p.text(
            plot.center(),
            Align2::CENTER_CENTER,
            tr("Nobody has bought or sold"),
            theme::regular(12.5),
            t.text3,
        );
        return;
    }
    let step = nice_step(up + down, 4.0);
    let (hi, lo) = ((up / step).ceil() * step, (down / step).ceil() * step);
    let fy = |v: f64| plot.top() + plot.height() * ((hi - v) / (hi + lo)) as f32;
    let mut v = -lo;
    while v <= hi + step * 0.01 {
        let zero = v.abs() < step * 0.01;
        p.line_segment(
            [pos2(plot.left(), fy(v)), pos2(plot.right(), fy(v))],
            Stroke::new(1.0, if zero { t.text3 } else { t.border }),
        );
        p.text(
            pos2(plot.left() - 8.0, fy(v)),
            Align2::RIGHT_CENTER,
            dollars(if zero { 0.0 } else { v.abs() }),
            theme::regular(11.0),
            t.text3,
        );
        v += step;
    }
    let slot = plot.width() / m.len().max(1) as f32;
    let name = |key: &str| {
        format!("{key}-01")
            .parse::<jiff::civil::Date>()
            .and_then(|d| d.to_zoned(jiff::tz::TimeZone::UTC))
            .map(|z| crate::i18n::date(&z, "%b"))
            .unwrap_or_default()
    };
    let over = resp
        .hover_pos()
        .filter(|h| plot.expand2(vec2(0.0, 10.0)).contains(*h))
        .map(|h| (((h.x - plot.left()) / slot) as usize).min(m.len() - 1));
    let every = if slot < 34.0 { 2 } else { 1 };
    for (i, (key, buy, sell)) in m.iter().enumerate() {
        let x = plot.left() + slot * (i as f32 + 0.5);
        if over == Some(i) {
            let band = Rect::from_center_size(pos2(x, plot.center().y), vec2(slot, plot.height()));
            p.rect_filled(band, 0, t.hover_wash());
        }
        let half = (slot * 0.3).min(16.0);
        for (v, col) in [(*buy, t.pos), (-*sell, t.neg)] {
            if v != 0.0 {
                let bar = Rect::from_two_pos(pos2(x - half, fy(v)), pos2(x + half, fy(0.0)));
                p.rect_filled(bar, 1, col);
            }
        }
        // A month before the notices that were read isn't an empty one.
        let known = key.as_str() >= &since[..7];
        if (m.len() - 1 - i).is_multiple_of(every) {
            p.text(
                pos2(x, plot.bottom() + 14.0),
                Align2::CENTER_CENTER,
                if known { name(key) } else { "—".into() },
                theme::regular(11.0),
                t.text3,
            );
        }
    }
    if let Some((key, buy, sell)) = over.and_then(|i| m.get(i)) {
        resp.on_hover_text_at_pointer(format!(
            "{} {}\n{}: {}\n{}: {}",
            name(key),
            &key[..4],
            tr("Purchases"),
            dollars(*buy),
            tr("Sales"),
            dollars(*sell)
        ));
    }
}

/// The company's own filings, newest first; a click opens one in the
/// browser.
fn latest(ui: &mut Ui, t: &Theme, r: Rect, all: &[Filing]) {
    card(ui, t, r);
    title(ui, t, r, tr("Latest filings"));
    let p = ui.painter().clone();
    let inner = Rect::from_min_max(pos2(r.left() + 1.0, r.top() + HEAD_H), r.max - vec2(1.0, 6.0));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    c.set_clip_rect(inner.intersect(ui.clip_rect()));
    c.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .id_salt("filings-latest")
        .auto_shrink([false; 2])
        .show(&mut c, |ui| {
            for (i, f) in all.iter().enumerate() {
                let (line, resp) = ui.allocate_exact_size(vec2(inner.width(), ROW_H), Sense::click());
                let p = p.with_clip_rect(ui.clip_rect());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.hovered() {
                    p.rect_filled(line, 0, t.hover_wash());
                }
                let y = line.center().y;
                p.text(
                    pos2(line.left() + 13.0, y),
                    Align2::LEFT_CENTER,
                    super::day(&f.date),
                    theme::regular(12.5),
                    t.text2,
                );
                let at = pos2(line.left() + 108.0, y);
                let max = line.width() - 108.0 - 74.0;
                let text = about(f);
                let cut = super::clipped(ui, at, Align2::LEFT_CENTER, &text, theme::medium(12.5), t.text, max);
                p.text(
                    pos2(line.right() - 13.0, y),
                    Align2::RIGHT_CENTER,
                    &f.form,
                    theme::regular(11.5),
                    t.text3,
                );
                let clicked = resp.clicked();
                if cut {
                    resp.on_hover_text(text);
                }
                if clicked {
                    crate::app::open_url(&all[i].url);
                }
            }
        });
}

/// Every purchase and sale, newest first; a click opens its notice.
fn trades_table(ui: &mut Ui, t: &Theme, at: Pos2, width: f32, f: &Filings) -> f32 {
    let r = Rect::from_min_size(at, vec2(width, HEAD_H + f.trades.len().max(1) as f32 * ROW_H + 8.0));
    card(ui, t, r);
    let p = ui.painter().clone();
    let right = r.right() - 14.0;
    let step = ((width - 440.0) / 3.0).clamp(76.0, 130.0);
    let x = |i: usize| right - step * (2 - i) as f32;
    let y = r.top() + HEAD_H / 2.0;
    // Who and what they are share what's left.
    let (from, until) = (r.left() + 180.0, x(0) - 70.0);
    let post = from + (until - from) * 0.5;
    let small = theme::regular(11.5);
    for (at, s) in [
        (r.left() + 14.0, tr("Date")),
        (from, tr("Name")),
        (post, tr("Position")),
    ] {
        p.text(pos2(at, y), Align2::LEFT_CENTER, s, small.clone(), t.text3);
    }
    for (i, s) in [tr("Shares"), tr("Price"), tr("Amount")].into_iter().enumerate() {
        p.text(pos2(x(i), y), Align2::RIGHT_CENTER, s, small.clone(), t.text3);
    }
    if f.trades.is_empty() {
        p.text(
            pos2(r.left() + 14.0, r.top() + HEAD_H + ROW_H / 2.0),
            Align2::LEFT_CENTER,
            tr("Nobody has bought or sold"),
            theme::regular(12.5),
            t.text3,
        );
    }
    for (k, v) in f.trades.iter().enumerate() {
        let line = Rect::from_min_size(
            pos2(r.left() + 1.0, r.top() + HEAD_H + k as f32 * ROW_H),
            vec2(width - 2.0, ROW_H),
        );
        if !ui.is_rect_visible(line) {
            continue;
        }
        let resp = ui
            .interact(line, ui.id().with(("filed", k)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            p.rect_filled(line, 0, t.hover_wash());
        }
        let y = line.center().y;
        let buy = v.shares > 0.0;
        p.text(
            pos2(r.left() + 14.0, y),
            Align2::LEFT_CENTER,
            super::day(&v.date),
            theme::regular(12.5),
            t.text2,
        );
        p.text(
            pos2(r.left() + 112.0, y),
            Align2::LEFT_CENTER,
            if buy { tr("Purchase") } else { tr("Sale") },
            theme::medium(12.5),
            if buy { t.pos } else { t.neg },
        );
        let (who, what) = (person(&v.who), role(v));
        let left = Align2::LEFT_CENTER;
        let cut = super::clipped(
            ui,
            pos2(from, y),
            left,
            &who,
            theme::medium(12.5),
            t.text,
            post - from - 10.0,
        );
        let what_w = until - post - 16.0;
        let cut = super::clipped(ui, pos2(post, y), left, &what, theme::regular(12.5), t.text2, what_w) || cut;
        if v.planned {
            w::paint_icon(&p, pos2(until - 4.0, y), ph::CLOCK, 13.0, t.text3);
        }
        let dash = || "—".to_string();
        let cells = [
            crate::format::grouped(v.shares.abs(), 0),
            v.price
                .map_or_else(dash, |q| format!("${}", crate::format::grouped(q, 2))),
            v.price.map_or_else(dash, |_| dollars(v.amount().abs())),
        ];
        for (i, s) in cells.into_iter().enumerate() {
            p.text(pos2(x(i), y), Align2::RIGHT_CENTER, s, theme::regular(12.5), t.text);
        }
        let clicked = resp.clicked();
        let mut tips = Vec::new();
        if cut {
            tips.push(format!("{who}\n{what}"));
        }
        if v.planned {
            tips.push(tr("Arranged in advance").to_string());
        }
        if !tips.is_empty() {
            resp.on_hover_text(tips.join("\n"));
        }
        if clicked {
            crate::app::open_url(&v.url);
        }
    }
    r.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;
    use crate::research::{Page, company_page};

    fn trade(date: &str, shares: f64) -> Trade {
        Trade {
            date: date.into(),
            who: "DOE JANE Q".into(),
            title: String::new(),
            director: true,
            owner: false,
            shares,
            price: Some(10.0),
            planned: false,
            url: String::new(),
        }
    }

    #[test]
    fn filings_read_in_plain_words() {
        let f = |form: &str, items: &str| {
            about(&Filing {
                form: form.into(),
                date: String::new(),
                items: items.into(),
                url: String::new(),
            })
        };
        assert_eq!(f("8-K", "2.02,9.01"), "Results");
        assert_eq!(f("8-K", "7.01,8.01"), "Announcement");
        assert_eq!(f("8-K", "9.01"), "Announcement");
        assert_eq!(f("10-Q", ""), "Quarterly report");
        assert_eq!(person("O'NEIL MARY-ANN"), "O'Neil Mary-Ann");
        assert_eq!(person("van Dyke Ann"), "van Dyke Ann");
        assert_eq!(role(&trade("2026-01-01", 1.0)), "Director");
    }

    #[test]
    fn a_year_of_months_ends_in_this_one() {
        let m = months(&[trade("2026-02-03", 5.0), trade("2025-03-01", -7.0)], "2026-02");
        assert_eq!(m.len(), 12);
        assert_eq!(m[0], ("2025-03".to_string(), 0.0, 70.0));
        assert_eq!(m[11], ("2026-02".to_string(), 50.0, 0.0));
    }

    #[test]
    fn a_companys_executives_are_listed() {
        let mut d = Driver::new("filings-page");
        company_page::tests::keep(&d.dir.clone());
        let today = opentern_data::history::today_utc(opentern_data::provider_now_ms());
        let f = Filings {
            cik: 7,
            since: opentern_data::history::add_days(&today, -365),
            trades: vec![trade(&today, 2_000.0)],
            ..Default::default()
        };
        let folder = company::folder(&d.dir).join("filings");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("CIK0000000007.json"), filings::to_json(&f)).unwrap();
        d.app.research.company.view = company_page::View::Filings;
        d.app.open_research(Page::Company);
        d.texts();
        d.wait(|a| a.research.company.company.is_some());
        d.texts();
        d.wait(|a| a.research.company.filings.got.is_some());
        let texts = d.texts();
        for want in ["Example Corp", "Doe Jane Q", "$20K", "1 / 0"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
    }

    #[test]
    fn an_alert_tells_the_next_filing() {
        let mut d = Driver::new("filings-alert");
        let folder = company::folder(&d.dir).join("filings");
        std::fs::create_dir_all(&folder).unwrap();
        let mut f = Filings {
            cik: 7,
            ..Default::default()
        };
        let keep = |f: &Filings| std::fs::write(folder.join("CIK0000000007.json"), filings::to_json(f)).unwrap();
        keep(&f);
        use crate::filing_alerts::{What, series};
        let id = series(7, What::Both);
        let on = opentern_engine::alerts::Coverage::PcOnly;
        d.app.open_series_alert_dialog(&id, "Example Corp", None, on);
        d.texts();
        let texts = d.texts();
        for want in ["Example Corp", "Filings and executives' trades", "Every time"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        d.app.modal = None;
        d.app.save_alert(opentern_engine::alerts::Alert {
            condition: opentern_engine::alerts::Condition::NewValue {
                series: id,
                label: "Example Corp".into(),
                coverage: on,
            },
            freq: opentern_engine::alerts::Freq::OncePerBar,
            ..Default::default()
        });
        let alert = d.app.alerts.list[0].0.id;
        d.wait(|a| a.store.value(&format!("filings_seen:{alert}")).is_some());
        f.latest = vec![Filing {
            form: "8-K".into(),
            date: "2026-12-01".into(),
            items: "2.02,9.01".into(),
            url: "u".into(),
        }];
        keep(&f);
        d.app.alerts.filings = Default::default();
        d.wait(|a| !a.alerts.log.is_empty());
        assert_eq!(d.app.alerts.log[0].message, "Results (8-K)");
        assert_eq!(d.app.alerts.log.len(), 1);
    }
}
