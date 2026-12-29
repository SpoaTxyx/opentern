//! Vehicles: what a special car bought abroad costs once registered in
//! Spain (`cost.rs`), and the sales the user writes down to compare
//! prices here and there (`sales.rs`). No source gives auction prices
//! that may be stored for free, so nothing is downloaded: only the ECB's
//! exchange rates already in the local database are read.

mod cost;
mod sales;

use crate::app::App;
use crate::dialogs::form_row_w;
use crate::housing::{change_color, figure_card, percent, plain};
use crate::i18n::{tr, trf};
use crate::icons::ph;
use crate::theme::{self, Theme};
use crate::widgets as w;
use cost::{Co2, Place};
use egui::{Align2, CornerRadius, Rect, Sense, Ui, pos2, vec2};
use jiff::civil::Date;
use sales::{CURRENCIES, Kind, Rates, Sale, amount};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const FORM_KEY: &str = "vehicle_cost";
const SALES_KEY: &str = "vehicle_sales";
/// Where sales this version can't read are kept, so none is lost.
const UNREAD_KEY: &str = "vehicle_sales_unread";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Cost,
    Sales,
}

const ROW: f32 = 30.0;
const LABEL_W: f32 = 160.0;
/// Under this the log's form takes one column, and the list loses some.
const SMALL: f32 = 620.0;

/// The calculator as typed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Form {
    car: String,
    price: String,
    currency: String,
    transport: String,
    paperwork: String,
    from: Place,
    made_there: bool,
    collector: bool,
    first: String,
    km: String,
    co2: Co2,
    grams: String,
    region: String,
    table: String,
}

impl Default for Form {
    fn default() -> Self {
        Form {
            car: String::new(),
            price: String::new(),
            currency: "EUR".into(),
            transport: String::new(),
            paperwork: String::new(),
            from: Place::Eu,
            made_there: false,
            collector: false,
            first: String::new(),
            km: String::new(),
            co2: Co2::default(),
            grams: String::new(),
            region: "Madrid".into(),
            table: String::new(),
        }
    }
}

impl Form {
    /// The sum's figures, with the price at `rate` units per euro.
    fn input(&self, rate: f64) -> Option<cost::Input> {
        let or_zero = |s: &str| if s.trim().is_empty() { Some(0.0) } else { amount(s) };
        Some(cost::Input {
            price: amount(&self.price).filter(|v| *v > 0.0)? / rate,
            transport: or_zero(&self.transport)?,
            paperwork: or_zero(&self.paperwork)?,
            from: self.from,
            made_there: self.made_there && self.from.has_preference(),
            collector: self.collector && !self.from.in_eu(),
            first: self.first.trim().parse().ok(),
            km: amount(&self.km),
            // A figure not typed yet is one that can't be shown.
            co2: match self.co2 {
                Co2::Known if amount(&self.grams).is_none() => Co2::Unproven,
                c => c,
            },
            grams: amount(&self.grams).unwrap_or(0.0),
            region: self.region.clone(),
            table: amount(&self.table).filter(|v| *v > 0.0),
        })
    }
}

/// A sale being written down.
#[derive(Clone, Debug)]
struct Draft {
    car: String,
    place: Place,
    kind: Kind,
    date: String,
    price: String,
    currency: String,
    km: String,
    link: String,
}

impl Draft {
    fn new(car: &str) -> Draft {
        Draft {
            car: car.trim().to_string(),
            place: Place::Spain,
            kind: Kind::Auction,
            date: jiff::Zoned::now().date().to_string(),
            price: String::new(),
            currency: "EUR".into(),
            km: String::new(),
            link: String::new(),
        }
    }

    fn sale(&self, rates: &Rates) -> Option<Sale> {
        let date: Date = self.date.trim().parse().ok()?;
        let price = amount(&self.price).filter(|v| *v > 0.0)?;
        let (rate, _) = rates.at(&self.currency, date)?;
        let car = self.car.trim();
        let link = self.link.trim();
        (!car.is_empty() && (link.is_empty() || is_web(link))).then(|| Sale {
            car: car.to_string(),
            place: self.place,
            kind: self.kind,
            date,
            price,
            currency: self.currency.clone(),
            eur: price / rate,
            km: amount(&self.km),
            link: link.to_string(),
        })
    }
}

fn is_web(link: &str) -> bool {
    link.starts_with("https://") || link.starts_with("http://")
}

/// The page's state for this launch.
#[derive(Default)]
pub struct Vehicles {
    tab: Tab,
    loaded: bool,
    form: Form,
    saved: Form,
    sales: Vec<Sale>,
    find: String,
    draft: Option<Draft>,
    /// The last sale deleted, and where it was.
    deleted: Option<(usize, Sale)>,
    rates: Rates,
    read: Option<Instant>,
    reading: Option<Receiver<Rates>>,
}

impl Vehicles {
    /// The ECB's rates, read off the UI thread, again now and then.
    fn refresh(&mut self, path: std::path::PathBuf, ctx: &egui::Context) {
        if let Some(rx) = &self.reading
            && let Ok(rates) = rx.try_recv()
        {
            (self.rates, self.read, self.reading) = (rates, Some(Instant::now()), None);
        }
        let empty = self.rates.0.iter().all(|(_, r)| r.is_empty());
        let every = Duration::from_secs(if empty { 5 } else { 1800 });
        if self.reading.is_none() && self.read.is_none_or(|at| at.elapsed() >= every) {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            let spawned = std::thread::Builder::new().name("vehicle-rates".into()).spawn(move || {
                let _ = tx.send(Rates::read(&path));
                ctx.request_repaint();
            });
            self.reading = spawned.is_ok().then_some(rx);
        }
        ctx.request_repaint_after(every);
    }

    /// The sales whose car has every word of `find`.
    fn matching(&self, find: &str) -> Vec<(usize, &Sale)> {
        let find = plain(find);
        let words: Vec<&str> = find.split_whitespace().collect();
        let mut v: Vec<(usize, &Sale)> = self
            .sales
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                let car = plain(&s.car);
                words.iter().all(|w| car.contains(w))
            })
            .collect();
        v.sort_by_key(|s| std::cmp::Reverse(s.1.date));
        v
    }
}

fn euros(v: f64) -> String {
    format!("{} €", crate::format::grouped(v, 0))
}

fn rate_text(rate: f64) -> String {
    let s = format!("{rate:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn text_field(ui: &mut Ui, text: &mut String, width: f32) -> egui::Response {
    ui.add(w::field(text).desired_width(width - 24.0))
}

fn unit(ui: &mut Ui, t: &Theme, text: &str) {
    ui.label(egui::RichText::new(text).color(t.text3).size(13.0));
}

fn currency_combo(ui: &mut Ui, id: &str, currency: &mut String) {
    w::combo(id)
        .width(76.0)
        .selected_text(currency.as_str())
        .show_ui(ui, |ui| {
            for c in CURRENCIES {
                w::option_value(ui, currency, c.to_string(), c);
            }
        });
}

fn place_combo(ui: &mut Ui, id: &str, place: &mut Place, all: &[Place]) {
    w::combo(id)
        .width(170.0)
        .selected_text(tr(place.name()))
        .show_ui(ui, |ui| {
            for p in all {
                w::option_value(ui, place, *p, tr(p.name()));
            }
        });
}

fn date_field(ui: &mut Ui, t: &Theme, id: &str, text: &mut String) {
    ui.add(w::field(text).hint_text("2012-05-20").desired_width(106.0));
    if let Some(d) = w::date_picker(ui, t, egui::Id::new(id), text.trim().parse().ok()) {
        *text = d.to_string();
    }
}

fn note(ui: &mut Ui, t: &Theme, text: &str) {
    ui.horizontal_top(|ui| {
        ui.label(egui::RichText::new(ph::INFO).color(t.text3).size(13.0));
        ui.add(egui::Label::new(egui::RichText::new(text).color(t.text2).size(12.5)).wrap());
    });
}

impl App {
    /// The Vehicles page has the screen (its door is in use, and no
    /// chart opened from it or Settings took over).
    pub(crate) fn vehicles_open(&self) -> bool {
        self.home.is_vehicles() && self.mode() == crate::shell::Mode::Research && self.settings.is_none()
    }

    /// For screenshots: `OPENTERN_STILL=vehicles[:1]`, with made-up
    /// figures that aren't saved.
    pub(crate) fn vehicles_still(&mut self, tab: &str) {
        let block = crate::home::Block::Markets;
        if let Some(opt) = crate::home::options(block).iter().find(|o| o.id == "vehicles") {
            self.open_home_option(block, opt);
        }
        let v = &mut self.vehicles;
        v.loaded = true;
        v.form = Form {
            car: "Sample Coupé".into(),
            price: "62,000".into(),
            transport: "2,400".into(),
            paperwork: "1,500".into(),
            from: Place::Us,
            first: "1994-06-15".into(),
            km: "88,000".into(),
            co2: Co2::NeverRequired,
            ..Form::default()
        };
        v.saved = v.form.clone();
        let sale = |place, kind, date: &str, eur| Sale {
            car: "Sample Coupé".into(),
            place,
            kind,
            date: date.parse().unwrap_or_default(),
            price: eur,
            currency: "EUR".into(),
            eur,
            km: None,
            link: String::new(),
        };
        v.sales = vec![
            sale(Place::Spain, Kind::Sold, "2026-11-20", 98_000.0),
            sale(Place::Spain, Kind::Auction, "2026-09-12", 91_500.0),
            sale(Place::Spain, Kind::Asking, "2026-12-02", 119_000.0),
            sale(Place::Us, Kind::Auction, "2026-10-05", 61_000.0),
            sale(Place::Eu, Kind::Auction, "2026-08-30", 72_500.0),
        ];
        if tab == "1" {
            v.tab = Tab::Sales;
        } else if tab == "2" {
            v.tab = Tab::Sales;
            v.draft = Some(Draft::new("Sample Coupé"));
        }
    }

    fn load_vehicles(&mut self) {
        let v = &mut self.vehicles;
        if std::mem::replace(&mut v.loaded, true) {
            return;
        }
        let form = self.store.value(FORM_KEY).and_then(|s| serde_json::from_str(&s).ok());
        v.form = form.unwrap_or_default();
        v.saved = v.form.clone();
        if let Some(raw) = self.store.value(SALES_KEY) {
            match serde_json::from_str(&raw) {
                Ok(s) => v.sales = s,
                Err(_) => {
                    let _ = self.store.set_value(UNREAD_KEY, &raw);
                }
            }
        }
    }

    fn save_sales(&mut self) {
        if let Ok(s) = serde_json::to_string(&self.vehicles.sales) {
            let _ = self.store.set_value(SALES_KEY, &s);
        }
    }

    pub(crate) fn vehicles_page(&mut self, ui: &mut Ui, t: &Theme) {
        self.load_vehicles();
        let path = self.history_path();
        self.vehicles.refresh(path, ui.ctx());
        let area = ui.max_rect().shrink2(vec2(28.0, 20.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.set_clip_rect(area.intersect(ui.clip_rect()));
        let ui = &mut child;
        ui.label(
            egui::RichText::new(tr("Vehicles"))
                .font(theme::semibold(24.0))
                .color(t.text),
        );
        ui.add_space(10.0);
        let tabs = [(Tab::Cost, tr("Cost in Spain")), (Tab::Sales, tr("Sales log"))];
        w::segmented(ui, t, &mut self.vehicles.tab, &tabs);
        ui.add_space(12.0);
        match self.vehicles.tab {
            Tab::Cost => self.vehicle_cost(ui, t),
            Tab::Sales => self.vehicle_sales(ui, t),
        }
        // Written once the field is left, not at every key.
        if self.vehicles.form != self.vehicles.saved && ui.memory(|m| m.focused().is_none()) {
            self.vehicles.saved = self.vehicles.form.clone();
            if let Ok(s) = serde_json::to_string(&self.vehicles.saved) {
                let _ = self.store.set_value(FORM_KEY, &s);
            }
        }
    }

    fn vehicle_cost(&mut self, ui: &mut Ui, t: &Theme) {
        let today = jiff::Zoned::now().date();
        let v = &mut self.vehicles;
        let rate = v.rates.at(&v.form.currency, today);
        egui::ScrollArea::vertical()
            .id_salt("vehicle-cost")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let width = ui.available_width() - 8.0;
                let gap = 32.0;
                let side = (width - gap - 420.0).min(460.0);
                if side >= 300.0 {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        column(ui, 420.0, |ui| cost_form(ui, t, &mut v.form, rate.as_ref()));
                        ui.add_space(gap);
                        column(ui, side, |ui| cost_result(ui, t, v, rate.as_ref(), today));
                    });
                } else {
                    let width = width.min(520.0);
                    // The total is below the form: seen without scrolling.
                    if let Some(i) = rate.as_ref().and_then(|(r, _)| v.form.input(*r)) {
                        column(ui, width, |ui| total_row(ui, t, cost::cost(&i, today).total));
                        ui.add_space(6.0);
                    }
                    column(ui, width, |ui| cost_form(ui, t, &mut v.form, rate.as_ref()));
                    ui.add_space(14.0);
                    column(ui, width, |ui| cost_result(ui, t, v, rate.as_ref(), today));
                }
            });
    }

    fn vehicle_sales(&mut self, ui: &mut Ui, t: &Theme) {
        let mut save = false;
        let v = &mut self.vehicles;
        ui.horizontal(|ui| {
            w::search_field(ui, t, &mut v.find, tr("Find a car"), 220.0);
            if v.draft.is_none() && w::button(ui, w::Kind::Primary, true, Some(ph::PLUS), tr("Add a sale")).clicked() {
                v.draft = Some(Draft::new(&v.find));
            }
            if let Some((at, sale)) = &v.deleted
                && w::text_link(ui, t, tr("Undo delete")).clicked()
            {
                v.sales.insert((*at).min(v.sales.len()), sale.clone());
                v.deleted = None;
                save = true;
            }
        });
        ui.add_space(10.0);
        if v.draft.is_some() {
            save |= sale_form(ui, t, v);
            ui.add_space(10.0);
            // The form alone fills a small window.
            if v.draft.is_some() && ui.available_width() < SMALL {
                return;
            }
        }
        if v.sales.is_empty() {
            if v.draft.is_none() {
                ui.add_space(40.0);
                w::empty_state(ui, t, ph::CAR_PROFILE, tr("No sales written down yet"));
            }
        } else {
            save |= sales_table(ui, t, v);
        }
        if save {
            self.save_sales();
        }
    }
}

fn column(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        add(ui);
    });
}

fn cost_form(ui: &mut Ui, t: &Theme, f: &mut Form, rate: Option<&(f64, String)>) {
    // With the watchlist open on a small window the labels give way.
    let tight = ui.available_width() < 400.0;
    let label_w = if tight { 120.0 } else { LABEL_W };
    let row = |ui: &mut Ui, label: &str, add: &mut dyn FnMut(&mut Ui)| {
        let w = if tight && label.is_empty() { 0.0 } else { label_w };
        form_row_w(ui, t, w, label, |ui| add(ui))
    };
    row(ui, tr("Car"), &mut |ui| {
        text_field(ui, &mut f.car, 230.0);
    });
    row(ui, tr("Bought in"), &mut |ui| {
        place_combo(ui, "vehicle-from", &mut f.from, &Place::ALL[1..]);
    });
    row(ui, tr("Price paid"), &mut |ui| {
        text_field(ui, &mut f.price, 130.0);
        currency_combo(ui, "vehicle-currency", &mut f.currency);
    });
    if f.currency != "EUR" {
        row(ui, "", &mut |ui| match rate {
            Some((r, day)) => {
                let rate = format!("{} {}", rate_text(*r), f.currency);
                unit(ui, t, &trf!("1 EUR = {rate} · ECB, {day}", rate = rate, day = day));
            }
            None => {
                ui.label(
                    egui::RichText::new(tr("No recent ECB rate for this currency"))
                        .color(t.warn)
                        .size(13.0),
                );
            }
        });
    }
    row(ui, tr("Transport and insurance"), &mut |ui| {
        text_field(ui, &mut f.transport, 130.0);
        unit(ui, t, "€");
    });
    row(ui, tr("Approval and plates"), &mut |ui| {
        text_field(ui, &mut f.paperwork, 130.0);
        unit(ui, t, "€");
    });
    row(ui, tr("First registered"), &mut |ui| {
        date_field(ui, t, "vehicle-first", &mut f.first);
    });
    row(ui, tr("Kilometres"), &mut |ui| {
        text_field(ui, &mut f.km, 130.0);
        unit(ui, t, "km");
    });
    if f.from.has_preference() {
        row(ui, "", &mut |ui| {
            w::checkbox(ui, &mut f.made_there, tr("Made there, with proof of origin"));
        });
    }
    if !f.from.in_eu() {
        row(ui, "", &mut |ui| {
            w::checkbox(ui, &mut f.collector, tr("Collectors' piece for customs"));
        });
    }
    let co2 = |c| match c {
        Co2::Known => tr("Known"),
        Co2::Unproven => tr("Can't be shown"),
        Co2::NeverRequired => tr("Never had to be measured"),
    };
    row(ui, tr("Official CO₂"), &mut |ui| {
        w::combo("vehicle-co2")
            .width(if f.co2 == Co2::Known { 110.0 } else { 200.0 })
            .selected_text(co2(f.co2))
            .show_ui(ui, |ui| {
                for c in [Co2::Known, Co2::Unproven, Co2::NeverRequired] {
                    w::option_value(ui, &mut f.co2, c, co2(c));
                }
            });
        if f.co2 == Co2::Known {
            text_field(ui, &mut f.grams, 70.0);
            unit(ui, t, "g/km");
        }
    });
    row(ui, tr("Region"), &mut |ui| {
        w::combo("vehicle-region")
            .width(200.0)
            .selected_text(f.region.as_str())
            .show_ui(ui, |ui| {
                for (name, _) in cost::REGIONS {
                    w::option_value(ui, &mut f.region, name.to_string(), name);
                }
            });
    });
    row(ui, tr("Official price as new"), &mut |ui| {
        text_field(ui, &mut f.table, 110.0);
        unit(ui, t, "€");
        if w::text_link(ui, t, tr("2026 table"))
            .on_hover_text(tr(
                "Find the car in the Finance Ministry's table; its age is taken off here.",
            ))
            .clicked()
        {
            crate::app::open_url(cost::VALUES);
        }
    });
}

fn total_row(ui: &mut Ui, t: &Theme, total: f64) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
    let p = ui.painter();
    p.text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        tr("Total in Spain"),
        theme::semibold(15.0),
        t.text,
    );
    p.text(
        rect.right_center(),
        Align2::RIGHT_CENTER,
        euros(total),
        theme::semibold(20.0),
        t.text,
    );
}

fn cost_result(ui: &mut Ui, t: &Theme, v: &Vehicles, rate: Option<&(f64, String)>, today: Date) {
    let Some(input) = rate.and_then(|(r, _)| v.form.input(*r)) else {
        ui.add_space(40.0);
        w::empty_state(ui, t, ph::CALCULATOR, tr("Enter the price to see the total"));
        return;
    };
    let c = cost::cost(&input, today);
    let width = ui.available_width();
    for l in &c.lines {
        let tall = if l.tax.is_some() { 40.0 } else { 26.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(width, tall), Sense::hover());
        let y = rect.top() + 12.0;
        let p = ui.painter();
        p.text(
            pos2(rect.left(), y),
            Align2::LEFT_CENTER,
            tr(l.what.name()),
            theme::regular(13.5),
            t.text,
        );
        p.text(
            pos2(rect.right(), y),
            Align2::RIGHT_CENTER,
            euros(l.amount),
            theme::medium(13.5),
            t.text,
        );
        if let (Some((base, pct)), Some((rule, url))) = (l.tax, l.source) {
            let at = Rect::from_min_size(pos2(rect.left(), rect.top() + 21.0), vec2(width, 17.0));
            let mut row = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(at)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            let of = trf!("{pct} % of {base}", pct = pct, base = euros(base));
            row.label(egui::RichText::new(of).color(t.text3).size(12.0));
            if w::text_link(&mut row, t, rule).clicked() {
                crate::app::open_url(url);
            }
        }
    }
    w::hdivider(ui, t, width);
    total_row(ui, t, c.total);
    // Against what the same car sold for here.
    let here = if v.form.car.trim().is_empty() {
        Vec::new()
    } else {
        sales::split(v.matching(&v.form.car).into_iter().map(|(_, s)| s)).0
    };
    let n = here.len();
    if let Some(mid) = sales::median(here) {
        let diff = (mid / c.total - 1.0) * 100.0;
        ui.add_space(4.0);
        figure_card(
            ui,
            t,
            width,
            (
                &trf!("Median sold in Spain, {n} in your log", n = n),
                &euros(mid),
                &trf!("{diff} against this total", diff = percent(Some(diff))),
            ),
            t.text,
        );
    }
    ui.add_space(8.0);
    for n in &c.notes {
        note(ui, t, tr(n));
    }
    note(
        ui,
        t,
        &trf!(
            "Rules read on {date}. An estimate, not tax advice. Not covered: the Canary Islands, Ceuta and Melilla, motorcycles, motorhomes, exemptions and reductions.",
            date = cost::CHECKED
        ),
    );
}

/// The form for a new sale. True when one was added.
fn sale_form(ui: &mut Ui, t: &Theme, v: &mut Vehicles) -> bool {
    let Some(d) = v.draft.as_mut() else { return false };
    let mut done = None;
    let stacked = ui.available_width() < SMALL;
    let half = if stacked {
        ui.available_width()
    } else {
        (ui.available_width() - 24.0) / 2.0
    };
    let label = if half < 340.0 { 90.0 } else { 120.0 };
    let field = half - label - 16.0;
    let dir = if stacked {
        egui::Layout::top_down(egui::Align::Min)
    } else {
        egui::Layout::left_to_right(egui::Align::Min)
    };
    ui.with_layout(dir, |ui| {
        column(ui, half, |ui| {
            form_row_w(ui, t, label, tr("Car"), |ui| {
                text_field(ui, &mut d.car, field.min(230.0));
            });
            form_row_w(ui, t, label, tr("Sold in"), |ui| {
                place_combo(ui, "sale-place", &mut d.place, &Place::ALL);
            });
            form_row_w(ui, t, label, tr("Price"), |ui| {
                text_field(ui, &mut d.price, 110.0);
                currency_combo(ui, "sale-currency", &mut d.currency);
            });
            form_row_w(ui, t, label, tr("Kilometres"), |ui| {
                text_field(ui, &mut d.km, 110.0);
            });
        });
        ui.add_space(8.0);
        column(ui, half, |ui| {
            form_row_w(ui, t, label, tr("Type"), |ui| {
                w::combo("sale-kind")
                    .width(150.0)
                    .selected_text(tr(d.kind.name()))
                    .show_ui(ui, |ui| {
                        for k in Kind::ALL {
                            w::option_value(ui, &mut d.kind, k, tr(k.name()));
                        }
                    });
            });
            form_row_w(ui, t, label, tr("Date"), |ui| {
                date_field(ui, t, "sale-date", &mut d.date)
            });
            form_row_w(ui, t, label, tr("Link"), |ui| {
                ui.add(
                    w::field(&mut d.link)
                        .hint_text("https://")
                        .desired_width(field.min(230.0) - 24.0),
                );
            });
            form_row_w(ui, t, label, "", |ui| {
                let sale = d.sale(&v.rates);
                if w::button(ui, w::Kind::Primary, sale.is_some(), None, tr("Add")).clicked() {
                    done = sale.map(Some);
                }
                if w::secondary(ui, tr("Cancel")).clicked() {
                    done = Some(None);
                }
            });
        });
    });
    // The one thing the form can't show by itself.
    if let Ok(on) = d.date.trim().parse::<Date>()
        && v.rates.at(&d.currency, on).is_none()
    {
        ui.label(
            egui::RichText::new(tr("No ECB rate for this currency on that day"))
                .color(t.warn)
                .size(12.5),
        );
    }
    match done {
        Some(sale) => {
            v.draft = None;
            let added = sale.is_some();
            v.sales.extend(sale);
            added
        }
        None => false,
    }
}

/// The medians and the list. True when the sales changed.
fn sales_table(ui: &mut Ui, t: &Theme, v: &mut Vehicles) -> bool {
    let shown: Vec<(usize, Sale)> = v.matching(&v.find).into_iter().map(|(i, s)| (i, s.clone())).collect();
    let (here, away) = sales::split(shown.iter().map(|(_, s)| s));
    let (n_here, n_away) = (here.len(), away.len());
    let (here, away) = (sales::median(here), sales::median(away));
    let premium = here.zip(away).map(|(h, a)| (h / a - 1.0) * 100.0);
    let money = |v: Option<f64>| v.map_or("—".into(), euros);
    let width = ui.available_width();
    let small = width < SMALL;
    let card = if small {
        (width - 12.0) / 2.0
    } else {
        (width - 24.0) / 3.0
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
        let sales = |n: usize| trf!("{n} sales", n = n);
        figure_card(
            ui,
            t,
            card,
            (tr("Median in Spain"), &money(here), &sales(n_here)),
            t.text,
        );
        figure_card(ui, t, card, (tr("Median abroad"), &money(away), &sales(n_away)), t.text);
        figure_card(
            ui,
            t,
            if small { width } else { card },
            (
                tr("Spain against abroad"),
                &percent(premium),
                tr("Asking prices left out"),
            ),
            change_color(t, premium),
        );
    });
    ui.add_space(8.0);
    if shown.is_empty() {
        w::empty_state(ui, t, ph::MAGNIFYING_GLASS, tr("No sales match"));
        return false;
    }
    // On a small window the price in its own currency gives way.
    let narrow = width < 900.0;
    let cols = if small {
        [0.0, 0.27, 0.0, 0.46, 0.0, 0.99]
    } else if narrow {
        [0.0, 0.34, 0.54, 0.72, 0.0, 0.99]
    } else {
        [0.0, 0.30, 0.46, 0.60, 0.82, 0.99]
    };
    let last = width - 66.0;
    let x = |i: usize| 10.0 + cols[i] * (last - 10.0);
    let paint = |ui: &Ui, rect: Rect, cells: [(&str, egui::Color32); 6], font: egui::FontId| {
        for (i, (text, color)) in cells.into_iter().enumerate() {
            if (narrow && i == 4) || (small && i == 2) {
                continue;
            }
            let at = pos2(rect.left() + x(i), rect.center().y);
            if i >= 4 {
                ui.painter().text(at, Align2::RIGHT_CENTER, text, font.clone(), color);
            } else {
                let next = if small && i == 1 { 3 } else { i + 1 };
                let room = if i < 3 { x(next) - x(i) - 8.0 } else { 90.0 };
                let text = crate::format::elide_to(ui.painter(), text, &font, room);
                ui.painter().text(at, Align2::LEFT_CENTER, text, font.clone(), color);
            }
        }
    };
    let (head, _) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
    let c = t.text3;
    let titles = [
        (tr("Car"), c),
        (tr("Sold in"), c),
        (tr("Type"), c),
        (tr("Date"), c),
        (tr("Price"), c),
        (tr("In euros"), c),
    ];
    paint(ui, head, titles, theme::medium(12.0));
    w::hdivider(ui, t, width);
    let (mut delete, mut calculate) = (None, None);
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .id_salt("vehicle-sales")
        .auto_shrink([false; 2])
        .show_rows(ui, ROW, shown.len(), |ui, range| {
            for (i, s) in &shown[range] {
                let (rect, resp) = ui.allocate_exact_size(vec2(width, ROW), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(6), t.hover_wash());
                }
                let price = format!("{} {}", crate::format::grouped(s.price, 0), s.currency);
                let figure = if s.kind == Kind::Asking { t.text3 } else { t.text };
                paint(
                    ui,
                    rect,
                    [
                        (&s.car, t.text),
                        (tr(s.place.name()), t.text2),
                        (tr(s.kind.name()), t.text2),
                        (&s.date.to_string(), t.text2),
                        (&price, t.text2),
                        (&euros(s.eur), figure),
                    ],
                    theme::regular(13.0),
                );
                let icon = |ui: &Ui, k: f32, glyph: &str, tip: &str| {
                    let at = Rect::from_center_size(pos2(rect.right() - k, rect.center().y), vec2(26.0, 26.0));
                    let r = ui.interact(at, ui.id().with((glyph, i)), Sense::click());
                    let col = if r.hovered() { t.text } else { t.text3 };
                    w::paint_icon(ui.painter(), at.center(), glyph, 14.0, col);
                    r.on_hover_text(tip).clicked()
                };
                if s.place != Place::Spain && icon(ui, 42.0, ph::CALCULATOR, tr("Cost in Spain")) {
                    calculate = Some(s.clone());
                }
                if icon(ui, 14.0, ph::TRASH, tr("Delete")) {
                    delete = Some(*i);
                }
                if !s.link.is_empty() {
                    let resp = resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(&s.link);
                    if resp.clicked() {
                        crate::app::open_url(&s.link);
                    }
                }
            }
        });
    if let Some(s) = calculate {
        v.form = Form {
            car: s.car,
            price: s.price.to_string(),
            currency: s.currency,
            from: s.place,
            km: s.km.map(|k| k.to_string()).unwrap_or_default(),
            // The rest is about the car, not the sale.
            region: v.form.region.clone(),
            ..Form::default()
        };
        v.tab = Tab::Cost;
    }
    match delete {
        Some(i) => {
            v.deleted = Some((i, v.sales.remove(i)));
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;

    #[test]
    fn the_total_and_the_comparison_show() {
        let mut d = Driver::new("vehicles");
        d.app.vehicles_still("");
        assert!(d.app.vehicles_open());
        d.frame(vec![]);
        // 62,000 + 2,400; duty 6,440; VAT 14,876.40; 12 % of 62,000; 1,500.
        let texts = d.texts();
        for want in ["94,656 €", "6,440 €", "7,440 €", "94,750 €", "10 % of 64,400 €"] {
            assert!(texts.iter().any(|x| x.contains(want)), "{want}: {texts:?}");
        }
        d.app.vehicles.tab = Tab::Sales;
        d.frame(vec![]);
        let texts = d.texts();
        for want in ["94,750 €", "66,750 €", "+41.95%", "119,000 €"] {
            assert!(texts.iter().any(|x| x.contains(want)), "{want}: {texts:?}");
        }
        assert_eq!(d.app.panics, 0);
    }

    #[test]
    fn a_sale_can_be_added_on_the_smallest_window() {
        let mut d = Driver::new("vehicles-small");
        d.screen = vec2(1000.0, 640.0);
        d.app.layout.widget = Some(crate::shell::Widget::Watchlist);
        d.app.vehicles_still("2");
        d.frame(vec![]);
        d.frame(vec![]);
        let list = d.app.layout.widget.is_some();
        assert!(list);
        for want in ["Add", "Cancel", "Link"] {
            let at = d.text_rects(want);
            assert!(
                at.iter().any(|r| r.right() < 640.0 && r.bottom() < 620.0),
                "{want}: {at:?}"
            );
        }
    }

    #[test]
    fn sales_come_back_and_unreadable_ones_are_kept() {
        let mut d = Driver::new("vehicle-sales");
        d.app.vehicles_still("1");
        let all = d.app.vehicles.sales.clone();
        d.app.save_sales();
        d.app.vehicles = Vehicles::default();
        d.app.load_vehicles();
        assert_eq!(d.app.vehicles.sales, all);
        d.app.store.set_value(SALES_KEY, "[{\"new\":1}]").unwrap();
        d.app.vehicles = Vehicles::default();
        d.app.load_vehicles();
        assert!(d.app.vehicles.sales.is_empty());
        assert_eq!(d.app.store.value(UNREAD_KEY).as_deref(), Some("[{\"new\":1}]"));
    }

    #[test]
    fn a_draft_needs_a_car_a_price_a_rate_and_a_real_link() {
        let rates = Rates(vec![("USD", vec![("2026-12-18".into(), 1.25)])]);
        let good = Draft {
            car: " 911 ".into(),
            price: "50.000".into(),
            currency: "USD".into(),
            date: "2026-12-20".into(),
            ..Draft::new("")
        };
        let s = good.sale(&rates).unwrap();
        assert_eq!((s.car.as_str(), s.eur), ("911", 40_000.0));
        for bad in [
            Draft {
                car: " ".into(),
                ..good.clone()
            },
            Draft {
                price: "0".into(),
                ..good.clone()
            },
            Draft {
                date: "2026-10-01".into(),
                ..good.clone()
            },
            Draft {
                link: "javascript:x".into(),
                ..good.clone()
            },
        ] {
            assert_eq!(bad.sale(&rates), None, "{bad:?}");
        }
    }
}
