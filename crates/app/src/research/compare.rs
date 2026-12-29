//! Every company's last yearly accounts side by side: a table to sort and
//! filter, with the middle of what's shown on top, so one company reads
//! against its sector. The S&P 500's members carry their sector, market
//! cap and what the price pays; the rest of the SEC's filers, accounts
//! only.

use super::card;
use super::company_page::CompanyState;
use crate::app::App;
use crate::i18n::{nt, tr, trf};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align2, Id, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_data::company::{Item, Listed};
use opentern_data::frames::{All, Year};
use opentern_data::overview::Market;
use std::collections::HashMap;
use std::sync::Arc;

const HEAD_H: f32 = 42.0;
const ROW_H: f32 = 28.0;
const NAME_W: f32 = 216.0;
const COL_W: f32 = 92.0;
const COLS: usize = 13;
/// How many columns need a price, first in the list.
const PRICED: usize = 5;
/// Where the limits are kept.
const KEPT: &str = "company-limits";

#[derive(Clone, Copy, PartialEq)]
enum Fmt {
    Money,
    Share,
    Times,
}

const NAMES: [(&str, Fmt); COLS] = [
    (nt!("Market cap"), Fmt::Money),
    (nt!("Price to earnings"), Fmt::Times),
    (nt!("Price to sales"), Fmt::Times),
    (nt!("Free cash yield"), Fmt::Share),
    (nt!("Dividend yield"), Fmt::Share),
    (nt!("Revenue"), Fmt::Money),
    (nt!("Revenue growth"), Fmt::Share),
    (nt!("Gross margin"), Fmt::Share),
    (nt!("Operating margin"), Fmt::Share),
    (nt!("Net margin"), Fmt::Share),
    (nt!("Free cash margin"), Fmt::Share),
    (nt!("Return on equity"), Fmt::Share),
    (nt!("Long-term debt to equity"), Fmt::Times),
];

#[derive(Clone, Debug)]
struct Line {
    ticker: String,
    name: String,
    /// Its GICS sector, for the S&P 500's.
    sector: Option<String>,
    end: String,
    v: [Option<f64>; COLS],
}

/// The SEC's list and everyone's accounts.
pub(super) type Everyone = (Arc<Vec<Listed>>, Arc<All>);
/// What the rows are built from: when the accounts and the board came.
type Built = (i64, i64);

/// What a limit's two fields hold, as typed.
type Limits = [[String; 2]; COLS];

pub struct Compare {
    pub all: Option<Arc<All>>,
    /// The SEC's list, which names them.
    pub list: Option<Arc<Vec<Listed>>>,
    pub loading: bool,
    pub error: Option<String>,
    /// Every filer, not only the S&P 500.
    everyone: bool,
    sector: Option<String>,
    limits: Option<Limits>,
    /// Column (`COLS` for the name) and whether it's biggest first.
    sort: (usize, bool),
    /// The rows, on what they were built from.
    lines: Option<(Built, Arc<Vec<Line>>)>,
    /// A company was put against its sector already.
    placed: Option<String>,
}

impl Default for Compare {
    fn default() -> Self {
        Compare {
            all: None,
            list: None,
            loading: false,
            error: None,
            everyone: false,
            sector: None,
            limits: None,
            sort: (0, true),
            lines: None,
            placed: None,
        }
    }
}

fn measures(y: &Year, cap: Option<f64>) -> [Option<f64>; COLS] {
    let over = |a: Option<f64>, b: Option<f64>| a.zip(b).filter(|(_, b)| *b > 0.0).map(|(a, b)| a / b);
    let get = |i| y.get(i);
    let revenue = get(Item::Revenue);
    let free = get(Item::OperatingCash).zip(get(Item::Capex)).map(|(a, b)| a - b);
    [
        cap,
        over(cap, get(Item::NetIncome)),
        over(cap, revenue),
        over(free, cap),
        over(get(Item::Dividends), cap),
        revenue,
        over(revenue, y.before).map(|x| x - 1.0),
        over(get(Item::GrossProfit), revenue),
        over(get(Item::OperatingIncome), revenue),
        over(get(Item::NetIncome), revenue),
        over(free, revenue),
        over(get(Item::NetIncome), get(Item::Equity)),
        over(get(Item::LongDebt), get(Item::Equity)),
    ]
}

/// The rows of everyone listed on an exchange the app has prices of.
/// `member`: a ticker's sector and market cap in the S&P 500.
fn lines(all: &All, list: &[Listed], member: &HashMap<String, (String, f64)>) -> Vec<Line> {
    let years: HashMap<u64, &Year> = all.years.iter().map(|y| (y.cik, y)).collect();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    // A company's other share classes and preferred stock carry the same
    // accounts: the one in the index stands for it, else the first.
    let (inside, outside): (Vec<_>, Vec<_>) = list
        .iter()
        .filter(|l| l.symbol().is_some())
        .partition(|l| member.contains_key(&l.ticker));
    for l in inside.into_iter().chain(outside) {
        let Some(y) = years.get(&l.cik).filter(|_| seen.insert(l.cik)) else {
            continue;
        };
        let m = member.get(&l.ticker);
        out.push(Line {
            ticker: l.ticker.clone(),
            name: l.name.clone(),
            sector: m.map(|m| m.0.clone()),
            end: y.end.clone(),
            v: measures(y, m.map(|m| m.1).filter(|c| c.is_finite() && *c > 0.0)),
        });
    }
    out
}

/// What a limit's field says, in the column's own unit: "15" is 15 % of
/// a margin, "10" ten billion dollars, "500M" half of one.
fn typed(s: &str, fmt: Fmt) -> Option<f64> {
    let s = s
        .trim()
        .trim_end_matches('%')
        .trim()
        .replace(',', ".")
        .replace('\u{2212}', "-");
    let (n, by) = match s.char_indices().last()? {
        (i, 'k' | 'K') => (&s[..i], 1e3),
        (i, 'm' | 'M') => (&s[..i], 1e6),
        (i, 'b' | 'B') => (&s[..i], 1e9),
        (i, 't' | 'T') => (&s[..i], 1e12),
        _ if fmt == Fmt::Money => (s.as_str(), 1e9),
        _ => (s.as_str(), 1.0),
    };
    let n: f64 = n.trim().parse().ok().filter(|n: &f64| n.is_finite())?;
    Some(n * by * if fmt == Fmt::Share { 0.01 } else { 1.0 })
}

/// Whether a value is inside the limits; one that isn't known isn't.
fn inside(v: Option<f64>, limit: &[String; 2], fmt: Fmt) -> bool {
    let (lo, hi) = (typed(&limit[0], fmt), typed(&limit[1], fmt));
    if lo.is_none() && hi.is_none() {
        return true;
    }
    v.is_some_and(|v| lo.is_none_or(|x| v >= x) && hi.is_none_or(|x| v <= x))
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(v[n / 2]),
        _ => Some((v[n / 2 - 1] + v[n / 2]) / 2.0),
    }
}

fn write(fmt: Fmt, v: Option<f64>) -> String {
    let Some(v) = v else { return "—".into() };
    match fmt {
        Fmt::Money => crate::format::compact(v),
        Fmt::Share => format!("{}%", crate::format::grouped(v * 100.0, 1)),
        Fmt::Times => crate::format::grouped(v, if v.abs() < 10.0 { 2 } else { 1 }),
    }
    .replacen('-', "\u{2212}", 1)
}

impl App {
    /// The rows, rebuilt when the accounts or the prices change.
    fn compare_lines(&mut self) -> Option<Arc<Vec<Line>>> {
        let s: &mut CompanyState = &mut self.research.company;
        let (all, list) = (s.compare.all.clone()?, s.compare.list.clone()?);
        let board = self.overview.boards.get(&Market::Us);
        let key = (all.at, board.map_or(0, |b| b.at));
        if s.compare.lines.as_ref().is_none_or(|(k, _)| *k != key) {
            let member = board
                .map(|b| {
                    b.members
                        .iter()
                        .map(|m| {
                            // Berkshire is BRK.B on the exchange and BRK-B at the SEC.
                            let ticker = m.symbol.ticker().replace(['.', '/'], "-");
                            (ticker, (m.sector.clone(), m.cap))
                        })
                        .collect()
                })
                .unwrap_or_default();
            s.compare.lines = Some((key, Arc::new(lines(&all, &list, &member))));
        }
        s.compare.lines.as_ref().map(|(_, l)| l.clone())
    }

    /// The bar's own controls, right of the view's switch.
    pub(super) fn compare_bar(&mut self, ui: &mut Ui, t: &Theme) {
        let kept = self.compare_limits();
        let c = &mut self.research.company.compare;
        let mut sectors: Vec<String> = c
            .lines
            .iter()
            .flat_map(|(_, l)| l.iter().filter_map(|x| x.sector.clone()))
            .collect();
        sectors.sort();
        sectors.dedup();
        // Everyone, the index, or one of its sectors.
        let was = (!c.everyone).then(|| c.sector.clone());
        let mut now = was.clone();
        let shown = match &now {
            None => tr("All of the US"),
            Some(None) => "S&P 500",
            Some(Some(s)) => tr(s),
        };
        w::combo("compare-scope")
            .width(150.0)
            .truncate()
            .selected_text(shown.to_string())
            .show_ui(ui, |ui| {
                w::option_value(ui, &mut now, None, tr("All of the US"));
                w::option_value(ui, &mut now, Some(None), "S&P 500");
                for s in &sectors {
                    w::option_value(ui, &mut now, Some(Some(s.clone())), tr(s));
                }
            });
        if now != was {
            c.everyone = now.is_none();
            c.sector = now.flatten();
            if c.everyone && c.sort.0 < PRICED {
                c.sort = (PRICED, true);
            }
        }
        let everyone = c.everyone;
        let on = NAMES
            .iter()
            .zip(&kept)
            .skip(if everyone { PRICED } else { 0 })
            .filter(|((_, f), l)| l.iter().any(|s| typed(s, *f).is_some()))
            .count();
        let label = if on > 0 {
            format!("{} {on}", tr("Filters"))
        } else {
            tr("Filters").to_string()
        };
        let button = w::bar_button(ui, t, Some(ph::FUNNEL), &label, "", on > 0);
        let mut now = kept.clone();
        egui::Popup::menu(&button)
            .id(Id::new("compare-filters"))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(380.0);
                for (i, (name, fmt)) in NAMES.iter().enumerate().skip(if everyone { PRICED } else { 0 }) {
                    let (r, _) = ui.allocate_exact_size(vec2(380.0, 32.0), Sense::hover());
                    let unit = match fmt {
                        Fmt::Money => " ($B)",
                        Fmt::Share => " (%)",
                        Fmt::Times => "",
                    };
                    super::clipped(
                        ui,
                        pos2(r.left() + 6.0, r.center().y),
                        Align2::LEFT_CENTER,
                        &format!("{}{unit}", tr(name)),
                        theme::regular(13.0),
                        t.text2,
                        208.0,
                    );
                    for (k, hint) in [tr("From"), tr("To")].into_iter().enumerate() {
                        let at = Rect::from_min_size(
                            pos2(r.right() - 160.0 + 82.0 * k as f32, r.top() + 2.0),
                            vec2(76.0, 28.0),
                        );
                        ui.put(
                            at,
                            w::field(&mut now[i][k])
                                .id(Id::new(("compare-limit", i, k)))
                                .hint_text(hint)
                                .desired_width(60.0),
                        );
                    }
                }
                if on > 0 {
                    w::menu_rule(ui, t);
                    if w::menu_item(ui, t, Some(ph::X), tr("Clear filters"), "", false).clicked() {
                        now = Limits::default();
                    }
                }
            });
        if now != kept {
            let _ = self
                .store
                .set_value(KEPT, &serde_json::to_string(&now.to_vec()).unwrap_or_default());
            self.research.company.compare.limits = Some(now);
        }
    }

    fn compare_limits(&mut self) -> Limits {
        if self.research.company.compare.limits.is_none() {
            let kept = self
                .store
                .value(KEPT)
                .and_then(|s| serde_json::from_str::<Vec<[String; 2]>>(&s).ok())
                .and_then(|v| Limits::try_from(v).ok());
            self.research.company.compare.limits = Some(kept.unwrap_or_default());
        }
        self.research.company.compare.limits.clone().unwrap_or_default()
    }

    /// The table. Its data was asked for by `compare_poll`.
    pub(super) fn compare_page(&mut self, ui: &mut Ui, t: &Theme) {
        // Sectors, caps and prices come with the market overview's board.
        if !self.overview.boards.contains_key(&Market::Us)
            && !self.overview.loading(Market::Us)
            && !self.overview.errors.contains_key(&Market::Us)
        {
            self.overview_fetch(Market::Us);
        }
        let Some(all) = self.compare_lines() else {
            return;
        };
        let limits = self.compare_limits();
        let current = self.research.company.company.as_ref().map(|c| c.ticker.clone());
        let c = &mut self.research.company.compare;
        // A company just looked at starts against its own sector.
        if current.is_some() && c.placed != current && all.iter().any(|l| l.sector.is_some()) {
            c.placed = current.clone();
            if let Some(l) = all.iter().find(|l| Some(&l.ticker) == current.as_ref()) {
                c.sector = l.sector.clone();
            }
        }
        let first = if c.everyone { PRICED } else { 0 };
        let mut rows: Vec<&Line> = all
            .iter()
            .filter(|l| c.everyone || l.sector.is_some())
            .filter(|l| c.everyone || c.sector.is_none() || l.sector == c.sector)
            .filter(|l| (first..COLS).all(|i| inside(l.v[i], &limits[i], NAMES[i].1)))
            .collect();
        let (by, down) = c.sort;
        rows.sort_by(|a, b| {
            if by == COLS {
                let o = a.name.to_lowercase().cmp(&b.name.to_lowercase());
                return if down { o.reverse() } else { o };
            }
            match (a.v[by], b.v[by]) {
                (Some(x), Some(y)) if down => y.total_cmp(&x),
                (Some(x), Some(y)) => x.total_cmp(&y),
                // Unknown ones go last either way.
                (x, y) => y.is_some().cmp(&x.is_some()),
            }
        });
        let area = ui.max_rect();
        let area = Rect::from_min_max(area.min, pos2(area.right() - 10.0, area.bottom() - 10.0));
        if rows.is_empty() {
            ui.add_space(area.height() * 0.3);
            let waiting = !c.everyone && self.overview.loading(Market::Us);
            if waiting {
                ui.vertical_centered(|ui| ui.add(egui::Spinner::new().size(22.0).color(t.text3)));
            } else {
                w::empty_state(ui, t, ph::FUNNEL, tr("No company matches"));
            }
            return;
        }
        card(ui, t, area);
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink(1.0)));
        inner.set_clip_rect(area.shrink(1.0).intersect(ui.clip_rect()));
        inner.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut inner.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        let mids: Vec<Option<f64>> = (0..COLS)
            .map(|i| median(rows.iter().filter_map(|l| l.v[i]).collect()))
            .collect();
        let (mut open, mut sort) = (None, None);
        egui::ScrollArea::both()
            .id_salt("compare-table")
            .auto_shrink([false; 2])
            .show_viewport(&mut inner, |ui, view| {
                let cols = COLS - first;
                // Spread over the room there is.
                let col_w = ((view.width() - NAME_W - 12.0) / cols as f32).max(COL_W);
                let size = vec2(
                    NAME_W + col_w * cols as f32 + 12.0,
                    HEAD_H + ROW_H * (rows.len() + 1) as f32 + 6.0,
                );
                let (whole, _) = ui.allocate_exact_size(size, Sense::hover());
                let clip = ui.clip_rect();
                let left = whole.left() + view.left();
                let top = whole.top() + view.top();
                let x = |i: usize| whole.left() + NAME_W + col_w * (i - first + 1) as f32;
                // The names stay put while the columns scroll under them.
                let names = ui.painter().with_clip_rect(clip);
                let body_top = top + HEAD_H + ROW_H;
                let cells = Rect::from_min_max(pos2(left + NAME_W, body_top), clip.max).intersect(clip);
                let p = ui.painter().with_clip_rect(cells);
                let from = (view.top() / ROW_H).floor().max(0.0) as usize;
                let to = (from + (view.height() / ROW_H).ceil() as usize + 1).min(rows.len());
                let body = Rect::from_min_max(pos2(left, body_top), clip.max).intersect(clip);
                let names_body = names.with_clip_rect(body);
                for (k, l) in rows.iter().enumerate().take(to).skip(from) {
                    let y = whole.top() + HEAD_H + ROW_H * (k as f32 + 1.0);
                    let line = Rect::from_min_size(pos2(left, y), vec2(view.width(), ROW_H));
                    let seen = line.intersect(body);
                    if !seen.is_positive() {
                        continue;
                    }
                    let resp = ui
                        .interact(seen, Id::new(("compare-row", &l.ticker)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let mine = current.as_deref() == Some(l.ticker.as_str());
                    if mine {
                        names_body.rect_filled(line, 0, t.accent.gamma_multiply(0.12));
                    } else if resp.hovered() {
                        names_body.rect_filled(line, 0, t.hover_wash());
                    }
                    let y = line.center().y;
                    names_body.text(
                        pos2(left + 13.0, y),
                        Align2::LEFT_CENTER,
                        &l.ticker,
                        theme::semibold(12.5),
                        t.text,
                    );
                    let font = theme::regular(12.0);
                    names_body.text(
                        pos2(left + 72.0, y),
                        Align2::LEFT_CENTER,
                        crate::format::elide_to(ui.painter(), &l.name, &font, NAME_W - 78.0),
                        font,
                        t.text3,
                    );
                    for i in first..COLS {
                        let col = if l.v[i].is_some() { t.text } else { t.text3 };
                        p.text(
                            pos2(x(i), y),
                            Align2::RIGHT_CENTER,
                            write(NAMES[i].1, l.v[i]),
                            theme::regular(12.5),
                            col,
                        );
                    }
                    if resp
                        .on_hover_text(format!(
                            "{}\n{}",
                            l.name,
                            trf!("Year to {}", super::macro_page::day(&l.end))
                        ))
                        .clicked()
                    {
                        open = Some(l.ticker.clone());
                    }
                }
                // The titles and the middle, over the rows.
                let heads =
                    names.with_clip_rect(Rect::from_min_max(pos2(left + NAME_W, top), clip.max).intersect(clip));
                let title = |ui: &mut Ui, p: &egui::Painter, i: usize, r: Rect, at: Pos2, align: Align2, text: &str| {
                    let resp = ui.interact(r.intersect(p.clip_rect()), Id::new(("compare-head", i)), Sense::click());
                    let on = by == i;
                    let col = if on || resp.hovered() { t.text } else { t.text3 };
                    let font = if on { theme::medium(11.5) } else { theme::regular(11.5) };
                    // Two lines, so "yield" of what isn't cut away.
                    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, col, r.width() - 12.0);
                    job.wrap.max_rows = 2;
                    job.halign = align.x();
                    let g = ui.fonts_mut(|f| f.layout_job(job));
                    let cut = g.elided;
                    p.galley(pos2(at.x, at.y - g.size().y / 2.0), g, col);
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    let resp = if cut { resp.on_hover_text(text) } else { resp };
                    resp.clicked()
                };
                let y = top + HEAD_H / 2.0;
                let r = Rect::from_min_size(pos2(left, top), vec2(NAME_W, HEAD_H));
                if title(
                    ui,
                    &names,
                    COLS,
                    r,
                    pos2(left + 13.0, y),
                    Align2::LEFT_CENTER,
                    tr("Company"),
                ) {
                    sort = Some(COLS);
                }
                for (i, (name, _)) in NAMES.iter().enumerate().skip(first) {
                    let r = Rect::from_min_max(pos2(x(i) - col_w, top), pos2(x(i), top + HEAD_H));
                    if title(ui, &heads, i, r, pos2(x(i), y), Align2::RIGHT_CENTER, tr(name)) {
                        sort = Some(i);
                    }
                }
                let y = top + HEAD_H + ROW_H / 2.0;
                names.text(
                    pos2(left + 13.0, y),
                    Align2::LEFT_CENTER,
                    trf!("Median of {}", crate::format::grouped(rows.len() as f64, 0)),
                    theme::medium(12.5),
                    t.accent,
                );
                for i in first..COLS {
                    heads.text(
                        pos2(x(i), y),
                        Align2::RIGHT_CENTER,
                        write(NAMES[i].1, mids[i]),
                        theme::medium(12.5),
                        t.accent,
                    );
                }
                names.line_segment(
                    [pos2(left, body_top), pos2(left + view.width(), body_top)],
                    Stroke::new(1.0, t.border),
                );
            });
        if let Some(i) = sort {
            let c = &mut self.research.company.compare;
            // Names start at A, numbers at the biggest.
            c.sort = if c.sort.0 == i { (i, !c.sort.1) } else { (i, i != COLS) };
        }
        if let Some(ticker) = open {
            self.research.company.view = super::company_page::View::Accounts;
            self.load_company(ui.ctx(), &ticker);
        }
    }

    /// Asks for everyone's accounts, once, when the table is first opened.
    pub(super) fn compare_poll(&mut self, ctx: &egui::Context) {
        let c = &self.research.company.compare;
        if c.all.is_some() || c.loading || c.error.is_some() {
            return;
        }
        self.compare_load(ctx);
    }

    pub(super) fn compare_load(&mut self, ctx: &egui::Context) {
        let contact = self.store.value(super::company_page::CONTACT);
        let dir = opentern_data::company::folder(self.history_path().parent().unwrap_or(std::path::Path::new(".")));
        let s = &mut self.research.company;
        s.compare.loading = true;
        s.compare.error = None;
        let (slot, ctx, demo) = (s.slot.clone(), ctx.clone(), self.demo);
        let _ = std::thread::Builder::new().name("sec-frames".into()).spawn(move || {
            let contact = contact.as_deref();
            let r = opentern_data::company::list(&dir, contact, demo)
                .and_then(|l| Ok((Arc::new(l), Arc::new(opentern_data::frames::load(&dir, contact, demo)?))))
                .map_err(|e| e.to_string());
            slot.lock().unwrap_or_else(|e| e.into_inner()).all = Some(r);
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn year(cik: u64, values: &[(Item, f64)], before: f64) -> Year {
        Year {
            cik,
            end: "2025-12-31".into(),
            values: values.iter().copied().collect(),
            before: Some(before),
        }
    }

    #[test]
    fn limits_read_what_people_type() {
        assert_eq!(typed("15", Fmt::Share), Some(0.15));
        assert_eq!(typed(" 7,5 % ", Fmt::Share), Some(0.075));
        assert_eq!(
            (typed("10", Fmt::Money), typed("500M", Fmt::Money)),
            (Some(1e10), Some(5e8))
        );
        assert_eq!(typed("-2", Fmt::Times), Some(-2.0));
        assert_eq!((typed("", Fmt::Money), typed("abc", Fmt::Times)), (None, None));
        let limit = ["1".to_string(), String::new()];
        assert!(inside(Some(1.5), &limit, Fmt::Times));
        assert!(!inside(Some(0.5), &limit, Fmt::Times) && !inside(None, &limit, Fmt::Times));
        assert!(inside(None, &Default::default(), Fmt::Times));
    }

    #[test]
    fn a_company_is_listed_once_with_its_measures() {
        let listed = |cik, ticker: &str, exchange: &str| Listed {
            cik,
            ticker: ticker.into(),
            name: ticker.into(),
            exchange: exchange.into(),
        };
        let all = All {
            years: vec![
                year(
                    1,
                    &[
                        (Item::Revenue, 200.0),
                        (Item::NetIncome, 20.0),
                        (Item::OperatingCash, 30.0),
                        (Item::Capex, 10.0),
                        (Item::Equity, 100.0),
                    ],
                    160.0,
                ),
                year(
                    2,
                    &[(Item::Revenue, 10.0), (Item::NetIncome, -1.0), (Item::Equity, -5.0)],
                    0.0,
                ),
            ],
            at: 1,
        };
        let list = [
            listed(1, "AA", "NYSE"),
            listed(1, "AB", "NYSE"),
            listed(2, "BB", "NASDAQ"),
            listed(3, "CC", "NYSE"),
        ];
        let member = HashMap::from([("AB".to_string(), ("Energy".to_string(), 400.0))]);
        let l = lines(&all, &list, &member);
        assert_eq!(l.iter().map(|l| l.ticker.as_str()).collect::<Vec<_>>(), ["AB", "BB"]);
        let v = l[0].v;
        assert_eq!(
            (v[0], v[1], v[2], v[3]),
            (Some(400.0), Some(20.0), Some(2.0), Some(0.05))
        );
        assert_eq!((v[6], v[9], v[11]), (Some(0.25), Some(0.1), Some(0.2)));
        // No price, no growth from nothing, no return on what's owed.
        let v = l[1].v;
        assert_eq!((v[0], v[1], v[6], v[11]), (None, None, None, None));
        assert_eq!(median(vec![3.0, 1.0, 2.0, 10.0]), Some(2.5));
    }

    #[test]
    fn the_table_filters_and_opens_a_company() {
        use crate::drive::Driver;
        let mut d = Driver::new("company-compare");
        let folder = opentern_data::company::folder(&d.dir);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("companies.json"),
            r#"{"fields":["cik","name","ticker","exchange"],"data":[[1,"Wide Corp","WIDE","NYSE"],[2,"Thin Corp","THIN","Nasdaq"]]}"#,
        )
        .unwrap();
        std::fs::write(
            folder.join("all.json"),
            r#"{"at":1,"years":[[1,"2025-12-31",{"revenue":2e9,"net_income":6e8},1e9],[2,"2025-12-31",{"revenue":4e9,"net_income":4e7},4e9]]}"#,
        )
        .unwrap();
        d.app.research.company.view = crate::research::company_page::View::Compare;
        d.app.research.company.compare.everyone = true;
        d.app.research.company.compare.sort = (PRICED, true);
        d.app.open_research(crate::research::Page::Company);
        d.texts();
        d.wait(|a| a.research.company.compare.all.is_some());
        let texts = d.texts();
        for want in ["WIDE", "THIN", "Median of 2", "3B", "100.0%", "30.0%"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        let mut limits = Limits::default();
        limits[9][0] = "10".into();
        d.app.research.company.compare.limits = Some(limits);
        let texts = d.texts();
        assert!(texts.iter().any(|x| x == "Median of 1") && !texts.iter().any(|x| x == "THIN"));
        let at = d.text_rect("WIDE").unwrap();
        d.click(at.center());
        assert!(d.app.research.company.view != crate::research::company_page::View::Compare);
    }
}
