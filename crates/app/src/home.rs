//! The home menu: the app opens on a simple directory of its four
//! blocks (Markets, Research, Data, Lab) instead of dropping the user
//! straight into a chart. Picking a block opens its own full-page
//! directory of large cards; picking a card goes to the existing screen
//! for it (nothing is duplicated), with a collapsible side menu of the
//! block's options while working. Categories with no source yet are
//! marked as partial, never as finished.
//!
//! The navigation state is transient on purpose: every launch starts
//! at Home, while the layout, symbol, language and saved state stay
//! exactly as they were underneath.

use crate::app::App;
use crate::dialogs::Modal;
use crate::i18n::{date, nt, tr};
use crate::icons::ph;
use crate::research::Page;
use crate::research::company_page::View as CompanyView;
use crate::research::relate_page::Mode as RelateMode;
use crate::research::specs::Board;
use crate::shell::{Mode, Section, Tab, Widget};
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, CornerRadius, Layout, Margin, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_data::world::Class;

/// One of the directory's blocks. Research's windows are `research::Page`'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Markets,
    Data,
    Lab,
}

impl Block {
    #[cfg(test)]
    const ALL: [Block; 3] = [Block::Markets, Block::Data, Block::Lab];

    pub fn title(self) -> &'static str {
        match self {
            Block::Markets => nt!("Markets"),
            Block::Data => nt!("Data"),
            Block::Lab => nt!("Lab"),
        }
    }

    fn desc(self) -> &'static str {
        match self {
            Block::Markets => nt!("Stocks, crypto, bonds, currencies and every other asset family"),
            Block::Data => nt!("Data providers and APIs, their cost, connections and keys"),
            Block::Lab => nt!("Your own indicators, formulas and indices"),
        }
    }

    /// The section of the window's first row its doors belong to.
    pub fn section(self) -> Section {
        match self {
            Block::Markets => Section::Research,
            Block::Data | Block::Lab => Section::Home,
        }
    }
}

/// Whether a door already leads to a working screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// A working screen exists.
    Available,
    /// Something real exists, but the family is far from complete.
    Partial,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Status::Available => nt!("Available"),
            Status::Partial => nt!("Partial"),
        }
    }

    fn color(self, t: &Theme) -> egui::Color32 {
        match self {
            Status::Available => t.pos,
            Status::Partial => t.warn,
        }
    }
}

/// Where a card leads: an existing screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dest {
    ResearchUs,
    ResearchCrypto,
    /// The world board, on one kind of market.
    World(Class),
    /// Research, on its macro page.
    Macro(Board),
    /// Research, on the yield curves.
    Curve,
    /// Research, on Bitcoin's and Ether's options.
    Options,
    Providers,
    Indicators,
    Formula,
    Indices,
    RealEstate,
    Vehicles,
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
        desc: nt!("US stocks and the main indices: today's movers, sectors and the market map"),
        icon: ph::CHART_LINE,
        status: Status::Partial,
        dest: Dest::ResearchUs,
    },
    OptionDef {
        id: "crypto",
        title: nt!("Cryptocurrencies"),
        desc: nt!("Prices, today's movers and the map of the largest coins"),
        icon: ph::CURRENCY_BTC,
        status: Status::Partial,
        dest: Dest::ResearchCrypto,
    },
    OptionDef {
        id: "bonds",
        title: nt!("Bonds and rates"),
        desc: nt!(
            "What the US and the euro area pay to borrow at each term, how it changes, and the latest US debt auctions"
        ),
        icon: ph::BANK,
        status: Status::Partial,
        dest: Dest::Curve,
    },
    OptionDef {
        id: "fx",
        title: nt!("Currencies"),
        desc: nt!("The main currencies against each other, and how they move"),
        icon: ph::CURRENCY_DOLLAR,
        status: Status::Partial,
        dest: Dest::World(Class::Currencies),
    },
    OptionDef {
        id: "commodities",
        title: nt!("Commodities"),
        desc: nt!("Oil, gas, gold and other metals, and crops"),
        icon: ph::DIAMOND,
        status: Status::Partial,
        dest: Dest::World(Class::Commodities),
    },
    OptionDef {
        id: "options",
        title: nt!("Crypto options"),
        desc: nt!("Bitcoin and Ether options: how much movement they expect, by expiry and by price"),
        icon: ph::PERCENT,
        status: Status::Partial,
        dest: Dest::Options,
    },
    OptionDef {
        id: "derivatives",
        title: nt!("Derivatives"),
        desc: nt!("How large speculators are positioned in futures: indices, bonds, currencies, metals and energy"),
        icon: ph::ARROWS_LEFT_RIGHT,
        status: Status::Partial,
        dest: Dest::Macro(Board::World),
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
        desc: nt!("Special cars: what bringing one to Spain costs, and a log of sales here and abroad"),
        icon: ph::CAR_PROFILE,
        status: Status::Partial,
        dest: Dest::Vehicles,
    },
];

const DATA: &[OptionDef] = &[OptionDef {
    id: "providers",
    title: nt!("Providers and APIs"),
    desc: nt!("Every source, filterable by Macro / TradFi / Crypto and by cost"),
    icon: ph::PLUGS,
    status: Status::Available,
    dest: Dest::Providers,
}];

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
        Block::Data => DATA,
        Block::Lab => LAB,
    }
}

fn find(block: Block, id: &str) -> Option<&'static OptionDef> {
    options(block).iter().find(|o| o.id == id)
}

/// Where the user is in the directory. `Working` means an existing
/// screen is showing, with the block's side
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

    /// The Vehicles door is the one in use.
    pub fn is_vehicles(&self) -> bool {
        matches!(self.view, View::Working { block: Some(b), id }
            if find(b, id).is_some_and(|o| o.dest == Dest::Vehicles))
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
    /// itself (or a page that covers the screen: the
    /// presets) is left behind, a working door keeps its side menu.
    pub fn leave_menu(&mut self, id: &'static str) {
        let presets = View::Working {
            block: None,
            id: "presets",
        };
        if self.is_menu() || self.view == presets {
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
        close: (15, 30),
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
            Dest::Macro(board) => {
                self.show_board(board);
                self.open_research(Page::Macro);
            }
            Dest::Curve => self.open_research(Page::Curve),
            Dest::Options => self.open_research(Page::Options),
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
            Dest::RealEstate | Dest::Vehicles => {
                self.settings = None;
                // Research, without asking for a market board this
                // page doesn't show.
                self.layout.mode = Mode::Research;
                self.layout.overview = true;
            }
        }
    }

    /// A page of the directory has the screen instead of a chart or
    /// Research: Home, a block, Real estate or Vehicles.
    pub(crate) fn directory_open(&self) -> bool {
        self.home.is_menu() || self.own_page_open()
    }

    /// A door that is a page by itself has the screen.
    pub(crate) fn own_page_open(&self) -> bool {
        self.housing_open() || self.vehicles_open()
    }

    /// A block's directory, or Data's window.
    fn open_block(&mut self, block: Block) {
        match block {
            Block::Data => self.open_data(),
            _ => self.home.open_section(block),
        }
    }

    /// Home's Data window: Settings at the data providers.
    pub(crate) fn open_data(&mut self) {
        self.home.open_option(Block::Data, "providers");
        self.show_settings(crate::settings::Cat::Providers);
    }

    /// Data's window is Settings: once that closes, nothing is behind it
    /// but Home.
    pub(crate) fn leave_closed_door(&mut self) {
        if self.settings.is_none() && self.home.working_block() == Some(Block::Data) {
            self.home.go_home();
        }
    }

    /// The block whose side menu shows: only in the block's own section,
    /// and not Data's (Settings has its own list).
    pub(crate) fn side_block(&self) -> Option<Block> {
        let section = self.section();
        self.home
            .working_block()
            .filter(|b| *b != Block::Data && b.section() == section && self.settings.is_none())
    }

    /// Settings at `cat`, without the gear's toggle-off behaviour.
    /// It covers the page that's open, which is there again after it.
    pub(crate) fn show_settings(&mut self, cat: crate::settings::Cat) {
        match &mut self.settings {
            Some(s) => s.cat = cat,
            None => self.settings = Some(crate::settings::SettingsPage::new(cat)),
        }
    }

    /// The discreet user corner: local preferences, no account.
    pub(crate) fn open_local_preferences(&mut self) {
        self.show_settings(crate::settings::Cat::General);
    }

    /// Follows one of Home's links.
    pub(crate) fn follow(&mut self, to: Link) {
        self.settings = None;
        match to {
            Link::Section(s) => self.go_section(s),
            Link::Block(b) => self.open_block(b),
            Link::Research(p) => {
                self.home.show("research");
                self.open_research(p);
            }
            Link::Board(b) => {
                self.show_board(b);
                self.follow(Link::Research(crate::research::Page::Macro));
            }
            Link::Relate(m) => {
                self.research.relate.mode = m;
                self.follow(Link::Research(crate::research::Page::Relate));
            }
            Link::Company(v) => {
                self.research.company.view = v;
                self.follow(Link::Research(crate::research::Page::Company));
            }
            Link::Door(b, o) => self.open_home_option(b, o),
            Link::Workspace(i) => {
                self.go_section(Section::Charts);
                self.switch_workspace(i);
            }
            Link::NewWorkspace => {
                self.go_section(Section::Charts);
                self.new_workspace();
            }
            Link::Alerts => self.layout.widget = Some(Widget::Alerts),
            Link::Presets => self.open_presets(),
            Link::Settings => self.show_settings(crate::settings::Cat::General),
        }
    }

    /// The whole app at a glance: every window by subject, each a click
    /// away. The order is the reading order in one column; `home_directory`
    /// lays them out in more.
    pub(crate) fn home_links(&self) -> [LinkGroup; 7] {
        use crate::research::Page as P;
        let pages = |topic: Topic| {
            P::ALL
                .into_iter()
                .filter(move |p| Topic::of(*p) == topic)
                .map(|p| (tr(p.title()).to_string(), Link::Research(p)))
        };
        let economy = Board::ALL
            .into_iter()
            .map(|b| (tr(b.label()).to_string(), Link::Board(b)))
            .chain(pages(Topic::Economy));
        let companies = [
            ("Accounts", CompanyView::Accounts),
            ("Executives", CompanyView::Filings),
            ("Compare", CompanyView::Compare),
        ]
        .into_iter()
        .map(|(name, v)| (tr(name).to_string(), Link::Company(v)))
        .chain(pages(Topic::Companies));
        let door = |b: Block| {
            options(b)
                .iter()
                .map(move |o| (tr(o.title).to_string(), Link::Door(b, o)))
        };
        let shown = self.ws.list.len().min(HOME_WORKSPACES);
        let charts = (0..shown)
            .map(|i| (self.ws_title(i), Link::Workspace(i)))
            .chain([(tr("New workspace").to_string(), Link::NewWorkspace)]);
        let tools = [(tr("Data providers").to_string(), Link::Block(Block::Data))]
            .into_iter()
            .chain(door(Block::Lab))
            .chain([
                (tr("Screen presets").to_string(), Link::Presets),
                (tr("Alerts").to_string(), Link::Alerts),
                (tr("Settings").to_string(), Link::Settings),
            ]);
        [
            LinkGroup {
                title: tr("Today"),
                icon: ph::GLOBE,
                head: Some(Link::Section(Section::Research)),
                rows: pages(Topic::Today).collect(),
            },
            LinkGroup {
                title: tr("Companies"),
                icon: ph::RECEIPT,
                head: Some(Link::Research(P::Company)),
                rows: companies.collect(),
            },
            LinkGroup {
                title: tr("Economy"),
                icon: ph::BANK,
                head: Some(Link::Research(P::Macro)),
                rows: economy.collect(),
            },
            LinkGroup {
                title: tr("Analysis"),
                icon: ph::FUNCTION,
                head: None,
                rows: pages(Topic::Analysis)
                    .chain([
                        (tr("Correlations").to_string(), Link::Relate(RelateMode::Together)),
                        (tr("What came next").to_string(), Link::Relate(RelateMode::After)),
                    ])
                    .collect(),
            },
            LinkGroup {
                title: tr("Markets"),
                icon: ph::STACK,
                head: Some(Link::Block(Block::Markets)),
                rows: door(Block::Markets).collect(),
            },
            LinkGroup {
                title: tr("Charts"),
                icon: ph::CHART_LINE_UP,
                head: Some(Link::Section(Section::Charts)),
                rows: charts.collect(),
            },
            LinkGroup {
                title: tr("Tools"),
                icon: ph::FLASK,
                head: None,
                rows: tools.collect(),
            },
        ]
    }

    /// The full-page directory: Home, a block's doors, or a
    /// door's own page. Takes the chart area; everything underneath
    /// (layout, symbol, language) is untouched.
    pub(crate) fn home_page(&mut self, ui: &mut Ui, t: &Theme) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, t.bg);
        if self.housing_open() {
            self.housing_page(ui, t);
            return;
        }
        if self.vehicles_open() {
            self.vehicles_page(ui, t);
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
                View::Working { .. } => {}
            });
    }

    fn home_directory(&mut self, ui: &mut Ui, t: &Theme) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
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
            });
            self.world_stamp(ui, t);
        });
        ui.add_space(14.0);
        self.poll_front(ui.ctx());
        if let Some(go) = self.price_tiles(ui, t) {
            self.front_go(go);
        }
        ui.add_space(18.0);

        let groups = self.home_links();
        let gap = 14.0;
        let width = ui.available_width();
        let cols = match width {
            w if w >= 860.0 => 4,
            w if w >= 420.0 => 2,
            _ => 1,
        };
        let card_w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
        let mut picked = None;
        // Which cards stack in each column, evened out by their rows.
        let stacks: &[&[usize]] = match cols {
            4 => &[&[0, 1], &[2, 3], &[4], &[5, 6]],
            2 => &[&[0, 1, 4], &[2, 3, 5, 6]],
            _ => &[&[0, 1, 2, 3, 4, 5, 6]],
        };
        let tall = |g: &LinkGroup| 58.0 + g.rows.len() as f32 * LINK_H;
        let height = stacks
            .iter()
            .map(|c| c.iter().map(|i| tall(&groups[*i]) + gap).sum::<f32>())
            .fold(0.0, f32::max);
        let (all, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        for (k, stack) in stacks.iter().enumerate() {
            let mut at = all.min + vec2(k as f32 * (card_w + gap), 0.0);
            for g in stack.iter().map(|i| &groups[*i]) {
                let r = Rect::from_min_size(at, vec2(card_w, tall(g)));
                picked = picked.or(link_card(ui, t, r, g));
                at.y += r.height() + gap;
            }
        }
        if let Some(to) = picked {
            self.follow(to);
        }
        ui.add_space(8.0);
        self.exchange_clocks(ui, t);
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(tr("No account: preferences and keys stay on this PC"))
                .color(t.text3)
                .size(11.5),
        );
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
        card_grid(ui, t, &cards, |i| picked = Some(cards[i].0));
        if let Some(opt) = picked {
            self.open_home_option(block, opt);
        }
        ui.add_space(16.0);
    }

    pub(crate) fn set_side_menu(&mut self, open: bool) {
        self.home.side_open = open;
        let _ = self.store.set_value(SIDE_KEY, if open { "1" } else { "0" });
    }

    /// Brings a hidden side menu back (and hides it), where the section
    /// has one.
    pub(crate) fn side_menu_toggle(&mut self, ui: &mut Ui, t: &Theme) {
        if self.side_block().is_none() {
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
                && (opt.id != current
                    || (matches!(opt.dest, Dest::RealEstate | Dest::Vehicles) && !self.own_page_open()))
            {
                picked = Some(opt);
            }
        }
        if let Some(opt) = picked {
            self.open_home_option(block, opt);
        }
    }
}

/// The card of Home a Research page is on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Topic {
    Today,
    Companies,
    Economy,
    Analysis,
    /// Listed by its own parts instead (Macro's boards, the tabs of
    /// Company and Relationships).
    Parts,
}

impl Topic {
    fn of(p: crate::research::Page) -> Topic {
        use crate::research::Page as P;
        match p {
            P::Front | P::World | P::Table | P::Map | P::Charts | P::Calendar | P::News => Topic::Today,
            P::Macro | P::Company | P::Relate => Topic::Parts,
            P::Rounds => Topic::Companies,
            P::Curve => Topic::Economy,
            P::Portfolio | P::Options => Topic::Analysis,
        }
    }
}

/// Where one of Home's links leads.
#[derive(Clone, Copy)]
pub(crate) enum Link {
    Section(Section),
    Block(Block),
    Research(crate::research::Page),
    Board(Board),
    Company(CompanyView),
    Relate(RelateMode),
    Door(Block, &'static OptionDef),
    Workspace(usize),
    NewWorkspace,
    Alerts,
    Presets,
    Settings,
}

impl Link {
    /// Its name's English key, so search finds it in English too.
    pub(crate) fn english(self) -> &'static str {
        match self {
            Link::Section(_) | Link::Workspace(_) => "",
            Link::Block(Block::Data) => "Data providers",
            Link::Block(b) => b.title(),
            Link::Research(p) => p.title(),
            Link::Board(b) => b.label(),
            Link::Company(CompanyView::Accounts) => "Accounts",
            Link::Company(CompanyView::Filings) => "Executives",
            Link::Company(CompanyView::Compare) => "Compare",
            Link::Relate(RelateMode::Together) => "Correlations",
            Link::Relate(RelateMode::After) => "What came next",
            Link::Door(_, o) => o.title,
            Link::NewWorkspace => "New workspace",
            Link::Alerts => "Alerts",
            Link::Presets => "Screen presets",
            Link::Settings => "Settings",
        }
    }
}

/// A card of Home: a section and its windows. A row is its name and where it
/// leads.
pub(crate) struct LinkGroup {
    pub(crate) title: &'static str,
    pub(crate) icon: &'static str,
    head: Option<Link>,
    pub(crate) rows: Vec<(String, Link)>,
}

/// A link's row on Home.
const LINK_H: f32 = 29.0;
/// How many workspaces Home lists.
const HOME_WORKSPACES: usize = 8;

fn link_card(ui: &mut Ui, t: &Theme, r: Rect, g: &LinkGroup) -> Option<Link> {
    let p = ui.painter().clone();
    p.rect(
        r,
        CornerRadius::same(12),
        t.card,
        Stroke::new(1.0, t.border),
        egui::StrokeKind::Inside,
    );
    let id = ui.id().with(("home-card", g.icon));
    let mut picked = None;
    let mut row = |at: Rect, k: usize, to: Option<Link>| {
        let to = to?;
        let resp = ui
            .interact(at, id.with(k), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            p.rect_filled(at, CornerRadius::same(7), t.hover_wash());
        }
        if resp.clicked() {
            picked = Some(to);
        }
        Some(())
    };
    let inner = r.shrink2(vec2(8.0, 10.0));
    let head = Rect::from_min_size(inner.min, vec2(inner.width(), 32.0));
    row(head, 0, g.head);
    let line = |k: usize| {
        let y = head.bottom() + 4.0 + k as f32 * LINK_H;
        Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), LINK_H - 1.0))
    };
    for (k, (_, to)) in g.rows.iter().enumerate() {
        row(line(k), k + 1, Some(*to));
    }
    p.text(
        pos2(head.left() + 10.0, head.center().y),
        Align2::LEFT_CENTER,
        g.icon,
        theme::regular(17.0),
        t.accent,
    );
    p.text(
        pos2(head.left() + 35.0, head.center().y),
        Align2::LEFT_CENTER,
        g.title,
        theme::semibold(15.0),
        t.text,
    );
    for (k, (name, _)) in g.rows.iter().enumerate() {
        let at = line(k);
        let room = at.width() - 20.0;
        let font = theme::regular(13.0);
        p.text(
            pos2(at.left() + 10.0, at.center().y),
            Align2::LEFT_CENTER,
            crate::format::elide_to(&p, name, &font, room),
            font,
            t.text2,
        );
    }
    picked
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
fn card_grid<K>(ui: &mut Ui, t: &Theme, cards: &[(K, String, String, Option<Status>)], mut picked: impl FnMut(usize)) {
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
        // As tall as the row's longest description needs.
        let text_h = chunk
            .iter()
            .map(|(_, _, desc, _)| {
                ui.painter()
                    .layout(desc.clone(), theme::regular(12.5), t.text2, card_w - 36.0)
                    .size()
                    .y
            })
            .fold(0.0, f32::max);
        let height = text_h + 72.0;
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
    fn the_directory_has_nine_market_doors() {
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
    fn the_lab_has_no_backtesting() {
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
        // screen behind it.
        let commodities = find(Block::Markets, "commodities").unwrap();
        assert_eq!(commodities.status, Status::Partial);
        assert_eq!(commodities.dest, Dest::World(Class::Commodities));
        // Options/derivatives are partial now (Deribit,
        // COT): a real screen behind them.
        assert_eq!(find(Block::Markets, "options").unwrap().status, Status::Partial);
        let derivatives = find(Block::Markets, "derivatives").unwrap();
        assert_eq!(derivatives.status, Status::Partial);
        assert_eq!(derivatives.dest, Dest::Macro(Board::World));
        assert_eq!(find(Block::Markets, "options").unwrap().dest, Dest::Options);
        nav.open_option(Block::Markets, "real-estate");
        assert!(nav.is_real_estate() && !nav.is_menu());
        nav.open_option(Block::Markets, "vehicles");
        assert!(nav.is_vehicles() && !nav.is_real_estate() && !nav.is_menu());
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
        for want in [
            "Welcome",
            "Markets",
            "Yield curves",
            "Executives",
            "Private rounds",
            "Tools",
            "Indicators",
            "Madrid",
        ] {
            assert!(texts.iter().any(|x| x.contains(want)), "Home shows {want}");
        }
        d.app.home.open_section(Block::Markets);
        let texts = d.texts();
        for want in ["Stocks and indices", "Bonds and rates", "Vehicles", "Partial"] {
            assert!(texts.iter().any(|x| x.contains(want)), "Markets shows {want}");
        }
        // Into a door and back Home: the layout is untouched.
        let symbol = d.app.chart.symbol.ticker().to_string();
        let door = find(Block::Markets, "vehicles").unwrap();
        d.app.open_home_option(Block::Markets, door);
        let texts = d.texts();
        assert!(texts.iter().any(|x| x.contains("Cost in Spain")));
        d.app.home.go_home();
        let _ = d.texts();
        assert_eq!(d.app.chart.symbol.ticker(), symbol);
    }

    #[test]
    fn every_link_of_home_leads_somewhere() {
        let mut d = crate::drive::Driver::new("home-links");
        d.app.home = HomeNav::default();
        let links: Vec<(String, Link)> = d
            .app
            .home_links()
            .into_iter()
            .flat_map(|g| {
                let title = g.title.to_string();
                g.head.map(|l| (title, l)).into_iter().chain(g.rows)
            })
            .collect();
        assert!(links.len() > 25);
        for (name, link) in links {
            d.app.home.go_home();
            d.app.modal = None;
            d.app.layout.widget = None;
            d.app.settings = None;
            d.app.follow(link);
            let _ = d.texts();
            assert!(
                d.app.home.view != View::Home || d.app.settings.is_some() || d.app.layout.widget.is_some(),
                "{name} opens something"
            );
        }
    }

    #[test]
    fn settings_close_to_the_page_they_covered() {
        let mut d = crate::drive::Driver::new("home-settings");
        d.app.home = HomeNav::default();
        d.app.follow(Link::Block(Block::Data));
        assert_eq!(d.app.section(), Section::Home);
        assert!(d.app.settings.is_some());
        let _ = d.texts();
        d.app.settings = None;
        let _ = d.texts();
        assert_eq!(d.app.home.view, View::Home, "Data's window has nothing behind it");
        // A market's door is there again after the gear.
        d.app.home.open_section(Block::Markets);
        d.app.show_settings(crate::settings::Cat::General);
        let _ = d.texts();
        assert_eq!(d.app.section(), Section::Research);
        d.app.settings = None;
        assert!(d.texts().iter().any(|x| x.contains("Vehicles")));
    }

    #[test]
    fn settings_hide_the_charts_own_bars() {
        let mut d = crate::drive::Driver::new("settings-bars");
        d.app.go_section(Section::Charts);
        let bar = |d: &mut crate::drive::Driver| d.texts().iter().any(|x| x == "YTD");
        assert!(bar(&mut d), "the chart's bar is there");
        d.app.show_settings(crate::settings::Cat::General);
        assert!(!bar(&mut d), "and leaves with the chart");
        d.app.settings = None;
        assert!(bar(&mut d));
    }
}
