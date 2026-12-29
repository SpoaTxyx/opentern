//! The company page: ten years of a company's accounts, or its last
//! quarters, from its own SEC filings: four charts, the table, and what
//! the price pays for them when the app has a price.

use super::card;
use super::macro_page::{day, spark};
use crate::app::App;
use crate::i18n::{nt, tr, trf, trm};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, Color32, CornerRadius, Id, Key, Layout, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_data::cnmv;
use opentern_data::company::{self, Company, Item, Listed, Period};
use std::sync::{Arc, Mutex};

const BAR_H: f32 = 44.0;
const GAP: f32 = 12.0;
const HEAD_H: f32 = 34.0;
const ROW_H: f32 = 25.0;
const NAME_W: f32 = 190.0;
const SPARK_W: f32 = 76.0;
const COL_W: f32 = 82.0;
/// Where the contact email for the SEC is kept.
pub(crate) const CONTACT: &str = "sec-contact";

/// What the background thread brings: the list, a company, or why not.
#[derive(Default)]
pub(super) struct Got {
    list: Option<Arc<Vec<Listed>>>,
    company: Option<(String, Result<Arc<Company>, String>)>,
    /// Everyone's accounts, with the list they go with.
    pub(super) all: Option<Result<super::compare::Everyone, String>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Accounts,
    /// What it told the SEC, and what its executives bought and sold.
    Filings,
    /// The table of every company.
    Compare,
}

#[derive(Default)]
pub struct CompanyState {
    typed: String,
    pub quarterly: bool,
    pub(super) list: Option<Arc<Vec<Listed>>>,
    pub company: Option<Arc<Company>>,
    error: Option<String>,
    /// The ticker being loaded.
    loading: Option<String>,
    /// The chart's symbol when it was last followed.
    followed: Option<String>,
    contact: String,
    pub(super) slot: Arc<Mutex<Got>>,
    pub view: View,
    pub(super) filings: super::filings_page::State,
    pub compare: super::compare::Compare,
}

/// How a row is written.
#[derive(Clone, Copy, PartialEq)]
enum Fmt {
    Money,
    PerShare,
    Count,
    Share,
    Times,
}

struct RowDef {
    name: &'static str,
    fmt: Fmt,
    of: fn(&Period) -> Option<f64>,
}

const fn line(name: &'static str, fmt: Fmt, of: fn(&Period) -> Option<f64>) -> RowDef {
    RowDef { name, fmt, of }
}

const INCOME: &[RowDef] = &[
    line(nt!("Revenue"), Fmt::Money, |p| p.get(Item::Revenue)),
    line(nt!("Gross profit"), Fmt::Money, |p| p.get(Item::GrossProfit)),
    line(nt!("Research and development"), Fmt::Money, |p| p.get(Item::Research)),
    line(nt!("Operating income"), Fmt::Money, |p| p.get(Item::OperatingIncome)),
    line(nt!("Net income"), Fmt::Money, |p| p.get(Item::NetIncome)),
    line(nt!("Earnings per share"), Fmt::PerShare, |p| p.get(Item::Eps)),
    line(nt!("Shares, average"), Fmt::Count, |p| p.get(Item::Shares)),
];

const CASH: &[RowDef] = &[
    line(nt!("Cash from operations"), Fmt::Money, |p| p.get(Item::OperatingCash)),
    line(nt!("Capital spending"), Fmt::Money, |p| p.get(Item::Capex)),
    line(nt!("Free cash flow"), Fmt::Money, |p| p.free_cash()),
    line(nt!("Dividends paid"), Fmt::Money, |p| p.get(Item::Dividends)),
    line(nt!("Share buybacks"), Fmt::Money, |p| p.get(Item::Buybacks)),
];

const BALANCE: &[RowDef] = &[
    line(nt!("Assets"), Fmt::Money, |p| p.get(Item::Assets)),
    line(nt!("Current assets"), Fmt::Money, |p| p.get(Item::CurrentAssets)),
    line(nt!("Cash"), Fmt::Money, |p| p.get(Item::Cash)),
    line(nt!("Liabilities"), Fmt::Money, |p| p.get(Item::Liabilities)),
    line(nt!("Current liabilities"), Fmt::Money, |p| {
        p.get(Item::CurrentLiabilities)
    }),
    line(nt!("Long-term debt"), Fmt::Money, |p| p.get(Item::LongDebt)),
    line(nt!("Equity"), Fmt::Money, |p| p.get(Item::Equity)),
];

const RATIOS: &[RowDef] = &[
    line(nt!("Gross margin"), Fmt::Share, |p| p.gross_margin()),
    line(nt!("Operating margin"), Fmt::Share, |p| p.operating_margin()),
    line(nt!("Net margin"), Fmt::Share, |p| p.net_margin()),
    line(nt!("Return on equity"), Fmt::Share, |p| p.return_on_equity()),
    line(nt!("Current ratio"), Fmt::Times, |p| p.current_ratio()),
    line(nt!("Long-term debt to equity"), Fmt::Times, |p| p.debt_to_equity()),
];

fn write(fmt: Fmt, v: f64) -> String {
    let s = match fmt {
        Fmt::Money | Fmt::Count => crate::format::compact(v),
        Fmt::PerShare | Fmt::Times => crate::format::grouped(v, 2),
        Fmt::Share => format!("{:.1}%", v * 100.0),
    };
    s.replacen('-', "\u{2212}", 1)
}

/// The change since the same period a year before, when both are gains.
fn growth(p: &[Period], back: usize, of: fn(&Period) -> Option<f64>) -> Option<f64> {
    let i = p.len().checked_sub(1)?;
    let (a, b) = (of(&p[i])?, of(p.get(i.checked_sub(back)?)?)?);
    (b > 0.0 && a > 0.0).then_some(a / b - 1.0)
}

impl App {
    pub(super) fn company_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.company_poll(ui.ctx());
        let area = ui.max_rect();
        let bar = Rect::from_min_size(area.min, vec2(area.width(), BAR_H));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(bar.intersect(ui.clip_rect()));
        self.company_bar(&mut c, t);
        let body = Rect::from_min_max(pos2(area.left() + 10.0, bar.bottom()), area.max);
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        if self.research.company.view == View::Compare {
            self.compare_poll(ui.ctx());
        }
        let s = &self.research.company;
        let (loading, error) = if s.view == View::Compare {
            (s.compare.loading, s.compare.error.clone())
        } else {
            (s.loading.is_some(), s.error.clone())
        };
        if loading {
            c.put(
                Rect::from_center_size(body.center(), vec2(30.0, 30.0)),
                egui::Spinner::new().size(22.0).color(t.text3),
            );
            return;
        }
        if let Some(e) = error {
            if self.company_error(&mut c, t, &e) {
                // Either failed for the same reason: both start over.
                let table =
                    (self.research.company.view == View::Compare) || self.research.company.compare.error.is_some();
                if table {
                    self.compare_load(ui.ctx());
                }
                if self.research.company.view != View::Compare || self.research.company.error.is_some() {
                    let ticker = self.research.company.followed.clone();
                    self.load_company(ui.ctx(), ticker.as_deref().unwrap_or("AAPL"));
                }
            }
            return;
        }
        let s = &self.research.company;
        if s.view == View::Compare {
            self.compare_page(&mut c, t);
            return;
        }
        let Some(company) = s.company.clone() else {
            c.add_space(body.height() * 0.3);
            w::empty_state(
                &mut c,
                t,
                ph::BUILDINGS,
                tr("Search for a company listed in the US or Spain"),
            );
            return;
        };
        let filings = s.view == View::Filings;
        if filings && !self.filings_ready(&mut c, t, &company) {
            return;
        }
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        egui::ScrollArea::vertical()
            .id_salt(("company", company.cik, filings))
            .auto_shrink([false; 2])
            .show(&mut c, |ui| match filings {
                true => self.filings_body(ui, t, &company),
                false => self.company_body(ui, t, &company),
            });
    }

    fn company_body(&mut self, ui: &mut Ui, t: &Theme, c: &Company) {
        let quarterly = self.research.company.quarterly && !c.quarters.is_empty();
        let all = if quarterly { &c.quarters } else { &c.years };
        let width = ui.available_width() - 10.0;
        let top = ui.cursor().min;
        let mut y = top.y;

        let p = ui.painter().clone();
        name_line(ui, t, top, c);
        y += 38.0;

        let valuation = self.valuation(c);
        if !valuation.is_empty() {
            let r = Rect::from_min_size(pos2(top.x, y), vec2(width, if width > 760.0 { 58.0 } else { 108.0 }));
            card(ui, t, r);
            let cols = if width > 760.0 { valuation.len() } else { 4 };
            let w1 = r.width() / cols as f32;
            for (i, (label, value)) in valuation.iter().enumerate() {
                let x = r.left() + 14.0 + (i % cols) as f32 * w1;
                let top = r.top() + (i / cols) as f32 * 50.0;
                p.text(
                    pos2(x, top + 18.0),
                    Align2::LEFT_CENTER,
                    crate::format::elide_to(&p, label, &theme::regular(11.5), w1 - 12.0),
                    theme::regular(11.5),
                    t.text3,
                );
                p.text(
                    pos2(x, top + 39.0),
                    Align2::LEFT_CENTER,
                    value,
                    theme::semibold(14.0),
                    t.text,
                );
            }
            y = r.bottom() + GAP;
        }

        // Four charts of bars.
        let charts: [&RowDef; 4] = [&INCOME[0], &INCOME[4], &CASH[2], &INCOME[5]];
        let cols = if width > 900.0 { 4 } else { 2 };
        let w1 = (width - GAP * (cols as f32 - 1.0)) / cols as f32;
        for (i, def) in charts.iter().enumerate() {
            let at = pos2(
                top.x + (i % cols) as f32 * (w1 + GAP),
                y + (i / cols) as f32 * (170.0 + GAP),
            );
            let a_year = match (quarterly, c.halves) {
                (false, _) => 1,
                (true, true) => 2,
                (true, false) => 4,
            };
            bars(
                ui,
                t,
                Rect::from_min_size(at, vec2(w1, 170.0)),
                def,
                all,
                quarterly,
                a_year,
            );
        }
        y += (4 / cols) as f32 * (170.0 + GAP);

        // The table: as many periods as fit, newest at the right.
        let fit = (((width - NAME_W - SPARK_W - 20.0) / COL_W).floor() as usize).clamp(2, 12);
        let shown = &all[all.len().saturating_sub(fit)..];
        let groups = [
            (tr("Income statement"), INCOME),
            (tr("Cash flow"), CASH),
            (tr("Balance sheet"), BALANCE),
            (tr("Margins and ratios"), RATIOS),
        ];
        for (title, rows) in groups {
            // A line this company never files isn't worth a row of dashes.
            let rows: Vec<&RowDef> = rows
                .iter()
                .filter(|r| shown.iter().any(|p| (r.of)(p).is_some()))
                // A quarter's profit over the equity reads as a quarter
                // of the yearly figure: only the year's is shown.
                .filter(|r| !(quarterly && r.name == RATIOS[3].name))
                .collect();
            if rows.is_empty() {
                continue;
            }
            let r = Rect::from_min_size(pos2(top.x, y), vec2(width, HEAD_H + rows.len() as f32 * ROW_H + 8.0));
            table(ui, t, r, title, &rows, all, shown);
            y = r.bottom() + GAP;
        }
        p.text(
            pos2(top.x + 4.0, y + 4.0),
            Align2::LEFT_CENTER,
            if c.halves {
                tr("Source: CNMV, the company's own half-yearly reports. For a bank, revenue is its gross income; for an insurer, its earned premiums.")
            } else if quarterly {
                tr("Source: SEC EDGAR, the company's own filings. The fourth quarter is worked out here: the year less the other three.")
            } else {
                tr("Source: SEC EDGAR, the company's own filings.")
            },
            theme::regular(11.5),
            t.text3,
        );
        y += 24.0;
        ui.allocate_rect(Rect::from_min_max(top, pos2(top.x + width, y)), Sense::hover());
    }

    /// What the price pays, when the app has one for the stock and the
    /// accounts are in the same currency.
    fn valuation(&self, c: &Company) -> Vec<(String, String)> {
        if c.currency != "USD" {
            return Vec::new();
        }
        let price = ["NASDAQ", "NYSE", "AMEX"]
            .iter()
            .find_map(|x| self.last_price(&format!("{x}:{}", c.ticker)));
        let shares = c
            .quarters
            .iter()
            .rev()
            .take(4)
            .chain(c.years.iter().rev().take(1))
            .find_map(|p| p.get(Item::Shares));
        let (Some(price), Some(shares)) = (price, shares) else {
            return Vec::new();
        };
        let cap = price * shares;
        // The last twelve months, or the last year where there are none.
        let year = |i: Item| c.trailing(i).or_else(|| c.years.last()?.get(i));
        let equity = c
            .quarters
            .last()
            .and_then(|q| q.get(Item::Equity))
            .or_else(|| c.years.last()?.get(Item::Equity));
        let times = |v: Option<f64>| match v {
            Some(v) if v > 0.0 => format!("{:.1}", cap / v),
            _ => "—".to_string(),
        };
        let free = year(Item::OperatingCash).zip(year(Item::Capex)).map(|(a, b)| a - b);
        let share = |v: Option<f64>| v.map_or("—".to_string(), |v| write(Fmt::Share, v / cap));
        vec![
            (
                tr("Price").to_string(),
                format!("${}", crate::format::grouped(price, 2)),
            ),
            (
                tr("Market cap").to_string(),
                format!("${}", crate::format::compact(cap)),
            ),
            (tr("Price to earnings").to_string(), times(year(Item::NetIncome))),
            (tr("Price to sales").to_string(), times(year(Item::Revenue))),
            (tr("Price to book").to_string(), times(equity)),
            (tr("Free cash yield").to_string(), share(free)),
            (tr("Dividend yield").to_string(), share(year(Item::Dividends))),
        ]
    }

    fn company_bar(&mut self, ui: &mut Ui, t: &Theme) {
        let wide = if ui.available_width() < 720.0 { 170.0 } else { 220.0 };
        let s = &mut self.research.company;
        let field = w::search_field(ui, t, &mut s.typed, tr("Company or ticker"), wide);
        let hits: Vec<Listed> = match &s.list {
            Some(l) => company::find(l, &s.typed, 8).into_iter().cloned().collect(),
            None => Vec::new(),
        };
        let mut pick = None;
        if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !s.typed.trim().is_empty() {
            pick = Some(hits.first().map_or(s.typed.trim().to_uppercase(), |h| h.ticker.clone()));
        }
        let open = !hits.is_empty() && !s.typed.trim().is_empty();
        egui::Popup::from_response(&field)
            .id(Id::new("company-hits"))
            .open(open)
            .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
            .show(|ui| {
                ui.set_min_width(300.0);
                for h in &hits {
                    let name = crate::format::elide_to(ui.painter(), &h.name, &theme::regular(13.0), 230.0);
                    if w::menu_item(ui, t, None, &name, &h.ticker, false).clicked() {
                        pick = Some(h.ticker.clone());
                    }
                }
            });
        ui.add_space(8.0);
        let mut views = vec![(View::Accounts, tr("Accounts"))];
        // Spanish companies don't file with the SEC.
        if s.company.as_ref().is_none_or(|c| !c.halves) {
            views.push((View::Filings, tr("Executives")));
        } else if s.view == View::Filings {
            s.view = View::Accounts;
        }
        views.push((View::Compare, tr("Compare")));
        w::segmented(ui, t, &mut s.view, &views);
        ui.add_space(4.0);
        if s.view == View::Compare {
            self.compare_bar(ui, t);
            if let Some(ticker) = pick {
                let s = &mut self.research.company;
                s.typed.clear();
                s.view = View::Accounts;
                self.load_company(ui.ctx(), &ticker);
            }
            return;
        }
        if s.view == View::Accounts && s.company.as_ref().is_some_and(|c| !c.quarters.is_empty()) {
            let short = match s.company.as_ref().is_some_and(|c| c.halves) {
                true => tr("Half-years"),
                false => tr("Quarters"),
            };
            let options = [(false, tr("Years")), (true, short)];
            w::segmented(ui, t, &mut s.quarterly, &options);
        }
        let symbol = s.company.as_ref().and_then(|c| {
            let l = s.list.as_ref()?.iter().find(|l| l.ticker == c.ticker)?;
            l.symbol()
        });
        if let Some(symbol) = symbol {
            ui.add_space(4.0);
            // Only its icon where the words wouldn't fit.
            let words = w::widest(ui, theme::medium(13.0), [tr("Open chart")]) + 50.0;
            let clicked = if ui.available_width() > words {
                w::bar_button(ui, t, Some(ph::CHART_LINE), tr("Open chart"), "", false).clicked()
            } else {
                w::tool_button(ui, t, ph::CHART_LINE, tr("Open chart"), false, 28.0).clicked()
            };
            if clicked {
                self.open_symbol_synced(opentern_core::Symbol::bare(&symbol));
            }
        }
        let s = &self.research.company;
        if s.view == View::Filings
            && let Some((cik, name)) = s.company.as_ref().map(|c| (c.cik, c.name.clone()))
            && w::tool_button(ui, t, ph::BELL, tr("Create alert"), false, 28.0).clicked()
        {
            use crate::filing_alerts::{What, series};
            let id = series(cik, What::Both);
            self.open_series_alert_dialog(&id, &name, None, opentern_engine::alerts::Coverage::PcOnly);
        }
        if let Some(ticker) = pick {
            self.research.company.typed.clear();
            self.load_company(ui.ctx(), &ticker);
        }
    }

    /// Asks for the email the SEC wants, and says when one was saved. The
    /// Form D notices, refused at launch for the same reason, are asked
    /// for again.
    pub(super) fn sec_contact(&mut self, ui: &mut Ui, t: &Theme) -> bool {
        super::quiet(
            ui,
            t,
            tr("It stays on this computer and only goes to sec.gov, with each request."),
        );
        ui.add_space(8.0);
        let s = &mut self.research.company;
        let r = ui.add(
            w::field(&mut s.contact)
                .hint_text(tr("Your email"))
                .desired_width(260.0),
        );
        let ok = opentern_data::sec::valid_contact(&s.contact);
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.add_space(8.0);
        let saved = (w::button(ui, w::Kind::Primary, ok, None, tr("Save and try again")).clicked() || enter) && ok;
        if saved {
            let _ = self.store.set_value(CONTACT, s.contact.trim());
            opentern_data::sec::set_contact(Some(s.contact.trim().to_string()));
            // The app's own database: never in headless runs.
            if std::env::var_os("OPENTERN_HEADLESS").is_none() {
                let _ = std::thread::Builder::new().name("form-d-update".into()).spawn(|| {
                    let _ = opentern_data::form_d::update();
                });
            }
        }
        saved
    }

    /// Why there's nothing, and whether they asked to try again.
    pub(super) fn company_error(&mut self, ui: &mut Ui, t: &Theme, e: &str) -> bool {
        ui.add_space(ui.max_rect().height() * 0.25);
        w::empty_state(ui, t, ph::CLOUD_SLASH, &trm(e));
        let refused = e == opentern_data::sec::REFUSED;
        let mut again = false;
        ui.vertical_centered(|ui| {
            ui.set_max_width(420.0);
            if refused {
                again = self.sec_contact(ui, t);
            } else {
                ui.add_space(4.0);
                again = w::secondary(ui, tr("Try again")).clicked();
            }
        });
        again
    }

    /// Takes what arrived, and follows the chart to a new US or Spanish
    /// stock.
    fn company_poll(&mut self, ctx: &egui::Context) {
        let got = std::mem::take(&mut *self.research.company.slot.lock().unwrap_or_else(|e| e.into_inner()));
        let s = &mut self.research.company;
        if got.list.is_some() {
            s.list = got.list;
        }
        if let Some(r) = got.all {
            s.compare.loading = false;
            match r {
                Ok((list, all)) => (s.compare.list, s.compare.all) = (Some(list), Some(all)),
                Err(e) => s.compare.error = Some(e),
            }
        }
        if let Some((ticker, r)) = got.company {
            let waited = s.loading.as_deref() == Some(ticker.as_str());
            let shown = s.loading.is_none() && s.company.as_ref().is_some_and(|c| c.ticker == ticker);
            match r {
                // What came first, or the rest of it.
                Ok(c) if waited || shown => (s.company, s.error, s.loading) = (Some(c), None, None),
                Err(e) if waited => (s.error, s.loading) = (Some(e), None),
                _ => {}
            }
        }
        let sym = &self.chart.symbol;
        let followed = followed(sym);
        let first = s.followed.is_none() && s.list.is_none();
        if let Some(ticker) = followed.filter(|t| self.research.company.followed.as_ref() != Some(t)) {
            self.load_company(ctx, &ticker);
        } else if first && self.research.company.loading.is_none() && self.research.company.error.is_none() {
            // Something to look at from the start.
            self.load_company(ctx, "AAPL");
        }
    }

    pub(crate) fn load_company(&mut self, ctx: &egui::Context, ticker: &str) {
        let contact = self.store.value(CONTACT);
        let home = self
            .history_path()
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf();
        let dir = company::folder(&home);
        let s = &mut self.research.company;
        // Picked by hand: the chart isn't followed again until it moves.
        s.followed = Some(followed(&self.chart.symbol).unwrap_or_else(|| ticker.to_string()));
        s.loading = Some(ticker.to_string());
        s.error = None;
        let (slot, have, ctx) = (s.slot.clone(), s.list.clone(), ctx.clone());
        // Berkshire is BRK.B on the exchange and BRK-B at the SEC.
        let (asked, demo) = (ticker.to_string(), self.demo);
        let _ = std::thread::Builder::new().name("sec-company".into()).spawn(move || {
            let spanish = cnmv::companies();
            let put = |list: Option<Vec<Listed>>, company: Option<Result<Company, String>>| {
                let mut got = slot.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(l) = list {
                    got.list = Some(Arc::new(l));
                }
                if let Some(c) = company {
                    got.company = Some((asked.clone(), c.map(Arc::new)));
                }
                ctx.request_repaint();
            };
            let contact = contact.as_deref();
            let have = have.filter(|l| l.len() > spanish.len());
            // The SEC's list with the Spanish ones, or these alone when the
            // SEC doesn't answer: they can still be found.
            let fetch = || match company::list(&dir, contact, demo) {
                Ok(mut l) => {
                    l.extend(spanish.iter().cloned());
                    (l, None)
                }
                Err(e) => (spanish.clone(), Some(e)),
            };
            if let Some(of) = spanish.iter().find(|l| l.ticker == asked) {
                if have.is_none() {
                    put(Some(spanish.clone()), None);
                }
                let r = cnmv::load(&home, of, demo, |c| put(None, Some(Ok(c))));
                put(None, Some(r.map_err(|e| e.to_string())));
                if have.is_none() {
                    put(Some(fetch().0), None);
                }
                return;
            }
            let run = || -> opentern_data::provider::Result<Company> {
                let list = match have {
                    Some(l) => l.to_vec(),
                    None => {
                        let (l, e) = fetch();
                        put(Some(l.clone()), None);
                        e.map_or(Ok(l), Err)?
                    }
                };
                let ticker = asked.replace(['.', '/'], "-");
                let of = list.iter().find(|l| l.ticker == ticker).ok_or_else(|| {
                    opentern_data::provider::Error::Bad(format!("SEC EDGAR has no company for {ticker}."))
                })?;
                company::load(&dir, of, contact, demo)
            };
            put(None, Some(run().map_err(|e| e.to_string())));
        });
    }
}

/// Who it is.
pub(super) fn name_line(ui: &Ui, t: &Theme, at: egui::Pos2, c: &Company) {
    let p = ui.painter();
    let name = p.text(
        at + vec2(4.0, 16.0),
        Align2::LEFT_CENTER,
        &c.name,
        theme::semibold(18.0),
        t.text,
    );
    p.text(
        pos2(name.right() + 10.0, at.y + 17.0),
        Align2::LEFT_CENTER,
        format!("{} · {}", c.ticker, c.currency),
        theme::regular(13.0),
        t.text3,
    );
}

/// The ticker of a chart's stock when there are accounts for it: US ones,
/// and Madrid's under Yahoo's or EODHD's name.
pub(crate) fn followed(sym: &opentern_core::Symbol) -> Option<String> {
    let known = match sym.exchange() {
        "NASDAQ" | "NYSE" | "AMEX" => true,
        "YAHOO" | "EOD" => sym.ticker().ends_with(".MC") && cnmv::companies().iter().any(|c| c.ticker == sym.ticker()),
        _ => false,
    };
    known.then(|| sym.ticker().to_string())
}

/// A period's short name: the year it closed in, or its month.
fn period_name(p: &Period, quarterly: bool) -> String {
    if !quarterly {
        return p.end[..4.min(p.end.len())].to_string();
    }
    p.end
        .parse::<jiff::civil::Date>()
        .ok()
        .and_then(|d| d.to_zoned(jiff::tz::TimeZone::UTC).ok())
        .map(|z| crate::i18n::date(&z, "%b %y"))
        .unwrap_or_default()
}

/// A card with a line's last periods as bars.
fn bars(ui: &mut Ui, t: &Theme, r: Rect, def: &RowDef, all: &[Period], quarterly: bool, a_year: usize) {
    card(ui, t, r);
    let p = ui.painter().clone();
    let y = r.top() + 18.0;
    p.text(
        pos2(r.left() + 14.0, y),
        Align2::LEFT_CENTER,
        tr(def.name),
        theme::medium(12.5),
        t.text2,
    );
    let shown = &all[all.len().saturating_sub(12)..];
    let Some(last) = shown.iter().rev().find_map(|q| (def.of)(q)) else {
        p.text(r.center(), Align2::CENTER_CENTER, "—", theme::regular(13.0), t.text3);
        return;
    };
    let value = p.text(
        pos2(r.left() + 14.0, y + 22.0),
        Align2::LEFT_CENTER,
        write(def.fmt, last),
        theme::semibold(16.0),
        t.text,
    );
    if let Some(g) = growth(all, a_year, def.of) {
        p.text(
            pos2(value.right() + 8.0, y + 23.0),
            Align2::LEFT_CENTER,
            crate::format::signed_pct(g * 100.0),
            theme::medium(12.0),
            if g >= 0.0 { t.up() } else { t.down() },
        )
        .on(ui, tr("Against the same period a year before"));
    }
    let plot = Rect::from_min_max(
        pos2(r.left() + 14.0, r.top() + 60.0),
        pos2(r.right() - 14.0, r.bottom() - 24.0),
    );
    let (lo, hi) = shown
        .iter()
        .filter_map(|q| (def.of)(q))
        .fold((0.0f64, 0.0f64), |(a, b), v| (a.min(v), b.max(v)));
    let span = (hi - lo).max(f64::MIN_POSITIVE);
    let fy = |v: f64| plot.bottom() - plot.height() * ((v - lo) / span) as f32;
    let step = plot.width() / shown.len() as f32;
    let bar = (step * 0.68).min(26.0);
    let every = (34.0 / step).ceil().max(1.0) as usize;
    for (i, q) in shown.iter().enumerate() {
        let x = plot.left() + (i as f32 + 0.5) * step;
        let slot = Rect::from_x_y_ranges(x - step / 2.0..=x + step / 2.0, plot.y_range());
        let resp = ui.interact(slot, ui.id().with(("bar", def.name, i)), Sense::hover());
        if let Some(v) = (def.of)(q) {
            let (a, b) = (fy(v.max(0.0)), fy(v.min(0.0)));
            let col = if v < 0.0 { t.down() } else { t.accent };
            let col = if resp.hovered() || i + 1 == shown.len() {
                col
            } else {
                crate::motion::with_alpha(col, 0.55)
            };
            p.rect_filled(
                Rect::from_min_max(pos2(x - bar / 2.0, a), pos2(x + bar / 2.0, b.max(a + 1.0))),
                CornerRadius::same(2),
                col,
            );
        }
        if (shown.len() - 1 - i).is_multiple_of(every) {
            p.text(
                pos2(x, plot.bottom() + 6.0),
                Align2::CENTER_TOP,
                period_name(q, quarterly),
                theme::regular(10.5),
                t.text3,
            );
        }
        resp.on_hover_text(format!(
            "{}\n{}",
            day(&q.end),
            (def.of)(q).map_or("—".into(), |v| write(def.fmt, v))
        ));
    }
    if lo < 0.0 {
        p.line_segment(
            [pos2(plot.left(), fy(0.0)), pos2(plot.right(), fy(0.0))],
            Stroke::new(1.0, t.border),
        );
    }
}

/// A tooltip on text already painted.
trait Tip {
    fn on(self, ui: &Ui, text: &str);
}

impl Tip for Rect {
    fn on(self, ui: &Ui, text: &str) {
        ui.interact(
            self,
            ui.id().with(("tip", text, self.min.x as i32, self.min.y as i32)),
            Sense::hover(),
        )
        .on_hover_text(text);
    }
}

fn table(ui: &mut Ui, t: &Theme, r: Rect, title: &str, rows: &[&RowDef], all: &[Period], shown: &[Period]) {
    card(ui, t, r);
    let p = ui.painter().clone();
    let head = r.top() + HEAD_H / 2.0 + 1.0;
    p.text(
        pos2(r.left() + 14.0, head),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(13.0),
        t.text,
    );
    let left = r.left() + NAME_W + SPARK_W;
    let col = (r.right() - 14.0 - left) / shown.len().max(1) as f32;
    let x = |i: usize| left + (i + 1) as f32 * col;
    let quarterly = all.len() > 1
        && opentern_data::curves::day_of(&all[all.len() - 1].end)
            .zip(opentern_data::curves::day_of(&all[all.len() - 2].end))
            .is_some_and(|(a, b)| a - b < 200);
    for (i, q) in shown.iter().enumerate() {
        p.text(
            pos2(x(i), head),
            Align2::RIGHT_CENTER,
            period_name(q, quarterly),
            theme::medium(11.5),
            t.text3,
        )
        .on(ui, &trf!("Closed on {}", day(&q.end)));
    }
    for (n, def) in rows.iter().enumerate() {
        let line = Rect::from_min_size(
            pos2(r.left() + 1.0, r.top() + HEAD_H + n as f32 * ROW_H),
            vec2(r.width() - 2.0, ROW_H),
        );
        if ui.rect_contains_pointer(line) {
            p.rect_filled(line, 0, t.hover_wash());
        }
        let y = line.center().y;
        super::clipped(
            ui,
            pos2(line.left() + 13.0, y),
            Align2::LEFT_CENTER,
            tr(def.name),
            theme::regular(12.5),
            t.text2,
            NAME_W - 22.0,
        );
        let trend: Vec<f32> = all[all.len().saturating_sub(16)..]
            .iter()
            .filter_map(|q| (def.of)(q))
            .map(|v| v as f32)
            .collect();
        let at = Rect::from_min_max(
            pos2(r.left() + NAME_W, line.top() + 6.0),
            pos2(r.left() + NAME_W + SPARK_W - 14.0, line.bottom() - 6.0),
        );
        spark(ui, t, at, &trend);
        for (i, q) in shown.iter().enumerate() {
            let v = (def.of)(q);
            let col: Color32 = match v {
                None => t.text3,
                Some(v) if v < 0.0 => t.down(),
                Some(_) if i + 1 == shown.len() => t.text,
                _ => t.text2,
            };
            p.text(
                pos2(x(i), y),
                Align2::RIGHT_CENTER,
                v.map_or("—".to_string(), |v| write(def.fmt, v)),
                theme::regular(12.5),
                col,
            );
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::drive::Driver;
    use crate::research::Page;

    /// A made-up company, kept as if downloaded before.
    pub(in crate::research) fn keep(dir: &std::path::Path) {
        let folder = company::folder(dir);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("companies.json"),
            r#"{"fields":["cik","name","ticker","exchange"],"data":[[7,"Example Corp","AAPL","Nasdaq"],[8,"Other Holdings","OTHR","NYSE"]]}"#,
        )
        .unwrap();
        let period = |end: String, k: f64| Period {
            end,
            values: [
                (Item::Revenue, 100e9 * k),
                (Item::NetIncome, 20e9 * k),
                (Item::OperatingCash, 25e9 * k),
                (Item::Capex, 5e9),
                (Item::Shares, 10e9),
                (Item::Equity, 80e9),
            ]
            .into_iter()
            .collect(),
        };
        let c = Company {
            cik: 7,
            ticker: "AAPL".into(),
            name: "Example Corp".into(),
            currency: "USD".into(),
            years: (2016..2026)
                .map(|y| period(format!("{y}-12-31"), 1.0 + f64::from(y - 2016) / 10.0))
                .collect(),
            quarters: [
                ("2025-03-31", 0.4),
                ("2025-06-30", 0.45),
                ("2025-09-30", 0.5),
                ("2025-12-31", 0.55),
            ]
            .map(|(d, k)| period(d.into(), k))
            .to_vec(),
            halves: false,
            fetched_at: 1,
        };
        std::fs::write(folder.join("CIK0000000007.json"), company::to_json(&c)).unwrap();
        // The same, as a Spanish company that reports twice a year.
        let spanish = Company {
            ticker: "ITX.MC".into(),
            currency: "EUR".into(),
            quarters: c.quarters[..3].to_vec(),
            halves: true,
            ..c
        };
        let folder = dir.join("cnmv");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("ITX.MC.json"), company::to_json(&spanish)).unwrap();
    }

    #[test]
    fn a_spanish_company_is_found_and_shows_its_halves() {
        let mut d = Driver::new("company-spain");
        keep(&d.dir.clone());
        d.app.open_research(Page::Company);
        d.texts();
        d.wait(|a| a.research.company.list.is_some() && a.research.company.loading.is_none());
        d.app.research.company.typed = "inditex".into();
        d.texts();
        d.texts();
        let at = d.text_rect("ITX.MC").unwrap();
        d.click(at.center());
        d.wait(|a| a.research.company.company.as_ref().is_some_and(|c| c.halves));
        d.app.research.company.quarterly = true;
        let texts = d.texts();
        // Against two halves before, not four quarters.
        for want in ["ITX.MC · EUR", "Half-years", "+25.00%"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        let chart = |id: &str| followed(&opentern_core::Symbol::bare(id));
        assert_eq!(chart("YAHOO:ITX.MC").as_deref(), Some("ITX.MC"));
        assert_eq!(chart("NYSE:TEF").as_deref(), Some("TEF"));
        assert_eq!(chart("YAHOO:XXX.MC"), None);
        assert_eq!(chart("BINANCE:BTCUSDT"), None);
    }

    #[test]
    fn a_company_shows_its_years_and_its_quarters() {
        let mut d = Driver::new("company-page");
        keep(&d.dir.clone());
        d.app.open_research(Page::Company);
        d.texts();
        d.wait(|a| a.research.company.company.is_some());
        let texts = d.texts();
        for want in ["Example Corp", "190B", "+5.56%", "2025", "Free cash flow", "20.0%"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        assert!(!texts.iter().any(|x| x == "Gross profit"), "never filed, no row");
        d.app.research.company.quarterly = true;
        let texts = d.texts();
        for want in ["Dec 25", "55B"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        assert!(!texts.iter().any(|x| x == "Return on equity"));
    }

    #[test]
    fn typing_a_name_finds_the_company() {
        let mut d = Driver::new("company-find");
        keep(&d.dir.clone());
        d.app.open_research(Page::Company);
        d.texts();
        d.wait(|a| a.research.company.list.is_some() && a.research.company.loading.is_none());
        d.app.research.company.typed = "other".into();
        d.texts();
        assert!(d.texts().iter().any(|x| x == "Other Holdings"));
        let at = d.text_rect("Other Holdings").unwrap();
        d.click(at.center());
        d.wait(|a| a.research.company.loading.is_none());
        // Listed, but nothing kept and no network in demo: it says so.
        assert!(d.app.research.company.error.is_some());
    }
}
