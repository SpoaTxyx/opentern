//! The home menu: the app opens on a simple directory of its four
//! blocks (Markets, Research, Data, Lab) instead of dropping the user
//! straight into a chart. Picking a block opens its own full-page
//! directory of large cards; picking a card goes to the existing screen
//! for it (nothing is duplicated), with a collapsible side menu of the
//! block's options while working. Categories with no source yet are
//! marked as planned, never as buttons that look alive.
//!
//! The navigation state is transient on purpose: every launch starts
//! at Home, while the layout, symbol, language and saved state stay
//! exactly as they were underneath.

use crate::app::App;
use crate::dialogs::Modal;
use crate::i18n::{date, nt, tr};
use crate::icons::ph;
use crate::research::Page;
use crate::shell::{Mode, Section, Tab, Widget};
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, CornerRadius, Layout, Margin, Sense, Stroke, Ui, pos2, vec2};
use opentern_data::world::Class;

/// One of the four top-level blocks of the directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Markets,
    Research,
    Data,
    Lab,
}

impl Block {
    pub const ALL: [Block; 4] = [Block::Markets, Block::Research, Block::Data, Block::Lab];

    pub fn title(self) -> &'static str {
        match self {
            Block::Markets => nt!("Markets"),
            Block::Research => nt!("Research"),
            Block::Data => nt!("Data"),
            Block::Lab => nt!("Lab"),
        }
    }

    fn desc(self) -> &'static str {
        match self {
            Block::Markets => nt!("Stocks, crypto, bonds, currencies and every other asset family"),
            Block::Research => nt!("Macro and cycle, the data calendar and company fundamentals"),
            Block::Data => nt!("Data providers and APIs, their cost, connections and keys"),
            Block::Lab => nt!("Your own indicators, formulas and indices"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Block::Markets => ph::CHART_LINE_UP,
            Block::Research => ph::GLOBE,
            Block::Data => ph::DATABASE,
            Block::Lab => ph::FLASK,
        }
    }

    /// The section of the window's first row its doors belong to.
    pub fn section(self) -> Section {
        match self {
            Block::Markets | Block::Research => Section::Research,
            Block::Data | Block::Lab => Section::Home,
        }
    }

    /// How many of the block's doors already lead somewhere real.
    fn ready(self) -> (usize, usize) {
        let opts = options(self);
        (opts.iter().filter(|o| o.status != Status::Planned).count(), opts.len())
    }
}

/// Whether a door already leads to a working screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// A working screen exists.
    Available,
    /// Something real exists, but the family is far from complete.
    Partial,
    /// No source yet: shown as planned, with nothing invented.
    Planned,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Status::Available => nt!("Available"),
            Status::Partial => nt!("Partial"),
            Status::Planned => nt!("Planned"),
        }
    }

    fn color(self, t: &Theme) -> egui::Color32 {
        match self {
            Status::Available => t.pos,
            Status::Partial => t.warn,
            Status::Planned => t.text3,
        }
    }
}

/// Where a card leads: an existing screen, or the planned notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dest {
    ResearchUs,
    ResearchCrypto,
    /// The world board, on one kind of market.
    World(Class),
    /// Research, on its macro page.
    Macro,
    /// Research, on the yield curves.
    Curve,
    /// Research, on a company's accounts.
    Company,
    Providers,
    Indicators,
    Formula,
    Indices,
    RealEstate,
    Rounds,
    Planned,
}

/// One door inside a block. The catalog is data, so adding a source
/// later is one more entry here, not a new menu.
pub struct OptionDef {
    pub id: &'static str,
    title: &'static str,
    desc: &'static str,
    icon: &'static str,
    pub status: Status,
    dest: Dest,
}

const MARKETS: &[OptionDef] = &[
    OptionDef {
        id: "stocks",
        title: nt!("Stocks and indices"),
        desc: nt!(
            "US stocks today, index ETFs (SPY/QQQ/DIA/IWM) and daily Twelve Data bars, with the market map and watchlists"
        ),
        icon: ph::CHART_LINE,
        status: Status::Partial,
        dest: Dest::ResearchUs,
    },
    OptionDef {
        id: "crypto",
        title: nt!("Cryptocurrencies"),
        desc: nt!("Spot prices, the crypto map and on-chain series in the local database"),
        icon: ph::CURRENCY_BTC,
        status: Status::Partial,
        dest: Dest::ResearchCrypto,
    },
    OptionDef {
        id: "bonds",
        title: nt!("Bonds and rates"),
        desc: nt!(
            "US Treasury curve, bills, breakevens and spreads (UST:), federal debt, TGA cash and budget (FD:) with recent auctions, and the NY Fed recession probability derived locally (NYFED:REC_PROB); CME FedWatch, ICE MOVE and Cboe put/call stay manual or licensed"
        ),
        icon: ph::BANK,
        status: Status::Partial,
        dest: Dest::Curve,
    },
    OptionDef {
        id: "fx",
        title: nt!("Currencies"),
        desc: nt!("Daily ECB reference fixings for the main pairs, crosses derived locally; not tradable prices"),
        icon: ph::CURRENCY_DOLLAR,
        status: Status::Partial,
        dest: Dest::World(Class::Currencies),
    },
    OptionDef {
        id: "commodities",
        title: nt!("Commodities"),
        desc: nt!(
            "Energy spot prices and weekly inventories from the EIA (EIA:); metals and agriculture as monthly IMF averages (IMF:), daily symbols on labelled Yahoo"
        ),
        icon: ph::DIAMOND,
        status: Status::Partial,
        dest: Dest::World(Class::Commodities),
    },
    OptionDef {
        id: "options",
        title: nt!("Options"),
        desc: nt!("BTC/ETH DVOL implied volatility (DERIBIT:) in the local database; option chains stay planned"),
        icon: ph::PERCENT,
        status: Status::Partial,
        dest: Dest::ResearchCrypto,
    },
    OptionDef {
        id: "derivatives",
        title: nt!("Derivatives"),
        desc: nt!(
            "Daily BTC/ETH funding, open interest and liquidations from CryptoQuant Basic with your free key (CQ:), and weekly CFTC COT speculative positioning (COT:) for indices, rates, FX, energy, metals and bitcoin; perpetual prices stay on the exchange symbols"
        ),
        icon: ph::ARROWS_LEFT_RIGHT,
        status: Status::Partial,
        dest: Dest::Macro,
    },
    OptionDef {
        id: "real-estate",
        title: nt!("Real estate"),
        desc: nt!("House prices and rents by region and province in Spain, and by state and metro area in the US"),
        icon: ph::BARN,
        status: Status::Partial,
        dest: Dest::RealEstate,
    },
    OptionDef {
        id: "vehicles",
        title: nt!("Vehicles"),
        desc: nt!("Special cars only: local market against origin, planned"),
        icon: ph::TREND_UP,
        status: Status::Planned,
        dest: Dest::Planned,
    },
];

const RESEARCH: &[OptionDef] = &[
    OptionDef {
        id: "macro",
        title: nt!("Macro and cycle"),
        desc: nt!("Cycle database for the US, Spain and the euro area, with provenance"),
        icon: ph::PULSE,
        status: Status::Available,
        dest: Dest::Macro,
    },
    OptionDef {
        id: "calendar",
        title: nt!("Data calendar"),
        desc: nt!("Upcoming US data releases from FRED, beside the macro strip"),
        icon: ph::CALENDAR_DOTS,
        status: Status::Partial,
        dest: Dest::Macro,
    },
    OptionDef {
        id: "rounds",
        title: nt!("Private rounds"),
        desc: nt!("Money raised by private companies and funds in the US, as filed with the SEC"),
        icon: ph::HANDSHAKE,
        status: Status::Partial,
        dest: Dest::Rounds,
    },
    OptionDef {
        id: "fundamentals",
        title: nt!("Fundamentals"),
        desc: nt!("SEC filings for US companies: income, balance sheet and ratios"),
        icon: ph::RECEIPT,
        status: Status::Partial,
        dest: Dest::Company,
    },
];

const DATA: &[OptionDef] = &[
    OptionDef {
        id: "providers",
        title: nt!("Providers and APIs"),
        desc: nt!("Every source, filterable by Macro / TradFi / Crypto and by cost"),
        icon: ph::PLUGS,
        status: Status::Available,
        dest: Dest::Providers,
    },
    OptionDef {
        id: "connections",
        title: nt!("Connections and keys"),
        desc: nt!("What is connected, when it last synced, and your keys on this PC only"),
        icon: ph::LOCK_SIMPLE,
        status: Status::Available,
        dest: Dest::Providers,
    },
];

const LAB: &[OptionDef] = &[
    OptionDef {
        id: "indicators",
        title: nt!("Indicators"),
        desc: nt!("Built-in indicators and your own scripts on the chart"),
        icon: ph::FUNCTION,
        status: Status::Available,
        dest: Dest::Indicators,
    },
    OptionDef {
        id: "formulas",
        title: nt!("Formulas and spreads"),
        desc: nt!("Ratios and differences between symbols, like A/B in the search"),
        icon: ph::CALCULATOR,
        status: Status::Available,
        dest: Dest::Formula,
    },
    OptionDef {
        id: "indices",
        title: nt!("Your own indices"),
        desc: nt!("Equal-weighted baskets of symbols, chartable like any symbol"),
        icon: ph::STACK,
        status: Status::Available,
        dest: Dest::Indices,
    },
];

/// The doors of a block, in directory order.
pub fn options(block: Block) -> &'static [OptionDef] {
    match block {
        Block::Markets => MARKETS,
        Block::Research => RESEARCH,
        Block::Data => DATA,
        Block::Lab => LAB,
    }
}

fn find(block: Block, id: &str) -> Option<&'static OptionDef> {
    options(block).iter().find(|o| o.id == id)
}

/// Where the user is in the directory. `Working` means an existing
/// screen (or a planned notice) is showing, with the block's side
/// menu beside it when the door belongs to a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Home,
    Section(Block),
    Working { block: Option<Block>, id: &'static str },
}

const SIDE_KEY: &str = "side_menu";

/// The directory's navigation state for this launch.
#[derive(Clone, Copy, Debug)]
pub struct HomeNav {
    pub view: View,
    /// The working side menu shows (kept between launches).
    pub side_open: bool,
}

impl Default for HomeNav {
    fn default() -> Self {
        HomeNav {
            view: View::Home,
            side_open: true,
        }
    }
}

impl HomeNav {
    /// Headless runs (tests, drills) start on the charts, as before.
    pub fn for_launch(headless: bool) -> HomeNav {
        let mut nav = HomeNav::default();
        if headless {
            nav.view = View::Working {
                block: None,
                id: "charts",
            };
        }
        nav
    }

    /// The side menu as it was left.
    pub fn with_side(mut self, store: &opentern_core::Store) -> HomeNav {
        self.side_open = store.value(SIDE_KEY).as_deref() != Some("0");
        self
    }

    /// The full-page directory (Home or a block) has the screen.
    pub fn is_menu(&self) -> bool {
        matches!(self.view, View::Home | View::Section(_))
    }

    /// A planned door's notice has the screen (no data behind it yet).
    pub fn is_planned(&self) -> bool {
        match self.view {
            View::Working { block: Some(b), id } => find(b, id).is_some_and(|o| o.dest == Dest::Planned),
            View::Working { block: None, .. } => false,
            _ => false,
        }
    }

    /// The Real estate door is the one in use.
    pub fn is_real_estate(&self) -> bool {
        matches!(self.view, View::Working { block: Some(b), id }
            if find(b, id).is_some_and(|o| o.dest == Dest::RealEstate))
    }

    /// The block whose side menu belongs beside the working screen.
    pub fn working_block(&self) -> Option<Block> {
        match self.view {
            View::Working { block, .. } => block,
            _ => None,
        }
    }

    pub fn go_home(&mut self) {
        self.view = View::Home;
    }

    /// A screen of its own, with no block's side menu.
    pub fn show(&mut self, id: &'static str) {
        self.view = View::Working { block: None, id };
    }

    pub fn open_section(&mut self, block: Block) {
        self.view = View::Section(block);
    }

    pub fn open_option(&mut self, block: Block, id: &'static str) {
        self.view = View::Working { block: Some(block), id };
    }

    /// Leaving the directory for a screen reached some other way (the
    /// mode selector, a symbol pick, Settings): only the directory
    /// itself (or a page that covers the screen: a planned door's notice,
    /// the presets) is left behind, a working door keeps its side menu.
    pub fn leave_menu(&mut self, id: &'static str) {
        let presets = View::Working {
            block: None,
            id: "presets",
        };
        if self.is_menu() || self.is_planned() || self.view == presets {
            self.view = View::Working { block: None, id };
        }
    }
}

/// A major exchange clock: its city, IANA zone and usual local hours.
/// Holidays are not modelled, and the page says so.
struct Exchange {
    city: &'static str,
    zone: &'static str,
    open: (i8, i8),
    close: (i8, i8),
}

const EXCHANGES: &[Exchange] = &[
    Exchange {
        city: nt!("Madrid"),
        zone: "Europe/Madrid",
        open: (9, 0),
        close: (17, 30),
    },
    Exchange {
        city: nt!("London"),
        zone: "Europe/London",
        open: (8, 0),
        close: (16, 30),
    },
    Exchange {
        city: nt!("New York"),
        zone: "America/New_York",
        open: (9, 30),
        close: (16, 0),
    },
    Exchange {
        city: nt!("Tokyo"),
        zone: "Asia/Tokyo",
        open: (9, 0),
        close: (15, 0),
    },
    Exchange {
        city: nt!("Hong Kong"),
        zone: "Asia/Hong_Kong",
        open: (9, 30),
        close: (16, 0),
    },
    Exchange {
        city: nt!("Sydney"),
        zone: "Australia/Sydney",
        open: (10, 0),
        close: (16, 0),
    },
];

/// Inside usual hours on a weekday. No holiday calendar: the label
/// beside it says "usual hours" so nobody trades on it blindly.
fn in_usual_hours(z: &jiff::Zoned, open: (i8, i8), close: (i8, i8)) -> bool {
    use jiff::civil::Weekday;
    if matches!(z.weekday(), Weekday::Saturday | Weekday::Sunday) {
        return false;
    }
    let now = i32::from(z.hour()) * 60 + i32::from(z.minute());
    let from = i32::from(open.0) * 60 + i32::from(open.1);
    let until = i32::from(close.0) * 60 + i32::from(close.1);
    (from..until).contains(&now)
}

impl App {
    /// Opens a block door's existing screen. The view is set first, so
    /// the mode/settings switches below keep the side menu.
    pub(crate) fn open_home_option(&mut self, block: Block, opt: &'static OptionDef) {
        self.home.open_option(block, opt.id);
        match opt.dest {
            Dest::ResearchUs => {
                self.overview.market = opentern_data::overview::Market::Us;
                self.overview.sector = None;
                self.open_research(Page::Front);
            }
            Dest::ResearchCrypto => {
                self.overview.market = opentern_data::overview::Market::Crypto;
                self.overview.sector = None;
                self.open_research(Page::Front);
            }
            Dest::World(class) => {
                self.front.class = Some(class);
                self.front.chart = None;
                self.open_research(Page::World);
            }
            Dest::Macro => self.open_research(Page::Macro),
            Dest::Company => self.open_research(Page::Company),
            Dest::Rounds => self.open_research(Page::Rounds),
            Dest::Curve => self.open_research(Page::Curve),
            Dest::Providers => self.show_settings(crate::settings::Cat::Providers),
            Dest::Indicators => {
                self.settings = None;
                self.set_mode(Mode::Charts);
                let has = !self.store.favorites("indicator").is_empty();
                self.modal = Some(Modal::Indicators(crate::dialogs::Indicators::new(has)));
            }
            Dest::Formula => {
                self.settings = None;
                self.set_mode(Mode::Charts);
                self.modal = Some(Modal::Symbol(crate::dialogs::SymbolSearch::new("")));
            }
            Dest::Indices => {
                self.settings = None;
                self.set_mode(Mode::Charts);
                self.layout.tab = Some(Tab::Indices);
            }
            Dest::RealEstate => {
                self.settings = None;
                // Research, without asking for a market board this
                // page doesn't show.
                self.layout.mode = Mode::Research;
                self.layout.overview = true;
            }
            Dest::Planned => {}
        }
    }

    /// A page of the directory has the screen instead of a chart or
    /// Research: Home, a block, a planned notice or Real estate.
    pub(crate) fn directory_open(&self) -> bool {
        self.home.is_menu() || self.home.is_planned() || self.housing_open()
    }

    /// A block's directory; Research's doors are windows of its section,
    /// so it opens there.
    fn open_block(&mut self, block: Block) {
        if block == Block::Research {
            self.home.show("research");
            self.go_section(Section::Research);
        } else {
            self.home.open_section(block);
        }
    }

    /// Settings at `cat`, without the gear's toggle-off behaviour.
    pub(crate) fn show_settings(&mut self, cat: crate::settings::Cat) {
        self.home.leave_menu("settings");
        match &mut self.settings {
            Some(s) => s.cat = cat,
            None => self.settings = Some(crate::settings::SettingsPage::new(cat)),
        }
    }

    /// The discreet user corner: local preferences, no account.
    pub(crate) fn open_local_preferences(&mut self) {
        self.show_settings(crate::settings::Cat::General);
    }

    fn open_shortcut(&mut self, id: &'static str) {
        self.home.view = View::Working { block: None, id };
        match id {
            "charts" => {
                self.settings = None;
                self.set_mode(Mode::Charts);
            }
            "alerts" => {
                self.settings = None;
                self.layout.widget = Some(Widget::Alerts);
            }
            "presets" => self.open_presets(),
            _ => {}
        }
    }

    /// The full-page directory: Home, a block's doors, or a planned
    /// door's notice. Takes the chart area; everything underneath
    /// (layout, symbol, language) is untouched.
    pub(crate) fn home_page(&mut self, ui: &mut Ui, t: &Theme) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, t.bg);
        if self.housing_open() {
            self.housing_page(ui, t);
            return;
        }
        // The clocks tick by the minute.
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(20));
        let inner = area.shrink2(vec2(28.0, 20.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt(("home-menu", format!("{:?}", self.home.view)))
            .auto_shrink([false; 2])
            .show(&mut child, |ui| match self.home.view {
                View::Home => self.home_directory(ui, t),
                View::Section(block) => self.section_directory(ui, t, block),
                View::Working { .. } => self.planned_notice(ui, t),
            });
    }

    fn home_directory(&mut self, ui: &mut Ui, t: &Theme) {
        ui.label(
            egui::RichText::new(tr("Welcome"))
                .font(theme::semibold(26.0))
                .color(t.text),
        );
        let now = jiff::Zoned::now();
        ui.label(
            egui::RichText::new(format!("{} · {}", date(&now, "%A %-d %B %Y"), now.strftime("%H:%M")))
                .color(t.text2)
                .size(13.0),
        );
        ui.add_space(14.0);
        self.exchange_clocks(ui, t);
        ui.add_space(22.0);

        // The four blocks, large cards, two by two when there's room.
        let mut picked = None;
        let blocks: Vec<(Block, String, String, Option<Status>)> = Block::ALL
            .iter()
            .map(|b| {
                let (ready, total) = b.ready();
                (
                    *b,
                    tr(b.title()).to_string(),
                    format!(
                        "{}\n{}",
                        tr(b.desc()),
                        crate::i18n::trf!("{ready} of {total} doors open", ready = ready, total = total)
                    ),
                    None,
                )
            })
            .collect();
        card_grid(ui, t, &blocks, 150.0, |i| picked = Some(blocks[i].0));
        if let Some(block) = picked {
            self.open_block(block);
        }
        ui.add_space(22.0);

        ui.label(
            egui::RichText::new(tr("Shortcuts"))
                .font(theme::semibold(15.0))
                .color(t.text),
        );
        ui.add_space(8.0);
        let shortcuts: Vec<(&'static str, String, String, Option<Status>)> = vec![
            (
                "charts",
                tr("Charts").to_string(),
                tr("Your layout and active symbol, as you left them").to_string(),
                Some(Status::Available),
            ),
            (
                "presets",
                tr("Screen presets").to_string(),
                tr("Saved screen arrangements, like laptop-only and with-monitor").to_string(),
                Some(Status::Available),
            ),
            (
                "alerts",
                tr("Alerts").to_string(),
                tr("Price and data alerts, also to your phone").to_string(),
                Some(Status::Available),
            ),
        ];
        let mut picked = None;
        card_grid(ui, t, &shortcuts, 104.0, |i| picked = Some(shortcuts[i].0));
        if let Some(id) = picked {
            self.open_shortcut(id);
        }
        ui.add_space(22.0);

        // Discreet corner: local preferences and settings, no account.
        ui.horizontal(|ui| {
            if w::secondary(ui, tr("Local preferences")).clicked() {
                self.open_local_preferences();
            }
            if w::secondary(ui, tr("Settings")).clicked() {
                self.show_settings(crate::settings::Cat::General);
            }
            ui.label(
                egui::RichText::new(tr("No account: preferences and keys stay on this PC"))
                    .color(t.text3)
                    .size(11.5),
            );
        });
        ui.add_space(16.0);
    }

    fn exchange_clocks(&mut self, ui: &mut Ui, t: &Theme) {
        let now = jiff::Timestamp::now();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            for ex in EXCHANGES {
                let Ok(tz) = jiff::tz::TimeZone::get(ex.zone) else {
                    continue;
                };
                let z = now.to_zoned(tz);
                let open = in_usual_hours(&z, ex.open, ex.close);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        egui::RichText::new(tr(ex.city))
                            .font(theme::medium(12.0))
                            .color(t.text2),
                    );
                    ui.label(
                        egui::RichText::new(z.strftime("%H:%M").to_string())
                            .font(theme::semibold(16.0))
                            .color(t.text),
                    );
                    ui.label(
                        egui::RichText::new(if open {
                            tr("Usual hours: open")
                        } else {
                            tr("Usual hours: closed")
                        })
                        .color(if open { t.pos } else { t.text3 })
                        .size(11.0),
                    );
                });
            }
        });
        ui.label(
            egui::RichText::new(tr("Usual hours only: holidays are not included"))
                .color(t.text3)
                .size(11.0),
        );
    }

    fn section_directory(&mut self, ui: &mut Ui, t: &Theme, block: Block) {
        ui.label(
            egui::RichText::new(tr(block.title()))
                .font(theme::semibold(24.0))
                .color(t.text),
        );
        ui.label(egui::RichText::new(tr(block.desc())).color(t.text2).size(13.0));
        ui.add_space(18.0);
        let opts = options(block);
        let cards: Vec<(&'static OptionDef, String, String, Option<Status>)> = opts
            .iter()
            .map(|o| (o, tr(o.title).to_string(), tr(o.desc).to_string(), Some(o.status)))
            .collect();
        let mut picked = None;
        card_grid(ui, t, &cards, 132.0, |i| picked = Some(cards[i].0));
        if let Some(opt) = picked {
            self.open_home_option(block, opt);
        }
        ui.add_space(16.0);
    }

    fn planned_notice(&mut self, ui: &mut Ui, t: &Theme) {
        let (title, desc) = match self.home.view {
            View::Working { block: Some(b), id } => match find(b, id) {
                Some(o) => (tr(o.title).to_string(), tr(o.desc).to_string()),
                None => (String::new(), String::new()),
            },
            _ => (
                tr("Screen presets").to_string(),
                tr("Saved screen arrangements, like laptop-only and with-monitor").to_string(),
            ),
        };
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(ph::CLOCK)
                    .font(theme::regular(34.0))
                    .color(t.text3),
            );
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(title)
                    .font(theme::semibold(22.0))
                    .color(t.text),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(desc)
                    .color(t.text2)
                    .size(13.0),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(tr(
                    "Planned: no free source is wired in yet, so there is nothing to show here. It will appear in this directory when it lands.",
                ))
                .color(t.text3)
                .size(12.5),
            );
        });
    }

    pub(crate) fn set_side_menu(&mut self, open: bool) {
        self.home.side_open = open;
        let _ = self.store.set_value(SIDE_KEY, if open { "1" } else { "0" });
    }

    /// Brings a hidden side menu back (and hides it), where the section
    /// has one.
    pub(crate) fn side_menu_toggle(&mut self, ui: &mut Ui, t: &Theme) {
        let section = self.section();
        if self.home.is_menu() || self.home.working_block().is_none_or(|b| b.section() != section) {
            return;
        }
        let open = self.home.side_open;
        let tip = if open {
            tr("Hide this menu")
        } else {
            tr("Show this menu")
        };
        if w::bar_toggle(ui, t, Some(ph::SIDEBAR_SIMPLE), "", tip, open).clicked() {
            self.set_side_menu(!open);
        }
    }

    /// The working side menu: the block's doors beside the screen, so
    /// switching doors never means going back through the directory.
    /// It hides whole, and Home is always one click away.
    pub(crate) fn home_side_menu(&mut self, ui: &mut Ui, t: &Theme, block: Block) {
        let current = match self.home.view {
            View::Working { id, .. } => id,
            _ => "",
        };
        ui.spacing_mut().item_spacing.y = 2.0;
        // Header: Home, the block's name, and the collapse toggle.
        ui.horizontal(|ui| {
            // An icon alone: with its name it took the whole row, and the
            // title and the button to hide the menu fell off the panel.
            if side_button(ui, t, ph::SQUARES_FOUR, None, false)
                .on_hover_text(tr("Home"))
                .clicked()
            {
                self.home.go_home();
            }
            ui.label(
                egui::RichText::new(tr(block.title()))
                    .font(theme::semibold(13.5))
                    .color(t.text),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if side_button(ui, t, ph::CARET_DOUBLE_LEFT, None, false)
                    .on_hover_text(tr("Hide this menu"))
                    .clicked()
                {
                    self.set_side_menu(false);
                }
            });
        });
        ui.add_space(6.0);
        let mut picked = None;
        for opt in options(block) {
            let label = Some(tr(opt.title));
            let resp = side_button(ui, t, opt.icon, label, opt.id == current);
            if resp.on_hover_text(tr(opt.title)).clicked()
                && (opt.id != current || (opt.dest == Dest::RealEstate && !self.housing_open()))
            {
                picked = Some(opt);
            }
        }
        if let Some(opt) = picked {
            self.open_home_option(block, opt);
        }
        // The other blocks, one click away without going Home first.
        ui.add_space(10.0);
        ui.label(egui::RichText::new(tr("Sections")).color(t.text3).size(11.0));
        let mut section = None;
        for b in Block::ALL {
            if b == block {
                continue;
            }
            let label = Some(tr(b.title()));
            if side_button(ui, t, b.icon(), label, false)
                .on_hover_text(tr(b.title()))
                .clicked()
            {
                section = Some(b);
            }
        }
        if let Some(b) = section {
            self.open_block(b);
        }
    }
}

/// One row of the side menu: icon, and the label when expanded.
fn side_button(ui: &mut Ui, t: &Theme, icon: &str, label: Option<&str>, active: bool) -> egui::Response {
    let height = 32.0;
    let width = if label.is_some() { ui.available_width() } else { 32.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let p = ui.painter();
    if active {
        p.rect_filled(rect, CornerRadius::same(8), t.accent_soft());
    } else if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(8), t.hover_wash());
    }
    let col = if active { t.accent_ink() } else { t.text };
    p.text(
        pos2(rect.left() + 16.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        theme::regular(15.0),
        col,
    );
    if let Some(label) = label {
        p.text(
            pos2(rect.left() + 34.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            theme::medium(13.0),
            col,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Large cards in a grid: name, what's inside, and its status. Two or
/// three across when there's room, never compacted into a list.
fn card_grid<K>(
    ui: &mut Ui,
    t: &Theme,
    cards: &[(K, String, String, Option<Status>)],
    height: f32,
    mut picked: impl FnMut(usize),
) {
    let gap = 14.0;
    let width = ui.available_width();
    let cols = if width > 1080.0 {
        3
    } else if width > 620.0 {
        2
    } else {
        1
    };
    let card_w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
    for (row, chunk) in cards.chunks(cols).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (col, (_, title, desc, status)) in chunk.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(card_w, height), Sense::click());
                let p = ui.painter();
                let fill = if resp.hovered() { t.hovered(t.card) } else { t.card };
                p.rect_filled(rect, CornerRadius::same(12), fill);
                p.rect_stroke(
                    rect,
                    CornerRadius::same(12),
                    Stroke::new(1.0, if resp.hovered() { t.accent } else { t.border }),
                    egui::StrokeKind::Inside,
                );
                let inner = rect.shrink2(vec2(18.0, 14.0));
                let mut c = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                c.set_clip_rect(inner.intersect(ui.clip_rect()));
                c.spacing_mut().item_spacing.y = 5.0;
                c.add(
                    egui::Label::new(egui::RichText::new(title).font(theme::semibold(16.0)).color(t.text))
                        .selectable(false)
                        .wrap(),
                );
                c.add(
                    egui::Label::new(egui::RichText::new(desc).color(t.text2).size(12.5))
                        .selectable(false)
                        .wrap(),
                );
                if let Some(status) = status {
                    c.add_space(2.0);
                    c.add(
                        egui::Label::new(
                            egui::RichText::new(tr(status.label()))
                                .font(theme::medium(11.5))
                                .color(status.color(t)),
                        )
                        .selectable(false),
                    );
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    picked(row * cols + col);
                }
            }
        });
        ui.add_space(gap);
    }
}

/// The side menu's width.
pub const SIDE_W: f32 = 212.0;

/// The frame the side menu panel sits in.
pub fn side_frame(t: &Theme) -> egui::Frame {
    egui::Frame::new().fill(t.sidebar).inner_margin(Margin::symmetric(8, 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_directory_has_four_blocks_and_nine_market_doors() {
        assert_eq!(Block::ALL.len(), 4);
        assert_eq!(options(Block::Markets).len(), 9);
        let ids: Vec<&str> = Block::ALL
            .iter()
            .flat_map(|b| options(*b).iter().map(|o| o.id))
            .collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(ids.len(), unique.len(), "door ids are unique");
    }

    #[test]
    fn planned_doors_have_no_destination_yet() {
        for block in Block::ALL {
            for opt in options(block) {
                assert_eq!(
                    opt.status == Status::Planned,
                    opt.dest == Dest::Planned,
                    "{}: planned means no screen behind it",
                    opt.id
                );
            }
        }
        // The Lab is indicators, formulas and indices: no backtesting.
        assert!(find(Block::Lab, "backtesting").is_none());
        assert_eq!(options(Block::Lab).len(), 3);
    }

    #[test]
    fn navigation_starts_at_home_and_keeps_the_side_menu_choice() {
        let mut nav = HomeNav::default();
        assert_eq!(nav.view, View::Home);
        assert!(nav.is_menu());
        nav.side_open = false;
        nav.open_section(Block::Markets);
        assert_eq!(nav.view, View::Section(Block::Markets));
        // Commodities is partial now (EIA energy): a real
        // screen behind it, not the planned placeholder.
        let commodities = find(Block::Markets, "commodities").unwrap();
        assert_eq!(commodities.status, Status::Partial);
        assert_eq!(commodities.dest, Dest::World(Class::Commodities));
        // Options/derivatives are partial now (DVOL,
        // CryptoQuant Basic, COT): a real screen behind them.
        assert_eq!(find(Block::Markets, "options").unwrap().status, Status::Partial);
        let derivatives = find(Block::Markets, "derivatives").unwrap();
        assert_eq!(derivatives.status, Status::Partial);
        assert_eq!(derivatives.dest, Dest::Macro);
        nav.open_option(Block::Markets, "real-estate");
        assert!(nav.is_real_estate() && !nav.is_planned() && !nav.is_menu());
        nav.open_option(Block::Markets, "vehicles");
        assert!(!nav.is_menu());
        assert!(nav.is_planned());
        assert_eq!(nav.working_block(), Some(Block::Markets));
        nav.go_home();
        assert_eq!(nav.view, View::Home);
        assert!(!nav.side_open, "going Home keeps the menu as it was");
        // Leaving for a screen reached elsewhere keeps a working door.
        nav.open_option(Block::Data, "providers");
        nav.leave_menu("settings");
        assert_eq!(nav.working_block(), Some(Block::Data));
        nav.go_home();
        nav.leave_menu("charts");
        assert_eq!(
            nav.view,
            View::Working {
                block: None,
                id: "charts"
            }
        );
        assert_eq!(
            HomeNav::for_launch(true).view,
            View::Working {
                block: None,
                id: "charts"
            },
            "headless runs start on the charts"
        );
    }

    #[test]
    fn usual_hours_follow_the_weekday_and_the_clock() {
        // Tuesday 2026-12-22, 10:00 in Madrid: inside 9:00-17:30.
        let tue: jiff::Zoned = "2026-12-22T10:00[Europe/Madrid]".parse().unwrap();
        assert!(in_usual_hours(&tue, (9, 0), (17, 30)));
        // The same Tuesday at 18:00: after the close.
        let evening: jiff::Zoned = "2026-12-22T18:00[Europe/Madrid]".parse().unwrap();
        assert!(!in_usual_hours(&evening, (9, 0), (17, 30)));
        // Saturday 2026-12-26 at 10:00: closed all day.
        let sat: jiff::Zoned = "2026-12-26T10:00[Europe/Madrid]".parse().unwrap();
        assert!(!in_usual_hours(&sat, (9, 0), (17, 30)));
        // New York opens at 9:30, not 9:00.
        let ny: jiff::Zoned = "2026-12-22T09:15[America/New_York]".parse().unwrap();
        assert!(!in_usual_hours(&ny, (9, 30), (16, 0)));
    }

    #[test]
    fn home_and_a_section_paint_their_cards() {
        let mut d = crate::drive::Driver::new("home-menu");
        d.app.home = HomeNav::default();
        let texts = d.texts();
        for want in ["Welcome", "Markets", "Research", "Data", "Lab", "Madrid"] {
            assert!(texts.iter().any(|x| x.contains(want)), "Home shows {want}");
        }
        d.app.home.open_section(Block::Markets);
        let texts = d.texts();
        for want in ["Stocks and indices", "Bonds and rates", "Vehicles", "Partial"] {
            assert!(texts.iter().any(|x| x.contains(want)), "Markets shows {want}");
        }
        // Into a planned door and back Home: the layout is untouched.
        let symbol = d.app.chart.symbol.ticker().to_string();
        d.app.home.open_option(Block::Markets, "vehicles");
        let texts = d.texts();
        assert!(texts.iter().any(|x| x.contains("Planned:")));
        d.app.home.go_home();
        let _ = d.texts();
        assert_eq!(d.app.chart.symbol.ticker(), symbol);
    }
}
