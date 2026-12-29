//! Research mode's market page: a heatmap of a whole market (the S&P 500,
//! the NIFTY 500 or the largest coins) that takes the place of the charts
//! and the bottom panel, with the watchlist panel and symbol search shared
//! with Charts. Tiles are sized by market cap, grouped by sector and
//! coloured by the change over the picked period; a click opens the chart
//! (and switches to Charts), a sector's name zooms into it, Esc goes back.
//! Data from `opentern_data::overview` (`Request::Overview`).

use crate::analysis::{self, Chart, ChartState, Item, Set};
use crate::app::App;
use crate::i18n::{nt, tr, trf, trm};
use crate::icons::ph;
use crate::motion::{self, lerp_color, with_alpha};
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align, Align2, Color32, CornerRadius, Id, Layout, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use opentern_data::overview::{Board, Market, Member, Period, Sizing};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How often an open map asks for fresh numbers.
const REFRESH: Duration = Duration::from_secs(180);
/// After a failure.
const RETRY: Duration = Duration::from_secs(30);
/// Prices between boards, while the market trades (`Request::OverviewPrices`).
const PRICES: Duration = Duration::from_secs(30);
const HEADER_H: f32 = 44.0;
const SECTOR_H: f32 = 18.0;
/// Space kept for the scrollbar when the map scrolls.
const SCROLL_GAP: f32 = 14.0;

/// Where the background SEC lookup leaves its result.
/// One macro panel row: label, series identity and plain name (for its
/// alert bell), and the latest reading (date, value, previous period's
/// value) when the local database has it.
type MacroRow = (String, String, String, Option<(String, f64, Option<f64>)>);

type SecSlot = std::sync::Arc<std::sync::Mutex<Option<(String, Result<opentern_data::sec::CompanyFacts, String>)>>>;

/// Where the background Fiscal Data auctions lookup leaves its result.
type AuctionsSlot = std::sync::Arc<std::sync::Mutex<Option<Result<Vec<opentern_data::fiscaldata::Auction>, String>>>>;

#[derive(Default)]
pub struct Overview {
    pub market: Market,
    pub period: Period,
    /// The sector zoomed into.
    pub sector: Option<String>,
    /// A chart in the heatmap's place (by sector, or a sector's stocks).
    pub chart: Option<Chart>,
    /// The chart was opened from All: Esc goes back there.
    pub from_all: bool,
    pub charts: ChartState,
    /// The charts' data, on what it was built from.
    set: Option<(u64, std::sync::Arc<Set>)>,
    pub boards: HashMap<Market, Board>,
    pub errors: HashMap<Market, String>,
    /// When each market last failed.
    failed: HashMap<Market, Instant>,
    /// The request in flight per market, and when it was sent.
    asked: HashMap<Market, (u64, Instant)>,
    /// The prices request in flight per market, and when each market's
    /// prices were last asked for.
    pricing: HashMap<Market, u64>,
    priced: HashMap<Market, Instant>,
    /// When each market's prices last arrived (a board or a price round):
    /// the header warns when they're old while the market trades.
    got: HashMap<Market, Instant>,
    seq: u64,
    /// Screenshots: the tile to show as hovered (`overview-hover:<ticker>`).
    pub still_hover: Option<String>,
    /// Where last frame drew each tile (symbol id) and sector title, and
    /// the top bar's mode selector (tests click them).
    pub(crate) drawn: std::cell::RefCell<Drawn>,
    /// Latest macro readings from the local history database, and when
    /// they were read (refreshed while Research shows).
    macro_rows: Vec<MacroRow>,
    /// Europe macro rows (ECB, Eurostat, INE, BdE), read with the US ones.
    europe_rows: Vec<MacroRow>,
    /// Upcoming US release dates from the local calendar.
    releases: Vec<opentern_data::fred::Release>,
    /// The Treasury curve's latest points, read with the macro rows.
    curve: Vec<opentern_data::history::CurvePoint>,
    macro_at: Option<Instant>,
    /// SEC EDGAR facts for the chart's US symbol, fetched in the
    /// background: (ticker, result) once it lands.
    sec: SecSlot,
    sec_asked: Option<String>,
    /// Latest settled Treasury auctions from Fiscal Data,
    /// fetched once per run in the background for the bonds
    /// column. Display only; nothing is stored.
    auctions: AuctionsSlot,
    auctions_asked: bool,
}

#[derive(Default)]
pub(crate) struct Drawn {
    pub tiles: Vec<(String, Rect)>,
    pub sectors: Vec<(String, Rect)>,
    pub sections: Vec<(crate::shell::Section, Rect)>,
}

impl Overview {
    pub fn load(store: &opentern_core::Store) -> Overview {
        let v: serde_json::Value = store
            .value("overview")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Overview {
            market: v["market"].as_str().and_then(Market::from_key).unwrap_or_default(),
            period: v["period"].as_str().and_then(Period::from_label).unwrap_or_default(),
            chart: v["chart"]
                .as_str()
                .and_then(Chart::from_key)
                .filter(|c| *c != Chart::Map),
            ..Default::default()
        }
    }

    fn json(&self) -> String {
        serde_json::json!({
            "market": self.market.key(),
            "period": self.period.label(),
            "chart": self.chart.map(Chart::key),
        })
        .to_string()
    }

    pub fn loading(&self, m: Market) -> bool {
        self.asked.contains_key(&m)
    }
}

/// How far the colour scale reaches per period (± this % is full colour).
pub fn scale(p: Period) -> f64 {
    match p {
        Period::Day => 3.0,
        Period::Week => 6.0,
        Period::Month => 10.0,
        Period::Quarter => 20.0,
        Period::HalfYear => 25.0,
        Period::Ytd | Period::Year => 30.0,
    }
}

/// A tile's colour: the neutral tile for no change, deepening towards the
/// theme's up or down colour.
pub fn fill(t: &Theme, change: f64, period: Period) -> Color32 {
    // Light themes get a mid-grey neutral, so white text reads on every
    // tile (as on TradingView's light heatmap).
    let neutral = if t.dark {
        lerp_color(t.card, t.border, 0.85)
    } else {
        lerp_color(t.border, t.text3, 0.6)
    };
    if !change.is_finite() || change.abs() < 0.005 {
        return neutral;
    }
    let k = (change.abs() / scale(period)).min(1.0).powf(0.8) as f32;
    let end = if change > 0.0 { t.up() } else { t.down() };
    if t.dark {
        let end = lerp_color(end, Color32::BLACK, 0.12);
        return lerp_color(neutral, end, 0.25 + 0.75 * k);
    }
    // Light: always the colour itself, from a soft (but still saturated
    // enough for white text) shade to a deep one. Blending through the grey
    // left small moves a dusty teal or pink.
    let soft = lerp_color(end, neutral, 0.42);
    let deep = lerp_color(end, Color32::BLACK, 0.10);
    lerp_color(soft, deep, k)
}

/// White on dark fills, the theme's text on light ones.
fn ink(t: &Theme, fill: Color32) -> Color32 {
    let l = 0.2126 * fill.r() as f32 + 0.7152 * fill.g() as f32 + 0.0722 * fill.b() as f32;
    if l > 200.0 { t.text } else { Color32::WHITE }
}

/// What a tile shows: the coin, not the pair.
pub fn short(m: &Member) -> String {
    let t = m.symbol.ticker();
    if m.symbol.kind == opentern_core::AssetKind::Crypto {
        for q in ["USDT", "USDC", "USD"] {
            if let Some(b) = t.strip_suffix(q).filter(|b| !b.is_empty()) {
                return b.to_string();
            }
        }
    }
    t.to_string()
}

/// A market cap or volume in the market's style (Settings → General).
pub fn money(v: f64, currency: &str, market: Market) -> String {
    if !v.is_finite() {
        return "—".into();
    }
    let sign = match currency {
        "INR" => "₹",
        "USD" => "$",
        _ => "",
    };
    let n = crate::format::big(v, market);
    // Crores read with a space: ₹9,04,393 Cr.
    let n = match n.strip_suffix("Cr") {
        Some(x) => format!("{x} Cr"),
        None => n,
    };
    format!("{sign}{n}")
}

fn price(v: f64) -> String {
    let d = if v >= 1.0 {
        2
    } else if v >= 0.01 {
        4
    } else {
        8
    };
    crate::format::grouped(v, d)
}

/// Least room a sector needs for its name over its tiles.
const SECTOR_MIN_W: f32 = 64.0;
const SECTOR_MIN_H: f32 = SECTOR_H + 24.0;

/// Where each sector goes (relative to the map's top left) for a view
/// `w` × `view_h`, and the map's full height. The map fills the view as
/// always; sectors too small there for their name move to a strip below
/// it (scrolled to), laid out the same way.
pub fn plan(weights: &[f64], w: f32, view_h: f32) -> (Vec<Rect>, f32) {
    let fits = |r: &Rect| r.width() - 3.0 >= SECTOR_MIN_W && r.height() - 3.0 >= SECTOR_MIN_H;
    let view = Rect::from_min_size(Pos2::ZERO, vec2(w, view_h));
    // Biggest first: drop the smallest until the rest all fit.
    let mut n = weights.len();
    let mut main = crate::indices::squarify(&weights[..n], view);
    while n > 1 && !main.iter().all(fits) {
        n -= 1;
        main = crate::indices::squarify(&weights[..n], view);
    }
    let rest = &weights[n..];
    if rest.is_empty() {
        return (main, view_h);
    }
    let mut h = (view_h * 0.25).max(SECTOR_MIN_H * 2.0);
    let strip = |h: f32| crate::indices::squarify(rest, Rect::from_min_size(pos2(0.0, view_h), vec2(w, h)));
    let mut below = strip(h);
    while h < view_h * 2.0 && !below.iter().all(fits) {
        h *= 1.1;
        below = strip(h);
    }
    main.extend(below);
    (main, view_h + h)
}

/// A sector: its name, total size, and members with their sizes.
pub type Group<'a> = (String, f64, Vec<(&'a Member, f64)>);

/// Members grouped by sector, biggest sector first; each sector's
/// members biggest first. Weights are what tiles are sized by.
pub fn sectors<'a>(b: &'a Board, only: Option<&str>) -> Vec<Group<'a>> {
    let weight = |m: &Member| match b.sizing {
        Sizing::Equal => 1.0,
        _ if m.cap.is_finite() && m.cap > 0.0 => m.cap,
        _ => 0.0,
    };
    let mut groups: Vec<Group> = Vec::new();
    for m in &b.members {
        if only.is_some_and(|s| s != m.sector) {
            continue;
        }
        let wt = weight(m);
        if wt <= 0.0 {
            continue;
        }
        match groups.iter_mut().find(|g| g.0 == m.sector) {
            Some(g) => {
                g.1 += wt;
                g.2.push((m, wt));
            }
            None => groups.push((m.sector.clone(), wt, vec![(m, wt)])),
        }
    }
    for g in &mut groups {
        g.2.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
    groups.sort_by(|a, b| b.1.total_cmp(&a.1));
    groups
}

/// A sector's change over a period. Sized by market cap, it's how much
/// the members' total cap moved: each member weighted by its cap at the
/// start of the period (today's ÷ (1 + its change)), not today's, which
/// would count the winners for more than they were worth then. Otherwise
/// (equal or volume sizing) the plain weighted average.
pub fn weighted(members: &[(&Member, f64)], p: Period, sizing: Sizing) -> f64 {
    let (mut s, mut w) = (0.0, 0.0);
    for (m, wt) in members {
        let c = m.change(p);
        if !c.is_finite() || c <= -100.0 {
            continue;
        }
        let wt = if sizing == Sizing::MarketCap {
            wt / (1.0 + c / 100.0)
        } else {
            *wt
        };
        s += c * wt;
        w += wt;
    }
    if w > 0.0 { s / w } else { f64::NAN }
}

/// A button with the overview's little treemap. While `active` (the
/// heatmap is showing) it keeps its hover wash, like `w::bar_toggle`.
pub fn map_button(ui: &mut Ui, t: &Theme, active: bool, size: f32, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hover = motion::toggle(ui.ctx(), resp.id, resp.hovered(), motion::MICRO);
    let wash = hover.max(motion::toggle(ui.ctx(), resp.id.with("held"), active, motion::MICRO));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(7), with_alpha(t.hover_wash(), wash));
        let c = if active {
            t.accent
        } else {
            lerp_color(t.text2, t.text, hover.max(0.35))
        };
        // The size and weight of the Phosphor icons beside it (13 pt).
        let r = Rect::from_center_size(rect.center(), vec2(11.0, 11.0));
        let s = Stroke::new(1.0, c);
        p.rect_stroke(r, CornerRadius::same(1), s, egui::StrokeKind::Middle);
        let x = r.left() + r.width() * 0.55;
        p.vline(x, r.y_range(), s);
        p.hline(x..=r.right(), r.top() + r.height() * 0.48, s);
        p.hline(r.left()..=x, r.top() + r.height() * 0.62, s);
        let x2 = x + (r.right() - x) * 0.5;
        p.vline(x2, (r.top() + r.height() * 0.48)..=r.bottom(), s);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip)
}

impl App {
    /// The mode in force (Research or Charts).
    pub(crate) fn mode(&self) -> crate::shell::Mode {
        self.layout.effective_mode()
    }

    /// Switches mode without touching the chart, layout, watchlists or
    /// active symbol underneath: both modes share that state.
    pub(crate) fn set_mode(&mut self, mode: crate::shell::Mode) {
        // Picking a mode (or a symbol) from the directory leaves it;
        // a working door keeps its side menu.
        self.home.leave_menu(match mode {
            crate::shell::Mode::Research => "research",
            crate::shell::Mode::Charts => "charts",
        });
        self.layout.mode = mode;
        // Keep the legacy mirror in step, so older builds reading this
        // arrangement still open where the user left off.
        self.layout.overview = mode == crate::shell::Mode::Research;
        if mode == crate::shell::Mode::Research {
            self.settings = None;
            self.overview_fetch(self.overview.market);
        }
    }

    pub(crate) fn overview_open(&self) -> bool {
        self.mode() == crate::shell::Mode::Research
            && self.settings.is_none()
            && !self.home.is_menu()
            && !self.home.is_planned()
            && !self.presets_open()
    }

    pub(crate) fn set_overview(&mut self, open: bool) {
        self.set_mode(if open {
            crate::shell::Mode::Research
        } else {
            crate::shell::Mode::Charts
        });
    }

    pub(crate) fn save_overview(&mut self) {
        let _ = self.store.set_value("overview", &self.overview.json());
    }

    /// Asks for a market's board unless one is on its way.
    pub(crate) fn overview_fetch(&mut self, m: Market) {
        if self
            .overview
            .asked
            .get(&m)
            .is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(90))
        {
            return;
        }
        self.overview.seq += 1;
        let seq = self.overview.seq;
        self.overview.asked.insert(m, (seq, Instant::now()));
        self.hub.send(opentern_data::Request::Overview { seq, market: m });
    }

    /// A quote for `id` (the watchlist's feed, or a chart's newest bar)
    /// reaches every other place that shows that symbol's price: the
    /// market overview's tiles and the hotlist. One price per symbol at
    /// any moment, whichever fetch brought it.
    pub(crate) fn spread_quote(&mut self, id: &str, last: f64, prev: f64) {
        self.boards_quote(id, last, prev);
        self.hot_quote(id, last, prev);
    }

    fn boards_quote(&mut self, id: &str, last: f64, prev: f64) {
        if !(last.is_finite() && last > 0.0) {
            return;
        }
        let key = match id.strip_prefix("BINANCE:") {
            Some(pair) => pair.to_string(),
            None => opentern_data::yahoo::ticker(id),
        };
        for b in self.overview.boards.values_mut() {
            b.quote(&key, last, prev);
        }
    }

    fn hot_quote(&mut self, id: &str, last: f64, prev: f64) {
        if !(last.is_finite() && last > 0.0) {
            return;
        }
        if let Some(Ok(rows)) = &mut self.side.hot {
            for r in rows.iter_mut().filter(|r| r.symbol.id == id) {
                r.last = last;
                // Crypto hotlists rank by Binance's rolling 24 hours, not
                // the day's change: only the price is shared there.
                if !id.starts_with("BINANCE:") && prev.is_finite() && prev > 0.0 {
                    r.change_pct = (last / prev - 1.0) * 100.0;
                }
            }
        }
    }

    /// After the overview fetched a market's prices: symbols the quote feed
    /// covers show the feed's price (the price table is theirs); the rest
    /// go into the table and on to the hotlist, so a stock only on the map
    /// and in the hotlist still shows one price.
    pub(crate) fn share_board(&mut self, market: Market) {
        let Some(b) = self.overview.boards.get(&market) else {
            return;
        };
        let (mut feed, mut fetched) = (Vec::new(), Vec::new());
        for m in &b.members {
            let id = &m.symbol.id;
            if self.quoted.contains(id) {
                if let Some(&(last, prev)) = self.quotes.get(id) {
                    feed.push((m.key.clone(), last, prev));
                }
            } else {
                let prev = m.price / (1.0 + m.change(Period::Day) / 100.0);
                if m.price > 0.0 && prev.is_finite() && prev > 0.0 {
                    fetched.push((id.clone(), m.price, prev));
                }
            }
        }
        if let Some(b) = self.overview.boards.get_mut(&market) {
            for (key, last, prev) in feed {
                b.quote(&key, last, prev);
            }
        }
        for (id, last, prev) in fetched {
            self.hot_quote(&id, last, prev);
            self.quotes.insert(id, (last, prev));
        }
    }

    /// The same for a newly fetched hotlist. Crypto rows' change is
    /// Binance's rolling 24 hours, so only their price goes in, against
    /// the day's base the table already has.
    pub(crate) fn share_hotlist(&mut self) {
        let Some(Ok(rows)) = &self.side.hot else { return };
        let (mut feed, mut fetched) = (Vec::new(), Vec::new());
        for r in rows {
            let id = &r.symbol.id;
            let known = self.quotes.get(id).copied();
            if self.quoted.contains(id) {
                if let Some((last, prev)) = known {
                    feed.push((id.clone(), last, prev));
                }
            } else if id.starts_with("BINANCE:") {
                if let Some((_, prev)) = known {
                    fetched.push((id.clone(), r.last, prev));
                }
            } else {
                let prev = r.last / (1.0 + r.change_pct / 100.0);
                if r.last > 0.0 && prev.is_finite() && prev > 0.0 {
                    fetched.push((id.clone(), r.last, prev));
                }
            }
        }
        for (id, last, prev) in feed {
            self.hot_quote(&id, last, prev);
        }
        for (id, last, prev) in fetched {
            self.boards_quote(&id, last, prev);
            self.quotes.insert(id, (last, prev));
        }
    }

    /// Newer prices for a market's tiles. A failure waits for the next
    /// round (the board's own refresh reports errors).
    pub(crate) fn overview_prices(
        &mut self,
        seq: u64,
        market: Market,
        result: Result<HashMap<String, opentern_data::overview::Price>, String>,
    ) {
        if self.overview.pricing.get(&market) != Some(&seq) {
            return;
        }
        self.overview.pricing.remove(&market);
        if let (Ok(prices), Some(b)) = (result, self.overview.boards.get_mut(&market)) {
            b.reprice(&prices);
            self.overview.got.insert(market, Instant::now());
            self.share_board(market);
        }
    }

    pub(crate) fn overview_event(&mut self, seq: u64, market: Market, result: Result<Board, String>) {
        if self.overview.asked.get(&market).is_none_or(|(s, _)| *s != seq) {
            return;
        }
        self.overview.asked.remove(&market);
        match result {
            Ok(b) => {
                self.overview.errors.remove(&market);
                self.overview.boards.insert(market, b);
                self.overview.priced.insert(market, Instant::now());
                self.overview.got.insert(market, Instant::now());
                // Prices asked before this board are older than it.
                self.overview.pricing.remove(&market);
                self.share_board(market);
            }
            Err(e) => {
                self.overview.errors.insert(market, e);
                self.overview.failed.insert(market, Instant::now());
            }
        }
    }

    /// Fresh numbers while the map shows. Every frame.
    pub(crate) fn poll_overview(&mut self, ctx: &egui::Context) {
        if !self.overview_open() {
            return;
        }
        let m = self.overview.market;
        let now = jiff::Timestamp::now().as_millisecond();
        // A board is rebuilt every few minutes while the market trades, and
        // once after it closes; a closed market's numbers can't change
        // (checked again each minute, so the open is noticed).
        let fresh_for = self.overview.boards.get(&m).map_or(Duration::ZERO, |b| {
            if trading(m, now) || traded_since(m, b.at, now) {
                REFRESH.saturating_sub(Duration::from_millis((now - b.at).max(0) as u64))
            } else {
                Duration::from_secs(60)
            }
        });
        let retry_in = self
            .overview
            .failed
            .get(&m)
            .map_or(Duration::ZERO, |at| RETRY.saturating_sub(at.elapsed()));
        let left = fresh_for.max(retry_in);
        if left.is_zero() && !self.overview.loading(m) {
            self.overview_fetch(m);
        }
        // Prices in between, while the market trades.
        let mut next = left;
        if trading(m, now)
            && !self.overview.loading(m)
            && let Some(b) = self.overview.boards.get(&m)
        {
            let wait = self
                .overview
                .priced
                .get(&m)
                .map_or(Duration::ZERO, |at| PRICES.saturating_sub(at.elapsed()));
            if wait.is_zero() && !self.overview.pricing.contains_key(&m) {
                let keys: Vec<String> = b
                    .members
                    .iter()
                    .filter(|x| !x.key.is_empty())
                    .map(|x| x.key.clone())
                    .collect();
                self.overview.priced.insert(m, Instant::now());
                if !keys.is_empty() {
                    self.overview.seq += 1;
                    let seq = self.overview.seq;
                    self.overview.pricing.insert(m, seq);
                    self.hub
                        .send(opentern_data::Request::OverviewPrices { seq, market: m, keys });
                }
            }
            next = next.min(wait.max(Duration::from_secs(1)));
        }
        ctx.request_repaint_after(next.max(Duration::from_secs(1)));
    }

    /// Research mode's page, in the chart area.
    pub(crate) fn research_page(&mut self, ui: &mut Ui, t: &Theme) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, t.bg);
        let head = Rect::from_min_size(area.min, vec2(area.width(), HEADER_H));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(head.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.set_clip_rect(head.intersect(ui.clip_rect()));
        self.overview_header(&mut child, t);
        // Breadth over the board's universe, under the header, once
        // a board has loaded; the macro/SEC strip keeps the bottom
        // of Research and the map takes the rest.
        let breadth_h = if self.overview.boards.contains_key(&self.overview.market) {
            24.0
        } else {
            0.0
        };
        if breadth_h > 0.0 {
            let row = Rect::from_min_max(
                pos2(area.left() + 8.0, head.bottom()),
                pos2(area.right() - 8.0, head.bottom() + breadth_h),
            );
            let mut c = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(row.shrink2(vec2(2.0, 0.0)))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            c.set_clip_rect(row.intersect(ui.clip_rect()));
            if let Some(board) = self.overview.boards.get(&self.overview.market) {
                breadth_strip(&mut c, t, board, self.overview.period);
            }
        }
        let strip_h = if area.height() > 520.0 { 140.0 } else { 0.0 };
        let map = Rect::from_min_max(
            pos2(area.left() + 8.0, head.bottom() + breadth_h),
            pos2(area.right() - 8.0, area.bottom() - 8.0 - strip_h),
        );
        if strip_h > 0.0 {
            let strip = Rect::from_min_max(
                pos2(area.left() + 8.0, area.bottom() - strip_h),
                area.max - vec2(8.0, 8.0),
            );
            self.macro_sec_strip(ui, t, strip);
        }
        if map.width() < 40.0 || map.height() < 40.0 {
            return;
        }
        let m = self.overview.market;
        let Some(board) = self.overview.boards.get(&m).cloned() else {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(map));
            c.add_space((map.height() * 0.35).max(0.0));
            match self.overview.errors.get(&m).cloned() {
                Some(e) if !self.overview.loading(m) => {
                    w::empty_state(&mut c, t, ph::CLOUD_SLASH, &trm(&e));
                    c.vertical_centered(|ui| {
                        if w::secondary(ui, tr("Try again")).clicked() {
                            self.overview.errors.remove(&m);
                            self.overview.failed.remove(&m);
                            self.overview_fetch(m);
                        }
                    });
                }
                _ => {
                    c.vertical_centered(|ui| ui.add(egui::Spinner::new().size(22.0).color(t.text3)));
                }
            }
            return;
        };
        if let Some(chart) = self.overview.chart {
            let set = self.market_set(&board);
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(map.shrink2(vec2(4.0, 0.0))));
            c.set_clip_rect(map.intersect(ui.clip_rect()));
            let period = self.overview.period;
            match analysis::show(&mut c, t, &set, chart, period, &mut self.overview.charts) {
                Some(analysis::Out::Chart(c)) => {
                    self.overview.chart = Some(c);
                    self.overview.from_all = true;
                    self.save_overview();
                }
                Some(analysis::Out::Open(key)) => match board.members.iter().find(|m| m.symbol.id == key) {
                    Some(m) if self.overview.sector.is_some() => self.open_symbol_synced(m.symbol.clone()),
                    _ => self.overview.sector = Some(key),
                },
                None => {}
            }
        } else if let Some(click) = self.heat_map_scrolled(ui, t, &board, map, &self.overview_spec(), m.key()) {
            match click {
                Click::Tile(sym) => self.open_symbol_synced(sym),
                Click::Sector(s) => self.overview.sector = Some(s),
            }
        }
        // Esc: out of a sector, then out of the overview.
        if self.modal.is_none()
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
            && self.overview.sector.take().is_none()
        {
            // A chart opened from All goes back to All; else out.
            if self.overview.from_all && self.overview.chart.is_some_and(|c| c != Chart::All) {
                self.overview.chart = Some(Chart::All);
                self.overview.from_all = false;
                self.save_overview();
            } else {
                self.set_overview(false);
            }
        }
    }

    /// US macro (the FRED catalogue's latest readings, from the local
    /// history database) and SEC EDGAR facts for the chart's symbol.
    /// Local reads only on this thread; SEC fetches in the background.
    fn macro_sec_strip(&mut self, ui: &mut Ui, t: &Theme, area: Rect) {
        if self
            .overview
            .macro_at
            .is_none_or(|at| at.elapsed() > Duration::from_secs(60))
        {
            self.overview.macro_at = Some(Instant::now());
            let history = opentern_data::history::History::open().ok();
            self.overview.curve = history.as_ref().map(|h| h.yield_curve()).unwrap_or_default();
            let row = |i: &opentern_core::instrument::Instrument| {
                // FRED series store under their bare id; Europe under
                // the full symbol.
                let key = i.id.trim_start_matches("FRED:").to_string();
                let latest = history.as_ref().and_then(|h| {
                    h.latest(&key).map(|o| {
                        let prev = h.previous(&key).map(|p| p.value);
                        (o.date, o.value, prev)
                    })
                });
                (format!("{} ({})", i.name, i.id), i.id.clone(), i.name.clone(), latest)
            };
            let catalog = opentern_data::registry::macro_catalog();
            self.overview.macro_rows = catalog.iter().filter(|i| i.id.starts_with("FRED:")).map(&row).collect();
            self.overview.europe_rows = catalog
                .iter()
                .filter(|i| !i.id.starts_with("FRED:"))
                .map(&row)
                .collect();
            let today = opentern_data::history::today_utc(opentern_data::provider_now_ms());
            self.overview.releases = history
                .as_ref()
                .map(|h| h.upcoming_releases(&today, 6))
                .unwrap_or_default();
        }
        // SEC facts for a US symbol, once per ticker.
        let sym = self.chart.symbol.clone();
        let us = matches!(sym.exchange(), "NASDAQ" | "NYSE" | "AMEX");
        if us && self.overview.sec_asked.as_deref() != Some(sym.ticker()) && !self.demo {
            self.overview.sec_asked = Some(sym.ticker().to_string());
            let (out, ticker) = (self.overview.sec.clone(), sym.ticker().to_string());
            let _ = std::thread::Builder::new().name("sec-edgar".into()).spawn(move || {
                let r = opentern_data::sec::lookup(&ticker).map_err(|e| e.to_string());
                *out.lock().unwrap_or_else(|e| e.into_inner()) = Some((ticker, r));
            });
        }
        // Recent Treasury auctions, once per run.
        if !self.overview.auctions_asked && !self.demo {
            self.overview.auctions_asked = true;
            let out = self.overview.auctions.clone();
            let _ = std::thread::Builder::new()
                .name("fiscaldata-auctions".into())
                .spawn(move || {
                    let today = opentern_data::history::today_utc(opentern_data::provider_now_ms());
                    let r = opentern_data::fiscaldata::fetch_recent_auctions(&today).map_err(|e| e.to_string());
                    *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                });
        }
        // A macro row's bell, acted on after drawing (the rows borrow
        // the overview while they draw).
        let mut bell: Option<(String, String, Option<f64>)> = None;
        // A scheduled event's bell: (event id, label, source).
        let mut event_bell: Option<(String, String, String)> = None;
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area));
        c.set_clip_rect(area.intersect(ui.clip_rect()));
        c.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(area.width() * 0.30);
                ui.label(
                    egui::RichText::new(tr("US macro · FRED (official releases)"))
                        .font(theme::medium(12.5))
                        .color(t.text2),
                );
                let have = self.overview.macro_rows.iter().any(|(_, _, _, v)| v.is_some());
                if !have {
                    ui.label(
                        egui::RichText::new(tr(
                            "Add your free FRED key in Settings \u{2192} Data providers and the app will keep this database updated by itself.",
                        ))
                        .color(t.text3)
                        .size(11.5),
                    );
                } else {
                    egui::ScrollArea::vertical().max_height(area.height() - 24.0).show(ui, |ui| {
                        for (name, id, label, latest) in &self.overview.macro_rows {
                            if let Some((date, value, prev)) = latest {
                                // Change vs the previous reading, in
                                // the series' own units (points for
                                // rates, jobs for payrolls…).
                                let delta = prev
                                    .map(|p| {
                                        let d = value - p;
                                        let arrow = if d > 0.0 { "\u{25b2}" } else if d < 0.0 { "\u{25bc}" } else { "=" };
                                        format!("  {arrow} {d:+.2}")
                                    })
                                    .unwrap_or_default();
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if w::tool_button(ui, t, ph::BELL, tr("Alert on this data"), false, 18.0)
                                        .clicked()
                                    {
                                        bell = Some((id.clone(), label.clone(), Some(*value)));
                                    }
                                    ui.label(
                                        egui::RichText::new(format!("{name}: {value:.2}{delta} ({date})"))
                                            .color(t.text3)
                                            .size(11.5),
                                    );
                                });
                            }
                        }
                    });
                }
            });
            ui.vertical(|ui| {
                ui.set_width(area.width() * 0.30);
                ui.label(
                    egui::RichText::new(tr("Europe macro · ECB, Eurostat, INE and Banco de España (no key)"))
                        .font(theme::medium(12.5))
                        .color(t.text2),
                );
                let have_eu = self.overview.europe_rows.iter().any(|(_, _, _, v)| v.is_some());
                egui::ScrollArea::vertical()
                    .id_salt("europe-macro")
                    .max_height(area.height() - 24.0)
                    .show(ui, |ui| {
                        if !have_eu {
                            ui.label(
                                egui::RichText::new(tr(
                                    "Downloads by itself into the local database; no key needed.",
                                ))
                                .color(t.text3)
                                .size(11.5),
                            );
                        }
                        for (name, id, label, latest) in &self.overview.europe_rows {
                            if let Some((date, value, prev)) = latest {
                                let delta = prev
                                    .map(|p| {
                                        let d = value - p;
                                        let arrow = if d > 0.0 {
                                            "\u{25b2}"
                                        } else if d < 0.0 {
                                            "\u{25bc}"
                                        } else {
                                            "="
                                        };
                                        format!("  {arrow} {d:+.2}")
                                    })
                                    .unwrap_or_default();
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if w::tool_button(ui, t, ph::BELL, tr("Alert on this data"), false, 18.0)
                                        .clicked()
                                    {
                                        bell = Some((id.clone(), label.clone(), Some(*value)));
                                    }
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{name}: {value:.2}{delta} ({date})"
                                        ))
                                        .color(t.text3)
                                        .size(11.5),
                                    );
                                });
                            }
                        }
                        // Scheduled macro events at their officially
                        // published time, in the user's timezone, with
                        // a bell for a notice before, at or after.
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(tr("Scheduled macro events"))
                                .font(theme::medium(12.0))
                                .color(t.text2),
                        );
                        for (kind, occurrence) in
                            crate::macro_events::upcoming(crate::alerts::now_ms(), 4)
                        {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if w::tool_button(ui, t, ph::BELL, tr("Alert on this event"), false, 18.0)
                                    .clicked()
                                {
                                    event_bell = Some((
                                        kind.id.to_string(),
                                        kind.label.to_string(),
                                        kind.source.to_string(),
                                    ));
                                }
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {}",
                                        crate::macro_events::label_text(kind.id, kind.label),
                                        crate::macro_events::when_text(&occurrence)
                                    ))
                                    .color(t.text3)
                                    .size(11.5),
                                )
                                .on_hover_text(format!(
                                    "{} · {}",
                                    kind.source,
                                    crate::macro_events::note_text(kind.id)
                                ));
                            });
                        }
                        if !self.overview.releases.is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(tr("Upcoming US releases · FRED calendar"))
                                    .font(theme::medium(12.0))
                                    .color(t.text2),
                            );
                            ui.label(
                                egui::RichText::new(tr("FRED gives the date only, no hour."))
                                    .color(t.text3)
                                    .size(11.0),
                            );
                            for r in &self.overview.releases {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if w::tool_button(ui, t, ph::BELL, tr("Alert on this event"), false, 18.0)
                                        .clicked()
                                    {
                                        event_bell = Some((
                                            format!("FRED:{}", r.name),
                                            r.name.clone(),
                                            "FRED calendar".to_string(),
                                        ));
                                    }
                                    ui.label(
                                        egui::RichText::new(format!("{} · {}", r.date, r.name))
                                            .color(t.text3)
                                            .size(11.5),
                                    );
                                });
                            }
                        }
                    });
            });
            ui.vertical(|ui| {
                ui.set_width(area.width() * 0.18);
                ui.label(
                    egui::RichText::new(tr("US Treasury yield curve · FRED (H.15)"))
                        .font(theme::medium(12.5))
                        .color(t.text2),
                );
                let curve = &self.overview.curve;
                if curve.len() < 2 {
                    ui.label(
                        egui::RichText::new(tr("Fills in once the FRED database updates."))
                            .color(t.text3)
                            .size(11.5),
                    );
                } else {
                    // Mini curve: tenor on x (log-ish spacing by years),
                    // yield on y, each point labelled with its value.
                    let (rect, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), area.height() - 52.0),
                        Sense::hover(),
                    );
                    let painter = ui.painter_at(rect);
                    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
                    for p in curve {
                        lo = lo.min(p.value);
                        hi = hi.max(p.value);
                    }
                    if hi - lo < 0.2 {
                        hi += 0.1;
                        lo -= 0.1;
                    }
                    let x = |years: f32| {
                        rect.left() + 14.0
                            + (rect.width() - 28.0) * (years.ln() - 0.25f32.ln()) / (30.0f32.ln() - 0.25f32.ln())
                    };
                    let y = |v: f64| {
                        rect.bottom() - 14.0 - (rect.height() - 28.0) * ((v - lo) / (hi - lo)) as f32
                    };
                    let pts: Vec<Pos2> = curve.iter().map(|p| pos2(x(p.years), y(p.value))).collect();
                    painter.add(egui::Shape::line(pts.clone(), Stroke::new(1.6, t.accent)));
                    for (p, at) in curve.iter().zip(&pts) {
                        painter.circle_filled(*at, 2.6, t.accent);
                        painter.text(
                            pos2(at.x, rect.bottom() - 2.0),
                            Align2::CENTER_BOTTOM,
                            p.label,
                            theme::medium(10.0),
                            t.text3,
                        );
                        painter.text(
                            pos2(at.x, at.y - 5.0),
                            Align2::CENTER_BOTTOM,
                            format!("{:.2}", p.value),
                            theme::medium(10.0),
                            t.text2,
                        );
                    }
                    let date = curve.iter().map(|p| p.date.as_str()).max().unwrap_or_default();
                    let inverted = opentern_data::history::curve_inverted(curve);
                    ui.label(
                        egui::RichText::new(if inverted {
                            trf!("Inverted curve · {date}", date = date)
                        } else {
                            trf!("Latest release · {date}", date = date)
                        })
                        .color(if inverted { t.warn } else { t.text3 })
                        .size(11.5),
                    );
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(tr(
                        "Bonds: UST:10Y, UST:TIPS10Y, UST:BE10Y and UST:2S10S chart from the Treasury feed; FD:DEBT_TOTAL, FD:TGA and FD:DEFICIT chart federal debt, Treasury cash and the monthly budget from Fiscal Data. NYFED:REC_PROB is the NY Fed yield-curve recession probability 12 months ahead, derived locally from the monthly average UST:3M10Y spread and dated in the month it refers to (not an official forecast). CME FedWatch probabilities are not automated (scraping is prohibited and its API is paid), and ICE BofA MOVE and Cboe put/call are licensed or consent-only data, so none of them is stored or shown here.",
                    ))
                    .color(t.text3)
                    .size(11.0),
                );
                ui.label(
                    egui::RichText::new(tr(
                        "Commodities: EIA:RWTC, EIA:RBRTE and EIA:RNGWHHD chart daily energy spot from the EIA; IMF:PGOLD, IMF:PCOPP and IMF:PWHEAMT chart monthly average metals and agriculture from the IMF (not daily quotes).",
                    ))
                    .color(t.text3)
                    .size(11.0),
                );
                ui.hyperlink_to(
                    tr("Open CME FedWatch by hand"),
                    "https://www.cmegroup.com/markets/interest-rates/cme-fedwatch-tool.html",
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(tr("Recent Treasury auctions · Fiscal Data"))
                        .font(theme::medium(12.5))
                        .color(t.text2),
                );
                let auctions = self
                    .overview
                    .auctions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                match auctions {
                    None => {
                        ui.label(
                            egui::RichText::new(tr("Loading the latest settled auctions…"))
                                .color(t.text3)
                                .size(11.5),
                        );
                    }
                    Some(Err(_)) => {
                        ui.label(
                            egui::RichText::new(tr(
                                "Fiscal Data did not answer; no auction results are shown rather than invented ones.",
                            ))
                            .color(t.text3)
                            .size(11.5),
                        );
                    }
                    Some(Ok(list)) => {
                        for a in list.iter().take(4) {
                            let high_yield = a
                                .high_yield
                                .map(|y| format!("{y:.3}%"))
                                .unwrap_or_else(|| "—".into());
                            let bid_to_cover = a
                                .bid_to_cover
                                .map(|b| format!("{b:.2}"))
                                .unwrap_or_else(|| "—".into());
                            ui.label(
                                egui::RichText::new(trf!(
                                    "{date} · {desc} · high yield {high_yield} · bid-to-cover {bid_to_cover}",
                                    date = a.date,
                                    desc = a.desc,
                                    high_yield = high_yield,
                                    bid_to_cover = bid_to_cover
                                ))
                                .color(t.text3)
                                .size(11.0),
                            );
                        }
                    }
                }
            });
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(tr("Company facts · SEC EDGAR"))
                        .font(theme::medium(12.5))
                        .color(t.text2),
                );
                let sec = self.overview.sec.lock().unwrap_or_else(|e| e.into_inner()).clone();
                match (us, sec) {
                    (false, _) => {
                        ui.label(
                            egui::RichText::new(tr("Open a US stock to see its filed annual figures."))
                                .color(t.text3)
                                .size(11.5),
                        );
                    }
                    (true, None) => {
                        ui.add(egui::Spinner::new().size(14.0).color(t.text3));
                    }
                    (true, Some((_, Err(e)))) => {
                        ui.label(egui::RichText::new(trm(&e)).color(t.text3).size(11.5));
                    }
                    (true, Some((_, Ok(f)))) => {
                        let money = |v: Option<(f64, i64)>| match v {
                            Some((x, fy)) => format!("${:.1}B ({fy})", x / 1e9),
                            None => "—".into(),
                        };
                        let pct = |v: Option<f64>| match v {
                            Some(x) => format!("{:.1}%", x * 100.0),
                            None => "—".into(),
                        };
                        let eps = match f.eps_diluted {
                            Some((x, fy)) => format!("${x:.2} ({fy})"),
                            None => "—".into(),
                        };
                        for line in [
                            f.name.clone(),
                            format!("{}: {}", tr("Revenue"), money(f.revenue)),
                            format!("{}: {}", tr("Gross profit"), money(f.gross_profit)),
                            format!("{}: {}", tr("Operating income"), money(f.operating_income)),
                            format!("{}: {}", tr("Net income"), money(f.net_income)),
                            format!("{}: {}", tr("Net margin"), pct(f.net_margin())),
                            format!("{}: {}", tr("EPS (diluted)"), eps),
                            format!("{}: {}", tr("Cash"), money(f.cash)),
                            format!("{}: {}", tr("Long-term debt"), money(f.long_term_debt)),
                            format!("{}: {}", tr("Assets"), money(f.assets)),
                            format!("{}: {}", tr("Equity"), money(f.equity)),
                            format!("ROE: {}", pct(f.roe())),
                        ] {
                            ui.label(egui::RichText::new(line).color(t.text3).size(11.5));
                        }
                    }
                }
            });
        });
        if let Some((event, label, source)) = event_bell {
            self.open_event_alert_dialog(&event, &label, &source);
        }
        if let Some((series, label, value)) = bell {
            // Honest coverage from the watcher's own source list:
            // FRED/BGeometrics need the user's key and stay here;
            // ECB, Eurostat and Coin Metrics are public.
            let coverage = crate::external::series_coverage(&series);
            self.open_series_alert_dialog(&series, &label, value, coverage);
        }
    }

    fn overview_header(&mut self, ui: &mut Ui, t: &Theme) {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut market = self.overview.market;
        let widest = w::widest(
            ui,
            egui::TextStyle::Body.resolve(ui.style()),
            Market::ALL.iter().map(|m| tr(m.label())),
        );
        w::combo("overview-market")
            .selected_text(tr(market.label()))
            .width((widest + 34.0).max(110.0))
            .show_ui(ui, |ui| {
                for m in Market::ALL {
                    w::option_value(ui, &mut market, m, tr(m.label()));
                }
            });
        if market != self.overview.market {
            self.overview.market = market;
            self.overview.sector = None;
            self.save_overview();
            if !self.overview.boards.contains_key(&market) {
                self.overview_fetch(market);
            }
        }
        ui.add_space(6.0);
        let narrow = ui.max_rect().width() < 700.0;
        if !narrow {
            ui.label(
                egui::RichText::new(self.overview.market.universe())
                    .font(theme::medium(12.5))
                    .color(t.text3),
            );
            ui.add_space(2.0);
        }
        w::vdivider(ui, t);
        // The heatmap, or a chart in its place.
        if map_button(ui, t, self.overview.chart.is_none(), 30.0, tr("Heatmap")).clicked()
            && self.overview.chart.is_some()
        {
            self.overview.chart = None;
            self.overview.from_all = false;
            self.save_overview();
        }
        // Stocks here have no valuation numbers.
        let offered = [
            Chart::All,
            Chart::Performance,
            Chart::Ranking,
            Chart::Returns,
            Chart::Rotation,
            Chart::Correlation,
            Chart::Contribution,
        ];
        // The period buttons keep their room; the picker gives way.
        let chips: f32 = Period::ALL
            .iter()
            .map(|p| w::widest(ui, theme::medium(13.0), [tr(p.label())]).max(14.0) + 20.0)
            .sum();
        let room = ui.available_width() - chips - 64.0;
        if analysis::picker(ui, t, "overview-chart", &mut self.overview.chart, &offered, room) {
            self.overview.from_all = false;
            self.save_overview();
        }
        w::vdivider(ui, t);
        if analysis::periods(ui, t, &mut self.overview.period, self.overview.chart) {
            self.save_overview();
        }
        if let Some(s) = self.overview.sector.clone() {
            w::vdivider(ui, t);
            let label = format!("{s}  {}", ph::X);
            if w::bar_button(ui, t, None, &label, tr("All sectors (Esc)"), false).clicked() {
                self.overview.sector = None;
            }
        }
        // The legend on the right, while there's room.
        let room = ui.available_width();
        let m = self.overview.market;
        let busy = self.overview.loading(m) && self.overview.boards.contains_key(&m);
        let error = self.overview.errors.get(&m).map(|e| trm(e).into_owned());
        let board = self.overview.boards.get(&m);
        let now = jiff::Timestamp::now().as_millisecond();
        // Prices refresh every 30 s while the market trades; five minutes
        // without any is worth a word.
        let stale = self
            .overview
            .got
            .get(&m)
            .map(|at| at.elapsed())
            .filter(|d| *d >= crate::chart::STALE_AFTER && trading(m, now) && board.is_some());
        let extended = (m == Market::Us)
            .then(|| opentern_core::calendar::us_extended(jiff::Timestamp::now().as_millisecond()))
            .flatten();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if room > 150.0 {
                legend(ui, t, self.overview.period, board);
            }
            if let Some(e) = extended.filter(|_| room > 330.0) {
                ui.add_space(6.0);
                extended_chip(ui, t, e);
            }
            let old = stale.map(|d| trf!("No new prices for {}", crate::format::span(d)));
            let warning = match (error.filter(|_| board.is_some()), old) {
                (Some(e), Some(o)) => Some(format!("{e}\n{o}")),
                (e, o) => e.or(o),
            };
            if busy {
                ui.add(egui::Spinner::new().size(13.0).color(t.text3));
            } else if let Some(w) = warning {
                ui.label(
                    egui::RichText::new(ph::WARNING_CIRCLE)
                        .font(theme::regular(14.0))
                        .color(t.warn),
                )
                .on_hover_text(w);
            }
        });
    }

    /// The market (or the sector zoomed into) for the charts: by sector,
    /// or the sector's stocks. Built again when the board, its prices or
    /// the zoom change.
    pub(crate) fn market_set(&mut self, board: &Board) -> std::sync::Arc<Set> {
        use std::hash::{Hash, Hasher};
        let only = self.overview.sector.clone();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (board.market.key(), &only, board.at, board.members.len()).hash(&mut h);
        for m in &board.members {
            m.price.to_bits().hash(&mut h);
        }
        let key = h.finish();
        if let Some((k, s)) = &self.overview.set
            && *k == key
        {
            return s.clone();
        }
        let set = std::sync::Arc::new(market_set(board, only.as_deref()));
        self.overview.set = Some((key, set.clone()));
        set
    }

    /// The map in `map`, scrolling down to the sectors too small for it.
    pub(crate) fn heat_map_scrolled(
        &self,
        ui: &mut Ui,
        t: &Theme,
        board: &Board,
        map: Rect,
        spec: &MapSpec,
        salt: &str,
    ) -> Option<Click> {
        let view_h = map.height();
        let full = if spec.only.is_none() {
            let weights: Vec<f64> = sectors(board, None).iter().map(|g| g.1).collect();
            let (_, h) = plan(&weights, map.width(), view_h);
            if h > view_h {
                plan(&weights, map.width() - SCROLL_GAP, view_h).1
            } else {
                h
            }
        } else {
            view_h
        };
        if full <= view_h {
            return self.heat_map(ui, t, board, map, view_h, spec);
        }
        // Sectors that didn't fit sit below: scroll down to them.
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(map));
        c.set_clip_rect(map.intersect(ui.clip_rect()));
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        egui::ScrollArea::vertical()
            .id_salt((spec.id, salt))
            .scroll_source(egui::scroll_area::ScrollSource::MOUSE_WHEEL | egui::scroll_area::ScrollSource::SCROLL_BAR)
            .auto_shrink([false, false])
            .show(&mut c, |ui| {
                // Room on the right for the scrollbar, clear of the tiles.
                let w = ui.available_width().min(map.width()) - SCROLL_GAP;
                let (r, _) = ui.allocate_exact_size(vec2(w, full), Sense::hover());
                self.heat_map(ui, t, board, r, view_h, spec)
            })
            .inner
    }

    fn overview_spec(&self) -> MapSpec<'_> {
        MapSpec {
            id: "overview-map",
            period: self.overview.period,
            only: self.overview.sector.as_deref(),
            still_hover: self.overview.still_hover.as_deref(),
            sector_change: None,
            weights: None,
            drawn: Some(&self.overview.drawn),
        }
    }

    /// The map. Returns what was clicked.
    pub(crate) fn heat_map(
        &self,
        ui: &mut Ui,
        t: &Theme,
        board: &Board,
        area: Rect,
        view_h: f32,
        spec: &MapSpec,
    ) -> Option<Click> {
        let resp = ui.interact(area, Id::new(spec.id), Sense::click());
        // What shows of the map (it may scroll).
        let seen = area.intersect(ui.clip_rect());
        let hover = resp.hover_pos();
        let p = ui.painter_at(area);
        let period = spec.period;
        let only = spec.only;
        let groups = sectors(board, only);
        let mut click = None;
        let mut hot: Option<(&Member, Rect)> = None;
        let scratch = std::cell::RefCell::new(Drawn::default());
        let mut drawn = spec.drawn.unwrap_or(&scratch).borrow_mut();
        drawn.tiles.clear();
        drawn.sectors.clear();
        if groups.is_empty() {
            return None;
        }
        let weights: Vec<f64> = groups.iter().map(|g| g.1).collect();
        let gap = 3.0;
        let rects: Vec<Rect> = if only.is_some() {
            crate::indices::squarify(&weights, area)
        } else {
            plan(&weights, area.width(), view_h)
                .0
                .into_iter()
                .map(|r| r.translate(area.min.to_vec2()))
                .collect()
        };
        for ((name, _, members), r) in groups.iter().zip(rects) {
            let r = r.shrink(gap / 2.0);
            if r.width() < 2.0 || r.height() < 2.0 {
                continue;
            }
            // The sector's name across its top: a click zooms in.
            let titled = r.height() > SECTOR_H + 14.0 && r.width() > 36.0 && only.is_none();
            let body = if titled {
                let bar = Rect::from_min_size(r.min, vec2(r.width(), SECTOR_H));
                drawn.sectors.push((name.clone(), bar));
                let hovered = hover.is_some_and(|h| bar.contains(h));
                let font = theme::medium(11.5);
                let ch = match spec.sector_change.and_then(|c| c.get(name)) {
                    Some(c) => c[period.index()],
                    None => weighted(members, period, board.sizing),
                };
                let title = format!("{name} ›");
                let text = crate::format::elide_to(&p, &title, &font, r.width() - 8.0);
                let color = if hovered { t.text } else { t.text2 };
                p.text(
                    bar.left_center() + vec2(3.0, 0.0),
                    Align2::LEFT_CENTER,
                    &text,
                    font.clone(),
                    color,
                );
                let used = p.layout_no_wrap(text, font.clone(), color).size().x;
                if r.width() - used > 70.0 && ch.is_finite() {
                    let c = if ch >= 0.0 { t.up() } else { t.down() };
                    p.text(
                        bar.right_center() - vec2(3.0, 0.0),
                        Align2::RIGHT_CENTER,
                        crate::format::signed_pct(ch),
                        theme::medium(11.0),
                        with_alpha(c, 0.9),
                    );
                }
                if hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        click = Some(Click::Sector(name.clone()));
                    }
                }
                Rect::from_min_max(pos2(r.left(), r.top() + SECTOR_H), r.max)
            } else {
                r
            };
            let ws: Vec<f64> = members.iter().map(|(_, wt)| *wt).collect();
            for ((m, _), tr) in members.iter().zip(crate::indices::squarify(&ws, body)) {
                let tr = tr.shrink(0.5);
                if tr.width() < 0.5 || tr.height() < 0.5 {
                    continue;
                }
                drawn.tiles.push((m.symbol.id.clone(), tr));
                let c = m.change(period);
                let f = fill(t, c, period);
                p.rect_filled(
                    tr,
                    CornerRadius::same(if tr.width().min(tr.height()) > 24.0 { 2 } else { 1 }),
                    f,
                );
                self.tile_label(&p, t, m, c, f, tr);
                if hover.is_some_and(|h| tr.contains(h)) || spec.still_hover == Some(short(m).as_str()) {
                    hot = Some((m, tr));
                }
            }
        }
        if let Some((m, r)) = hot {
            p.rect_stroke(
                r,
                CornerRadius::same(2),
                Stroke::new(1.5, with_alpha(Color32::WHITE, 0.85)),
                egui::StrokeKind::Inside,
            );
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if resp.clicked() && click.is_none() {
                click = Some(Click::Tile(m.symbol.clone()));
            }
            let still = spec.still_hover.map(|_| r.center());
            if let Some(h) = hover.or(still) {
                self.hover_card(ui, t, board, m, h, seen, spec);
            }
        }
        click
    }

    fn tile_label(&self, p: &egui::Painter, t: &Theme, m: &Member, change: f64, fill: Color32, r: Rect) {
        let side = r.width().min(r.height());
        let ink = ink(t, fill);
        let soft = with_alpha(ink, 0.88);
        let name = short(m);
        let pct = crate::format::signed_pct(change).replace('-', "−");
        if side >= 58.0 && r.width() >= 64.0 {
            let lr = (side * 0.17).clamp(8.0, 22.0);
            let big = (side * 0.14).clamp(10.0, 21.0);
            let small = (big * 0.78).max(9.5);
            let block = lr * 2.0 + 6.0 + big + 3.0 + small;
            let top = r.center().y - block / 2.0;
            self.logos.paint(p, t, &m.symbol, pos2(r.center().x, top + lr), lr);
            let font = theme::semibold(big);
            let label = crate::format::elide_to(p, &name, &font, r.width() - 10.0);
            p.text(
                pos2(r.center().x, top + lr * 2.0 + 6.0),
                Align2::CENTER_TOP,
                label,
                font,
                ink,
            );
            p.text(
                pos2(r.center().x, top + lr * 2.0 + 9.0 + big),
                Align2::CENTER_TOP,
                pct,
                theme::medium(small),
                soft,
            );
        } else if side >= 30.0 && r.width() >= 40.0 {
            let font = theme::semibold(10.0);
            let label = crate::format::elide_to(p, &name, &font, r.width() - 6.0);
            p.text(r.center() - vec2(0.0, 6.0), Align2::CENTER_CENTER, label, font, ink);
            p.text(
                r.center() + vec2(0.0, 6.5),
                Align2::CENTER_CENTER,
                pct,
                theme::medium(9.0),
                soft,
            );
        } else if r.height() >= 14.0 && r.width() >= 74.0 && r.width() > r.height() * 2.5 {
            // Wide and short: one line.
            let font = theme::semibold(9.5);
            let line = format!("{name}  {pct}");
            let label = crate::format::elide_to(p, &line, &font, r.width() - 8.0);
            p.text(r.center(), Align2::CENTER_CENTER, label, font, ink);
        } else if side >= 18.0 {
            self.logos.paint(p, t, &m.symbol, r.center(), (side * 0.32).min(10.0));
        }
    }

    /// The card beside the pointer: name, line, price, change, size.
    #[allow(clippy::too_many_arguments)]
    fn hover_card(&self, ui: &Ui, t: &Theme, board: &Board, m: &Member, at: Pos2, area: Rect, spec: &MapSpec) {
        let p = ui
            .ctx()
            .layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("overview-card")));
        let w = 236.0;
        let period = spec.period;
        let change = m.change(period);
        let size_label = match board.sizing {
            Sizing::Volume => tr("24h volume"),
            _ => tr("Market cap"),
        };
        let mut rows: Vec<(String, String, Color32)> = vec![
            (tr("Price").into(), price(m.price), t.text),
            (
                trf!("Change {}", tr(period.label())),
                crate::format::signed_pct(change),
                if change >= 0.0 { t.up() } else { t.down() },
            ),
        ];
        if let Some(e) = m.ext.filter(|e| e.fresh(jiff::Timestamp::now().as_millisecond())) {
            let ch = e.change();
            rows.push((
                tr(e.session.label()).into(),
                format!("{}  {}", price(e.price), crate::format::signed_pct(ch)),
                if ch >= 0.0 { t.up() } else { t.down() },
            ));
        }
        // Its weight, for a member of an index.
        let weight = spec.weights.and_then(|ws| {
            let k = board.members.iter().position(|x| std::ptr::eq(x, m))?;
            ws.get(k).copied().filter(|w| w.is_finite())
        });
        if let Some(wt) = weight {
            rows.push((tr("Weight").into(), format!("{wt:.1}%"), t.text));
        } else if board.sizing != Sizing::Equal {
            rows.push((size_label.into(), money(m.cap, &board.currency, board.market), t.text));
        }
        let line_h = if m.closes.len() > 2 { 40.0 } else { 0.0 };
        let h = 16.0 + 34.0 + 8.0 + line_h + rows.len() as f32 * 21.0 + 10.0;
        let mut pos = at + vec2(16.0, 18.0);
        let screen = ui.ctx().content_rect();
        if pos.x + w > area.right().min(screen.right()) - 4.0 {
            pos.x = at.x - 16.0 - w;
        }
        if pos.y + h > screen.bottom() - 4.0 {
            pos.y = (at.y - 18.0 - h).max(screen.top() + 4.0);
        }
        let card = Rect::from_min_size(pos, vec2(w, h));
        p.rect_filled(
            card.translate(vec2(0.0, 6.0)).expand(2.0),
            CornerRadius::same(12),
            Color32::from_black_alpha(if t.dark { 70 } else { 22 }),
        );
        p.rect(
            card,
            CornerRadius::same(10),
            t.elevated,
            Stroke::new(1.0, t.border),
            egui::StrokeKind::Inside,
        );
        let x = card.left() + 14.0;
        let mut y = card.top() + 16.0;
        self.logos.paint(&p, t, &m.symbol, pos2(x + 13.0, y + 13.0), 13.0);
        let tx = x + 34.0;
        let tw = card.right() - 14.0 - tx;
        let f = theme::semibold(13.0);
        p.text(
            pos2(tx, y - 1.0),
            Align2::LEFT_TOP,
            crate::format::elide_to(&p, &short(m), &f, tw),
            f,
            t.text,
        );
        // Coins have no name apart from their ticker (shown above).
        let sub = if m.name.is_empty() || m.name.eq_ignore_ascii_case(&short(m)) {
            m.sector.clone()
        } else if m.industry.is_empty() || m.industry == m.name {
            format!("{} · {}", m.name, m.sector)
        } else {
            format!("{} · {}", m.name, m.industry)
        };
        let f = theme::regular(11.0);
        p.text(
            pos2(tx, y + 16.0),
            Align2::LEFT_TOP,
            crate::format::elide_to(&p, &sub, &f, tw),
            f,
            t.text3,
        );
        y += 34.0 + 8.0;
        if line_h > 0.0 {
            let r = Rect::from_min_size(pos2(x, y), vec2(w - 28.0, line_h - 10.0));
            let (lo, hi) = m
                .closes
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), c| (l.min(*c), h.max(*c)));
            let span = (hi - lo).max(hi.abs() * 1e-6).max(1e-9);
            let n = m.closes.len() as f32 - 1.0;
            let pts: Vec<Pos2> = m
                .closes
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    pos2(
                        r.left() + r.width() * i as f32 / n,
                        r.bottom() - (c - lo) / span * r.height(),
                    )
                })
                .collect();
            let up = m.closes.last() >= m.closes.first();
            p.add(egui::Shape::line(
                pts,
                Stroke::new(1.4, if up { t.up() } else { t.down() }),
            ));
            y += line_h;
        }
        for (k, v, c) in rows {
            p.text(pos2(x, y), Align2::LEFT_TOP, k, theme::regular(12.0), t.text2);
            p.text(
                pos2(card.right() - 14.0, y),
                Align2::RIGHT_TOP,
                v,
                theme::medium(12.0),
                c,
            );
            y += 21.0;
        }
    }
}

/// See [`App::market_set`].
fn market_set(board: &Board, only: Option<&str>) -> Set {
    let today = analysis::now();
    let sizing = board.sizing;
    let size_text = |v: f64| {
        if sizing == Sizing::Equal || !v.is_finite() {
            String::new()
        } else {
            money(v, &board.currency, board.market)
        }
    };
    let groups = sectors(board, None);
    let hist =
        |m: &Member| analysis::with_now(m.history.iter().map(|(d, c)| (*d, *c as f64)).collect(), m.price, today);
    // What a group was worth when each period began, counting the members
    // `weighted` counts (those with a change).
    let start_of = |members: &[(&Member, f64)]| {
        let mut out = [0.0; opentern_data::overview::PERIODS];
        for p in Period::ALL {
            for (m, wt) in members {
                let c = m.change(p);
                if c.is_finite() && c > -100.0 {
                    out[p.index()] += if sizing == Sizing::MarketCap {
                        wt / (1.0 + c / 100.0)
                    } else {
                        *wt
                    };
                }
            }
        }
        out
    };
    let per_period = |members: &[(&Member, f64)]| {
        let mut c = [f64::NAN; opentern_data::overview::PERIODS];
        for p in Period::ALL {
            c[p.index()] = weighted(members, p, sizing);
        }
        c
    };
    // Every member's line once; sectors and the market are baskets of them.
    let lines: HashMap<&str, Vec<(i64, f64)>> = groups
        .iter()
        .flat_map(|g| g.2.iter())
        .filter(|(m, _)| only.is_none_or(|s| s == m.sector))
        .map(|(m, _)| (m.symbol.id.as_str(), hist(m)))
        .collect();
    let basket_of = |members: &[(&Member, f64)]| {
        let parts: Vec<(&[(i64, f64)], f64)> = members
            .iter()
            .filter_map(|(m, w)| lines.get(m.symbol.id.as_str()).map(|l| (l.as_slice(), *w)))
            .filter(|(l, _)| l.len() > 1)
            .collect();
        analysis::basket(&parts)
    };
    // Each period's line from the members `weighted` counts for it.
    let lines_of = |members: &[(&Member, f64)]| {
        let per: [analysis::Hist; opentern_data::overview::PERIODS] = std::array::from_fn(|i| {
            let p = Period::ALL[i];
            let with: Vec<(&Member, f64)> = members
                .iter()
                .filter(|(m, _)| m.change(p).is_finite())
                .copied()
                .collect();
            basket_of(&with)
        });
        Some(Box::new(per))
    };
    let size_label = match sizing {
        Sizing::Volume => nt!("24h volume"),
        _ => nt!("Market cap"),
    };
    match only {
        Some(sector) => {
            let Some(g) = groups.iter().find(|g| g.0 == sector) else {
                return Set::default();
            };
            let items =
                g.2.iter()
                    .map(|(m, w)| Item {
                        key: m.symbol.id.clone(),
                        name: short(m),
                        size: *w,
                        size_text: size_text(m.cap),
                        change: m.change,
                        history: lines.get(m.symbol.id.as_str()).cloned().unwrap_or_default(),
                        values: HashMap::new(),
                        start: Some(start_of(&[(*m, *w)])),
                        lines: None,
                    })
                    .collect();
            let bench = Item {
                key: g.0.clone(),
                name: tr(&g.0).to_string(),
                size: g.1,
                size_text: size_text(g.1),
                change: per_period(&g.2),
                history: basket_of(&g.2),
                values: HashMap::new(),
                start: None,
                lines: lines_of(&g.2),
            };
            Set {
                id: format!("overview:{}:{sector}", board.market.key()),
                items,
                bench: Some(bench),
                parts: true,
                size_label,
                from_last: false,
            }
        }
        None => {
            let items = groups
                .iter()
                .map(|g| Item {
                    key: g.0.clone(),
                    name: tr(&g.0).to_string(),
                    size: g.1,
                    size_text: size_text(g.1),
                    change: per_period(&g.2),
                    history: basket_of(&g.2),
                    values: HashMap::new(),
                    start: Some(start_of(&g.2)),
                    lines: lines_of(&g.2),
                })
                .collect();
            let all: Vec<(&Member, f64)> = groups.iter().flat_map(|g| g.2.iter().copied()).collect();
            let bench = Item {
                key: String::new(),
                name: board.market.universe().to_string(),
                size: all.iter().map(|x| x.1).sum(),
                size_text: String::new(),
                change: per_period(&all),
                history: basket_of(&all),
                values: HashMap::new(),
                start: None,
                lines: lines_of(&all),
            };
            Set {
                id: format!("overview:{}", board.market.key()),
                items,
                bench: Some(bench),
                parts: true,
                size_label,
                from_last: false,
            }
        }
    }
}

pub enum Click {
    Tile(opentern_core::Symbol),
    Sector(String),
}

/// What a heatmap shows besides its board: the market overview's, or the
/// custom indices' (`indices::indices_map`).
pub(crate) struct MapSpec<'a> {
    pub id: &'static str,
    pub period: Period,
    /// The sector zoomed into.
    pub only: Option<&'a str>,
    /// Screenshots: the tile to show as hovered.
    pub still_hover: Option<&'a str>,
    /// Each sector's own change per period (an index's), in place of its
    /// tiles' weighted average.
    pub sector_change: Option<&'a HashMap<String, [f64; opentern_data::overview::PERIODS]>>,
    /// Each member's weight in its sector, in percent (by position in
    /// `Board::members`): the hover card shows it instead of the size.
    pub weights: Option<&'a [f64]>,
    pub drawn: Option<&'a std::cell::RefCell<Drawn>>,
}

/// Whether a market's prices move now (US stocks include pre-market and
/// after hours, for the hover card's figure).
fn trading(m: Market, now_ms: i64) -> bool {
    opentern_core::calendar::trading(cal_market(m), now_ms)
}

/// Whether the market traded after a board built at `at`: a session (US:
/// with its after hours) ended in between. Only asked while it's closed.
fn traded_since(m: Market, at: i64, now_ms: i64) -> bool {
    opentern_core::calendar::closed_between(cal_market(m), at, now_ms)
}

fn cal_market(m: Market) -> opentern_core::calendar::Market {
    use opentern_core::calendar as cal;
    match m {
        Market::Crypto => cal::Market::Crypto,
        Market::Us => cal::Market::Us,
        Market::India => cal::Market::India,
    }
}

/// ☀ Pre-market / ☾ After hours, while US stocks trade outside the
/// regular session.
fn extended_chip(ui: &mut Ui, t: &Theme, e: opentern_core::calendar::Extended) {
    let col = crate::chart::extended_color(t, e);
    let icon = match e {
        opentern_core::calendar::Extended::Pre => ph::SUN,
        opentern_core::calendar::Extended::Post => ph::MOON,
    };
    ui.label(
        egui::RichText::new(format!("{icon} {}", tr(e.label())))
            .font(theme::medium(12.0))
            .color(col),
    )
    .on_hover_text(tr(
        "Tiles show the regular session. Hover one for its extended-hours price.",
    ));
}

/// One line of breadth over the board's universe for the picked
/// period, computed here from the board already loaded (nothing is
/// fetched for it). It is an approximation over that universe, not
/// the official exchange-wide advance/decline line; the tooltip
/// says so and names where the board's prices came from.
pub(crate) fn breadth_strip(ui: &mut Ui, t: &Theme, board: &Board, period: Period) {
    let b = board.breadth(period);
    if b.counted == 0 {
        return;
    }
    ui.spacing_mut().item_spacing.x = 10.0;
    let pct = |v: f64| format!("{v:+.2}%");
    let share =
        |(above, counted): (usize, usize)| (counted > 0).then_some(above as f64 * 100.0 / counted.max(1) as f64);
    let head = ui.label(
        egui::RichText::new(trf!(
            "Breadth · {} · {} (local approximation)",
            board.market.universe(),
            period.label()
        ))
        .font(theme::medium(12.0))
        .color(t.text2),
    );
    head.on_hover_text(trf!(
        "Computed on this computer from the {} members already loaded for the map ({}). \
         Advancers, decliners and the median use the picked period; the averages and \
         52-week highs/lows use the daily closes held for each member. It covers this \
         universe only, not every listed stock, so it is not the official \
         advance/decline line.",
        board.members.len(),
        board.source
    ));
    ui.label(
        egui::RichText::new(trf!("{} up", b.advancers))
            .font(theme::regular(12.0))
            .color(t.pos),
    );
    ui.label(
        egui::RichText::new(trf!("{} down", b.decliners))
            .font(theme::regular(12.0))
            .color(t.neg),
    );
    if b.unchanged > 0 {
        ui.label(
            egui::RichText::new(trf!("{} flat", b.unchanged))
                .font(theme::regular(12.0))
                .color(t.text3),
        );
    }
    // Most telling first: what doesn't fit goes from the end into the
    // info icon's tooltip.
    let mut parts = vec![
        trf!("{:.0}% advancing", b.pct_advancing()),
        trf!("median {}", pct(b.median)),
    ];
    if b.extremes_counted > 0 {
        parts.push(trf!("52-week highs {} · lows {}", b.new_highs, b.new_lows));
    }
    if let Some(v) = share(b.above_sma50) {
        parts.push(trf!("{:.0}% above SMA50", v));
    }
    if let Some(v) = share(b.above_sma200) {
        parts.push(trf!("{:.0}% above SMA200", v));
    }
    if b.size_weighted.is_finite() {
        parts.push(trf!(
            "equal-weighted {} vs size-weighted {}",
            pct(b.equal_weight),
            pct(b.size_weighted)
        ));
    }
    const SEP: &str = "  ·  ";
    let font = theme::regular(12.0);
    let width = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_string(), font.clone(), t.text3)
            .size()
            .x
    };
    let widths: Vec<f32> = parts.iter().map(|p| width(p)).collect();
    let shown = parts_that_fit(&widths, width(SEP), 24.0, ui.available_width());
    let hidden = parts.split_off(shown);
    if !parts.is_empty() {
        ui.label(egui::RichText::new(parts.join(SEP)).font(font).color(t.text3));
    }
    if !hidden.is_empty() {
        ui.label(egui::RichText::new(ph::INFO).size(14.0).color(t.text3))
            .on_hover_text(hidden.join("\n"));
    }
}

/// How many of the parts, taken in order, fit in `room` with `sep`
/// between them, keeping `more` free for the icon that holds the rest
/// when some don't.
fn parts_that_fit(widths: &[f32], sep: f32, more: f32, room: f32) -> usize {
    let upto = |n: usize| widths[..n].iter().sum::<f32>() + sep * n.saturating_sub(1) as f32;
    if upto(widths.len()) <= room {
        return widths.len();
    }
    (0..widths.len()).rev().find(|&n| upto(n) + more <= room).unwrap_or(0)
}

/// −3% ▮▮▮▮▮▮▮ +3%, for the period's scale.
pub(crate) fn legend(ui: &mut Ui, t: &Theme, period: Period, board: Option<&Board>) {
    let s = scale(period);
    let label = |v: f64| {
        format!(
            "{}{}%",
            if v > 0.0 {
                "+"
            } else if v < 0.0 {
                "−"
            } else {
                ""
            },
            v.abs()
        )
    };
    let f = theme::regular(11.0);
    ui.label(egui::RichText::new(label(s)).font(f.clone()).color(t.text3));
    let (r, resp) = ui.allocate_exact_size(vec2(7.0 * 12.0, 10.0), Sense::hover());
    let p = ui.painter();
    for (i, k) in [1.0, 0.6, 0.25, 0.0, -0.25, -0.6, -1.0].iter().enumerate() {
        // Laid out right to left.
        let x = r.right() - (i as f32 + 1.0) * 12.0;
        let cell = Rect::from_min_size(pos2(x + 1.0, r.top()), vec2(10.0, r.height()));
        p.rect_filled(cell, CornerRadius::same(2), fill(t, k * s, period));
    }
    ui.label(egui::RichText::new(label(-s)).font(f).color(t.text3));
    if let Some(b) = board {
        let sized = match b.sizing {
            Sizing::MarketCap => trf!("Sized by market cap, from {}", b.source),
            Sizing::Volume => trf!("Sized by 24h volume, from {}", b.source),
            Sizing::Equal => tr("Market caps didn't load, so every tile is the same size").into(),
        };
        resp.on_hover_text(sized);
    }
}

#[cfg(test)]
mod tests {
    /// Against real boards (network): the charts' numbers agree with the
    /// heatmap's and with each other. Prints the market's own move per
    /// period, to hold against the index (S&P 500, NIFTY 500).
    #[test]
    fn the_breadth_line_keeps_what_fits() {
        let w = [50.0, 60.0, 70.0];
        assert_eq!(
            parts_that_fit(&w, 10.0, 20.0, 200.0),
            3,
            "all, with no icon to make room for"
        );
        assert_eq!(parts_that_fit(&w, 10.0, 20.0, 199.0), 2);
        assert_eq!(parts_that_fit(&w, 10.0, 20.0, 139.0), 1, "the icon's room counts");
        assert_eq!(parts_that_fit(&w, 10.0, 20.0, 60.0), 0);
        assert_eq!(parts_that_fit(&[], 10.0, 20.0, 0.0), 0);
    }

    #[test]
    #[ignore]
    fn live_market_charts_add_up() {
        use crate::analysis::{changes_of, contributions, now};
        let dir = std::env::temp_dir().join(format!("opentern-live-charts-{}", std::process::id()));
        for m in [Market::Us, Market::India] {
            let b = opentern_data::overview::board(m, &dir, false).expect("a board");
            let set = super::market_set(&b, None);
            // Every member's own line ends at its change.
            let mut off = Vec::new();
            for x in &b.members {
                let h =
                    crate::analysis::with_now(x.history.iter().map(|(d, c)| (*d, *c as f64)).collect(), x.price, now());
                let l = changes_of(&h, now());
                for p in Period::ALL {
                    if (l[p.index()] - x.change(p)).abs() > 0.01 && x.change(p).is_finite() {
                        off.push(format!(
                            "{} {} {:+.2} vs {:+.2}",
                            x.symbol.id,
                            p.label(),
                            l[p.index()],
                            x.change(p)
                        ));
                    }
                }
            }
            println!(
                "  members whose line is off: {} {:?}",
                off.len(),
                &off[..off.len().min(6)]
            );
            let bench = set.bench.as_ref().unwrap();
            let line: Vec<f64> = Period::ALL
                .iter()
                .map(|p| changes_of(bench.lines.as_ref().map_or(&bench.history, |l| &l[p.index()]), now())[p.index()])
                .collect();
            println!("{m:?}: {} members, {} sectors", b.members.len(), set.items.len());
            for p in Period::ALL {
                let sum: f64 = contributions(&set, p).iter().map(|c| c.1).sum();
                println!(
                    "  {:>3}  market {:+7.2}%  its line {:+7.2}%  contributions {:+7.2}%",
                    p.label(),
                    bench.change(p),
                    line[p.index()],
                    sum
                );
                // The market's line ends at its move, and so do its
                // contributions.
                assert!(
                    (line[p.index()] - bench.change(p)).abs() < 0.05,
                    "{p:?}: line {} vs {}",
                    line[p.index()],
                    bench.change(p)
                );
                assert!(
                    (sum - bench.change(p)).abs() < 0.05,
                    "{p:?}: {sum} vs {}",
                    bench.change(p)
                );
            }
            // Every sector's chart change is the heatmap's sector label.
            for g in sectors(&b, None) {
                let it = set.items.iter().find(|i| i.key == g.0).unwrap();
                for p in Period::ALL {
                    let want = weighted(&g.2, p, b.sizing);
                    assert!(
                        (it.change(p) - want).abs() < 1e-9 || (!want.is_finite() && !it.change(p).is_finite()),
                        "{}",
                        g.0
                    );
                }
                let l: Vec<f64> = Period::ALL
                    .iter()
                    .map(|p| changes_of(it.lines.as_ref().map_or(&it.history, |l| &l[p.index()]), now())[p.index()])
                    .collect();
                println!(
                    "    {:<24} 1M {:+6.2}% (line {:+6.2}%)  1Y {:+6.2}% (line {:+6.2}%)",
                    g.0,
                    it.change(Period::Month),
                    l[Period::Month.index()],
                    it.change(Period::Year),
                    l[Period::Year.index()]
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn a_closed_market_is_rebuilt_once_after_its_close() {
        let ms = |s: &str| s.parse::<jiff::Timestamp>().unwrap().as_millisecond();
        // Thu 19 Nov 2026. US: regular 14:30–21:00 UTC, after hours to 01:00.
        let us = Market::Us;
        assert!(traded_since(us, ms("2026-11-19T20:58:00Z"), ms("2026-11-20T02:00:00Z")));
        assert!(traded_since(us, ms("2026-11-20T00:59:00Z"), ms("2026-11-20T02:00:00Z")));
        assert!(!traded_since(
            us,
            ms("2026-11-20T01:01:00Z"),
            ms("2026-11-20T06:00:00Z")
        ));
        // Built Friday night, looked at on Sunday: nothing traded.
        assert!(!traded_since(
            us,
            ms("2026-11-21T02:00:00Z"),
            ms("2026-11-22T18:00:00Z")
        ));
        // India: 09:15–15:30 IST = 03:45–10:00 UTC.
        let india = Market::India;
        assert!(traded_since(
            india,
            ms("2026-11-19T09:58:00Z"),
            ms("2026-11-19T12:00:00Z")
        ));
        assert!(!traded_since(
            india,
            ms("2026-11-19T10:02:00Z"),
            ms("2026-11-19T20:00:00Z")
        ));
        assert!(trading(Market::Crypto, ms("2026-11-21T10:00:00Z")));
    }

    #[test]
    fn a_sectors_change_is_its_total_caps() {
        let m = |cap: f64, ch: f64| Member {
            symbol: opentern_core::Symbol::bare("X"),
            name: String::new(),
            sector: "S".into(),
            industry: String::new(),
            cap,
            price: 1.0,
            change: [ch; opentern_data::overview::PERIODS],
            closes: Vec::new(),
            history: Default::default(),
            key: String::new(),
            ext: None,
        };
        // Worth 100 and 100 a year ago; 200 and 100 now: the sector is up
        // 50% (not 66.7%, today's caps as weights).
        let (a, b) = (m(200.0, 100.0), m(100.0, 0.0));
        let ch = weighted(&[(&a, 200.0), (&b, 100.0)], Period::Year, Sizing::MarketCap);
        assert!((ch - 50.0).abs() < 1e-9, "{ch}");
        let eq = weighted(&[(&a, 1.0), (&b, 1.0)], Period::Year, Sizing::Equal);
        assert!((eq - 50.0).abs() < 1e-9);
    }

    #[test]
    fn small_sectors_move_below_the_map() {
        // Sectors that fit: the map is the view, laid out as ever.
        let even = [5.0, 4.0, 3.0, 2.0];
        let (rects, h) = plan(&even, 1000.0, 600.0);
        assert_eq!(h, 600.0);
        let view = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0));
        assert_eq!(rects, crate::indices::squarify(&even, view));
        // Tiny ones go to a strip below, and every sector has room for
        // its name.
        let mut w = vec![400.0, 300.0, 200.0, 100.0];
        w.extend([0.3, 0.2, 0.2, 0.1]);
        let (rects, h) = plan(&w, 1000.0, 600.0);
        assert!(h > 600.0);
        assert_eq!(rects.len(), w.len());
        for r in &rects[..4] {
            assert!(r.bottom() <= 600.5);
        }
        for r in &rects {
            assert!(
                r.width() - 3.0 >= SECTOR_MIN_W && r.height() - 3.0 >= SECTOR_MIN_H,
                "{r:?}"
            );
        }
        for r in &rects[4..] {
            assert!(r.top() >= 599.5 && r.bottom() <= h + 0.5);
        }
    }
}
