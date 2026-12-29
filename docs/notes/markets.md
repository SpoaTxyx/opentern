# Notes: market overview, custom indices, Seasonality

Moved out of `AGENTS.md` (Nov 2026) to keep the briefing short. Keep it current: update it in the same commit as the code.

## Market overview (0.2.7, Nov 2026)
- **Top-bar button** (`ph::PRESENTATION_CHART`, left of the grid button; `Alt M`;
  `Arrangement::overview`, saved). Open, it takes the chart area *and* the
  bottom panel's place (no drawing toolbar, range bar or bottom panel); the
  side panel and rail stay. Settings still wins over it. The chart controls
  in the top bar are disabled meanwhile; symbol search stays, and
  `open_symbol_synced` (any symbol pick: search, watchlist, a tile) closes it.
- **Data** (`opentern_data::overview`, `Request::Overview` → `Event::Overview`,
  one thread per request): US = S&P 500 (bundled `assets/overview/sp500.csv`
  with an Exchange column, refreshed weekly from the PDDL dataset on jsDelivr;
  the live file has no exchange, so it comes from the bundled one or the
  screener), India = NIFTY 500 (bundled NSE file, refreshed weekly). Prices,
  1D and history: Yahoo spark (20 a request, 4 threads, range 2y so 1Y
  always reaches back). **1D is from the previous session's close, like
  the watchlist.** **Spark's `fulldayPrice`/`fulldayChangePercent` include
  pre-market and after-hours trades** (checked 12 Nov 2026 against the
  1-minute pre-market bars; that's why it once read NVDA +3.91% for a
  181.60 → 186.64 day). US tiles use the daily bars' last close (the
  regular session; before the open the latest bar is yesterday's, and
  mixing the two gave NVDA −6.18% for a +2.87% day); the extended price
  goes in `Member::ext` (`yahoo::Ext`, only while
  `calendar::us_extended` says pre-market or after hours) for the hover
  card and the header's ☀/☾ chip. For
  Indian stocks it *is* used: it matched NSE's own figures for all NIFTY 50
  stocks and counts sessions Yahoo's bars skip (see "Special sessions"). **Caps:
  US from Yahoo's `largest_market_cap` predefined screener** (no crumb; ~10
  pages reach every member but about 9 small ones, which go to batch quotes);
  **India from v7 batch quotes** (needs the crumb session fundamentals use).
  Caps are kept as share counts in `<cache>/overview/shares-*.json` (refreshed
  daily), so caps follow the price when Yahoo refuses later. Under half with
  caps → `Sizing::Equal` (the legend's tooltip says so); the rest get the
  smallest known cap. Crypto: Binance's 24h tickers, USDT pairs with
  volume (filtered: stablecoins, wrapped/staked, leveraged UP/DOWN;
  `excluded`), the 150 most traded, sized by 24h volume (`Sizing::Volume`;
  no market-cap source); categories from the `CATEGORIES` table, else
  "Other". Every period comes from Binance like the charts: 1D from the
  UTC day's open (`ticker/tradingDay`, 100 a request; the watchlist's daily
  change), the rest from daily klines (kept an hour) to the live price.
- **Yahoo's crumb endpoint answered 429 for a while on 8 Nov 2026** (then
  worked again). Don't try to get around a limit; the design above keeps
  working without the crumb for US and with kept share counts for India.
- Periods (`changes`): 1W = close at or before 7 days ago, 1M/3M/1Y by
  calendar months, YTD vs the last close of the previous year (UTC); too
  little history = NaN (grey tile). Colour scale per period (±3% 1D … ±30%).
- UI (`app/src/overview.rs`): sectors squarified by total size, then members
  (reuses `indices::squarify`); `plan` keeps the map filling the view as
  before; sectors too small there for their name (the maintainer: don't
  change the layout) move to a strip below it, scrolled to (floating
  scrollbar; no ScrollArea when all fit); sector titles zoom (`Overview::sector`), Esc
  unzooms then closes; tile labels by size (logo + ticker + %, ticker + %,
  one line for wide-short, logo only); hover card on the Tooltip layer;
  refresh every 3 min while open, 30 s after a failure; in between,
  while the market trades (US incl. extended hours, crypto always),
  `Request::OverviewPrices` every 30 s (`overview::prices`: 5-day spark
  for stocks, Binance trading-day tickers for coins, keyed by
  `Member::key`; `Board::reprice` keeps each period's base). A coin gets
  a key only if Binance answered for its pair (one unknown pair fails a
  whole batch). `Overview::drawn`
  records tile/sector/button rects for tests. Market and period saved under
  settings key `overview`. The legend's tooltip names the source. Stills: `overview[:market[:period[:sector]]]`,
  `overview-hover:<ticker>`.
- **Large numbers** (Settings → General): per market, millions/billions or
  lakhs/crores (`format::Numbers`, settings key `number_style`, a global
  read by `format::big`/`compact_for`; Indian stocks default to crores).
  Used for overview caps and every volume (legend, data window, measure,
  screener, volume scales). Not in Export and import (no preferences item).
- Agent tool `market_overview` (open/close/get; `claude/markets.rs`,
  `Wait::Overview`). Tests: `drive::tests::market_overview_…`,
  `control::drive_tests::the_agent_reads_and_opens_the_market_overview`,
  data unit tests, and `live::overview_boards` (ignored, real services).

## Research's pages: Summary, World, Sectors (29 Dec 2026)
- `research::Page::ALL` is the second row's order (`shell.rs` reads it).
  Research opens on `Page::Front`; the page isn't saved. Esc goes back a
  step (`research_escape`: sector, all charts, Summary, out).
- `front.rs` draws three pages. **Summary:** tiles, then cards laid out by
  `rows_of` (`CARDS`, `CARDS_TWO` on two columns, one on a narrow window).
  Charts on it are `analysis::on_card` in preview; a card's arrow opens the
  page it sums up. **World:** `data/src/world.rs`'s `LIST` as a table or as
  the overview's charts. **Sectors:** a market's sectors or stocks, every
  period at once; columns drop by `Col::room` as the page narrows.
- What a page shows about a market is a `Digest`, rebuilt only when the
  board or period changes. "Pushed it up most" is points: a member's
  change by its share of the market at the period's start.
- Yields move in basis points (`Row::points`), never percent.
- **1D:** Yahoo leaves the session's own bar empty for hours after the
  close, so `overview::changes` measures from the close before the last
  bar's day, empty or not (it used to span two sessions: DAX +1.98% for
  +0.57%). World and the watchlist's futures use Yahoo's own day change:
  futures' bars skip sessions and change contract (NG=F −20% on its roll,
  −0.9% within the contract). Longer periods of a future still span rolls.
- Sector names stay English in the data (they're keys); draw them with
  `tr`. `front::SECTORS` lists them for the catalogs.
- The side menu (`home.rs`) is open or hidden whole, saved as `side_menu`;
  `side_menu_toggle` is at the left of the second row.
- Stills: `research:front|world|table|stocks[:<market>][:<period>][:<kind>]`,
  `side-menu`.

## Spain and Europe (29 Dec 2026)
- `Market::Spain` and `Market::Europe` read lists kept by hand
  (`crates/data/assets/overview/spain.csv`, `europe.csv`), as no free source
  we may ship gives an index's members with sectors. Names, sectors (GICS'
  eleven, ours to assign) and what each does are typed; **don't paste an
  index provider's file there**. Spain: Madrid's companies from about
  €400M; foreign ones with their main market elsewhere are out. Europe: the
  150 largest by cap, one line per company (Roche's is `ROP.SW`). Review
  them now and then: a ticker Yahoo drops just goes missing from the map.
- Symbols are Yahoo's (`YAHOO:SAN.MC`), so a click opens the chart;
  `overview::short` drops the ending on tiles (not `SAN.PA`, which would
  read like Santander).
- **Caps are in euros** (`europe_caps`): Yahoo's quotes ÷ its EUR rate, kept
  as euros of cap per unit of price in `shares-*.json`, so a rate is up to a
  day old. London's prices are pence (`GBp`) but its caps pounds, and a few
  London stocks trade in dollars. Yahoo gives no cap for some (FCC, Assa
  Abloy): theirs is the shares in the last accounts × the price.
- 1D is from the bars, like the US. Yahoo's own change matched it for 224 of
  225 (29 Dec 2026); it differs on ex-dividend days, which Yahoo adjusts for.
- Hours: `Venue::Madrid`, and `Venue::Frankfurt` for Europe.

## What has changed (29 Dec 2026)
- `changes.rs` works out the Summary's card from what the page has already
  loaded; `front::draw_changes` draws it (a column with nothing to say gives
  its room to the others).
- **Unusual moves:** the world board and the picked market's stocks, their
  day against their median day over 120
  sessions (3 times or more), plus 52-week records. A median, so a crash or
  a future's roll doesn't stretch it.
- **New data:** the database can't tell when a reading was published (most
  sources give no date, and `fetched_at` moves on every download), so the
  workspace keeps the newest date seen of each series (`research_seen`). A
  newer one is news for three days, the biggest move for the series
  (`Reading::usual`) first; the first one seen never is, so a new
  install starts with none. Daily series are left out.
- **At an extreme:** `board::Reading::percentile` from 97 or to 3. Amounts
  and indices shown as a level are left out: they only grow.

## Charts for markets and indices (Dec 2026)
- `analysis.rs`: one module draws every chart from a `Set` (items biggest
  first, an optional `bench` the items belong to, `parts` when they add up
  to it). Callers build and cache the set on their own version, keep a
  `ChartState` (Valuation's measure, Performance lines toggled in its
  legend) and get a clicked item's key back. Charts: Performance (lines
  rebased at the period's base close; bench dashed; legend toggles, the
  bench and the 8 biggest on by default; hover readout; click a line to
  open it), Leaders and laggards (bars slide to their new rank; the
  bench's change dashed), Returns by period (the period buttons pick the
  sort column), Rotation (RRG from weekly closes: RS = 100·item/bench,
  RS-Ratio = 100·RS/SMA10, RS-Momentum = 100·Ratio/SMA5, six-week tails;
  bench = the items' average in Compare; names skip where they'd
  overlap), Correlation (daily changes over the period, the 20 biggest),
  Valuation (any non-return `Metric`, axes kept to the middle 90%,
  medians dashed) and Contribution (each one's change × its weight at the
  period's start; past 17, the 8 biggest each way plus "N others").
  Performance needs 1W and Correlation 1M: shorter periods are dimmed in
  `analysis::periods`. Every chart eases in; tooltips on the picker's rows
  say what each one shows.
- **Market overview:** the market is a dropdown; the treemap button (the
  heatmap) and the chart picker sit before the periods; the chart is saved
  in the `overview` setting (`chart`). By sector, or a zoomed sector's
  stocks (`market_set`: sectors and the market are `analysis::basket`s of
  their members' lines, each day weighted by what each member was worth the
  day before, so with caps it's the total cap's move). `Member::history`
  keeps ~13 months of daily closes (`Arc`, as boards are cloned per frame).
  No Valuation (no fundamentals for 500 stocks). The top-bar button is
  `ph::PRESENTATION_CHART` now.
- **Indices:** `View::Chart(Chart)` beside Table and Map; the header has a
  Table button and the picker (Map is a choice in it). The index page
  compares members (bench = the index); Compare compares indices (no
  Contribution). Charts hide the KPI tiles to give the chart the height.
  Sets cached on `Indices::version` (`index_set`, `compare_set`).
- **Measured as the heatmap measures:** every line is (Unix seconds,
  value), and a period's base is the last close at or before now minus
  the period, to the second (`analysis::base_time`, as
  `overview::changes`): a US bar stamped at the 14:30 UTC open is still
  "after" a month ago at 11:45 UTC, so by-day bases were a day off (MMM
  read −1.54% for +7.86%). Sector and market lines are per period
  (`Item::lines`), built from the members `weighted` counts for it; a
  member without a close on a day counts as unchanged (so a basket is the
  holdings' worth exactly); `with_now` doesn't add the last close again
  as a new day before the open; Contribution uses `Item::start` (what
  the counted members were worth at the start). Checked live 4 Dec 2026
  (`overview::tests::live_market_charts_add_up`, ignored): every stock's
  line, every sector's and the market's equal the heatmap's numbers for
  every period (one NSE 1D differs: Yahoo's own day change, see Special
  sessions); the US board's market moved −1.69% 1M / +7.61% YTD against
  the S&P 500's −2.15% / +8.19%, NIFTY 500's +4.44% / +0.50% against
  +5.70% / +0.82% (full cap at price, the indices float).
- **All:** a scrolling page of cards: Performance across the top, the
  rest in rows that share the width (up to 3 a row, at least 360 px each),
  cards 280–380 px tall (two rows to a screen when there's room) so every
  chart is whole and readable. While cards draw, `preview` is on: a short
  legend (the lines drawn, as many as fit), Ranking and Returns keep the
  top and bottom that fit, Correlation the 10 biggest, Contribution 5 a
  side, Rotation and Valuation fewer names, no pickers; hover cards stay;
  a click on a card opens its chart (`Out::Chart`). A card notes the
  period it shows when not the one picked (Rotation: Weekly). Still
  `analysis-scroll:<px>` starts it scrolled.
- **Readability for many items:** Rotation draws tails for the 12 biggest
  (6 on a card) and a dot for the rest; each axis reaches just past the
  farthest head (tails held at the edge); names try four spots around a
  dot, clear of other names, dots and the corners' names. Valuation's
  bubbles shrink with crowding and its names do the same dance. Correlation
  is green (together) to red (opposite), not the accent.
- **Index charts measure as the Indices table does** (`Set::from_last`:
  back from each line's latest close, `price_measures`), the overview's as
  its heatmap does (from now). Contribution's total is the bench's own
  move; a gap the members don't explain (a rebalance in the period) is its
  own grey "Rebalances" bar. Checked live (`control::drive_tests::
  live_index_charts_match_the_table`, ignored): every member's and index's
  1D/1M/3M/6M/1Y equals the table's to 1e-6, in Compare too; Contribution
  adds up exactly for unrebalanced indices.
- Compare and the index page share `Indices::view`; Compare shows the
  table while Contribution is picked (`App::compare_view`), without
  changing it. The period buttons (`analysis::periods`) put the picked one
  on `accent_soft`, everywhere periods show (overview, Indices map,
  charts). Hovering a hidden name in Performance's legend draws its line.
- Still: `analysis:<all|performance|ranking|returns|rotation|correlation|valuation|contribution|map>`
  sets every picker. Test: `control::drive_tests::every_chart_draws_hovers_and_clicks`.

## Seasonality, custom indices, agent accounts (30 Oct 2026, for 0.2.3)
- **Seasonality** bottom tab (`seasonal.rs`): the active chart's monthly
  returns (`opentern_series::profile::monthly_returns`: month close vs the
  month before's, the first month from its open; Year vs last year's
  close), newest year first, a two-handled year slider (middle grip drags
  the window; default the last 6 years), "Rises and falls" per column
  under an Average row. Columns never get narrower than their numbers
  (fewer decimals first, then a sideways scroll). Chart view (toggle top
  left, as TradingView's): a line per year from daily bars
  (`profile::seasonality`, fetched only once the view opens), dashed
  average, tags on the right pushed apart, hover line + readout. Monthly
  bars via `Request::Fetch` 1M, seqs from `seasonal::SEQ_BASE` (1 << 45);
  monthly and daily replies are told apart by their own seqs. Fonts lack
  ▲/▼: the triangles are drawn. Still: `season-chart`.
- **Custom indices** (`indices.rs`, bottom tab "Indices"; **v2, still to
  iterate with the maintainer before release**). Method = NSE's except
  caps (module doc): free-float market cap (Yahoo `floatShares`; all
  shares when a stock has no float figure; also full cap or equal), base
  1000 on the first common day, **segments**: weights hold from a time on,
  and a rebalance (1 April / 1 October when the app sees the date pass, any
  member or weighting edit, or "Rebalance now") starts a new segment
  scaled so the level at the close before is kept (the divisor). Each
  segment keeps the closes it was set at (`anchors`) and rescales its
  units when a split shows up as a changed past price. The hub charts
  segments (`expr::set_customs(id → [(from, formula)])`,
  `ExprProvider::from_segments`; live bars stream the current segment's
  legs only); custom ids are never cached. Old saves (one set of
  `units`) migrate to a first segment. Not done: caps (the maintainer
  left them out), NSE's IWF banding, historical float (past segments use
  the float known when they were made).
- Board: tiles for the index's own numbers (one row when names fit, else
  7 or 5 a row), then a table (logos, weight with a mini bar, price, 1D,
  metrics under group bands with rules between groups; numbers coloured
  by score, no cell boxes; P/E and EV/EBITDA rank lower-better,
  loss-makers worst) or a treemap. **Compare** (top of the list once
  there are two indices): every index's own numbers side by side, table
  or map (tiles by members' total market cap). Index P/E = Σcap/Σearnings,
  EV/EBITDA = ΣEV/ΣEBITDA, margins revenue-weighted. `clean`: Yahoo's 0
  for missing margins (banks) and EV/EBITDA outside (0, 200], |P/E| > 1000
  become "—". Members' data: daily bars (1500, seqs from 1 << 46) and
  `Request::Fundamentals` (Yahoo `quoteSummary` + cookie/crumb, one at a
  time; demo makes numbers up). Settings key `custom_indices`. Stills:
  `index-map`, `index-edit`, `index-chart`, `index-compare`.
- A maximized bottom panel takes the chart's and range bar's place. Settings
  hides it while open (`covered` in `shell.rs`, as the overview does; the
  layout isn't touched, so closing Settings brings it back).
- **Map of every index** (0.2.12): the treemap button beside + in the
  Indices list (`Indices::map`) shows all indices on the market
  overview's heatmap (`App::heat_map_scrolled` with a `MapSpec`: the
  overview passes its own state, the indices theirs). An index = a
  sector, sized by `Board::total_cap` (equal when one is missing),
  members by weight; the sector label shows the index's own change
  (`MapSpec::sector_change`, from `index_series`), hover cards show the
  weight. `Indices::map_board` builds it, cached on `version`. Period and
  zoom aren't saved. Still: `index-overview`.
- **Narrow panes:** the Indices tab lays out with fixed rects (header
  child, body child). A `horizontal` header wider than the pane grows
  the ui's rect, and everything after it is laid out past the panel's
  edge (that's what overlapped when the window was tiled below its
  1000 px minimum).
- Indices list: a search square beside Compare (`Indices::search`, filters
  cards by name or ticker; Esc closes); the map button is a toggle (Compare
  isn't cleared under it). Watchlists: a search button in the header
  (`watchlist_search`, temp state `("watchlist","search")`) lists matching
  lists by name in place of the circles and rows.
- **Custom indices, still open:** colour against the index's value
  instead of by rank (kept rank for now); caps if ever wanted.
- Formula lexer accepts `&` in tickers (`NSE:M&M`).

## Research pages (Dec 2026)

`crates/app/src/research/`: `mod.rs` (the pages, what the background read
brings), `specs.rs` (which series each macro board shows, and how),
`macro_page.rs`, `curve_page.rs`, `company_page.rs`, `recession.rs`. Stills:
`macro[:us|euro|spain|world|crypto]`, `curve`, `company[:quarters]`.

- **Pages never query while drawing.** `research_poll` reads `history.db` on
  its own thread every few seconds, and only when `History::stamp` moved.
- A row is a `board::Reading` (`data/src/board.rs`): value, change, the
  year's change, percentile over ten years (half of the ties count below, so
  a flag that's nearly always 0 isn't a record) and `late` when the source
  has gone quiet for its frequency. `View::Yoy` rows open the `.YOY` chart.
- Curves come from `data/src/curves.rs`: a past curve is each tenor's last
  value on or before that day, within a few days, or nothing.
- **Company accounts** (`data/src/company.rs`, download in `sec.rs`): SEC
  `companyfacts`, kept a day in `<data dir>/sec/`. Periods go by their start
  and end dates, never by `fy`/`fp` (those are the filing's, not the
  figure's); the latest filing wins; the fourth quarter is the year less the
  other three, and the page says so. US GAAP first, then IFRS.
- **The SEC answers 403 without a contact email in the User-Agent.** The
  company page asks for one (`sec-contact`); never put one in the code.
- **Spanish companies** (`data/src/cnmv.rs`) come from the CNMV's half-yearly
  XBRL reports, one code per line of the form (labels in
  `http://www.cnmv.es/xbrl/ipp/<ge|en|se>/2019-01-01/…-label.xml`): `I1` the
  group, `I0` the parent, `I8`/`I7` cash flows by the direct method. Their
  tickers are Yahoo's (`ITX.MC`), since SAN and TEF are also New York's. A
  first visit reads ten reports (two pages each), later ones only what's new.
  `companies()` is a table made from the 2026 filers: add a new listing with
  its tax number, checked on the CNMV's page. The annual report's ESEF package
  has the same figures in files of 40 MB or more.
- Recessions: `FRED:USREC` months joined into spans, passed to every chart
  through egui's temp data; `ChartStyle::recessions` turns them off.
- **Calendar** (`calendar_page.rs`, still `research-calendar`): `FOLLOWED`
  maps FRED's exact release names to series on the macro boards; the
  official schedules (`macro_events`) give the hour and replace FRED's row
  of the same day. Only a release's latest past date is listed, since a
  series' newest reading belongs to that one, and its figure shows only
  once the series was downloaded after it came out. `Reading::usual` is the
  middle of five years' absolute changes. No forecasts: no free source.
- **Compare** (`compare.rs`, still `compare`; data in `data/src/frames.rs`):
  the SEC's `frames` gives one tag for every filer, so ~40 requests bring
  everyone's newest year; kept a week in `<data dir>/sec/all.json`. A
  company's year is taken whole (never last year's figure in this year's
  gap); balances are the newest quarter's. Dollars and US GAAP only. Sector
  and market cap come from the S&P 500 board, so others have no price
  ratios. Its SEC list is its own (`Compare::list`), apart from the page's.
- **Portfolio** (`portfolio.rs`, stills `portfolio[:trades]`; sums in
  `engine/src/holdings.rs`): only trades are kept (settings key
  `portfolio`; not in Export and import yet), everything else is worked out
  from daily closes and `FX:` rates. FIFO; the return is time-weighted, with
  a day's purchases at its start and its sales at its end. `Fetch` bars are
  split-adjusted and trades aren't: a price far from that day's close gets a
  warning. London's `GBp` is a hundredth of a pound (`money`). A symbol
  without prices is left out and named. Never send amounts anywhere.
- **Crypto options** (`options_page.rs`, still `crypto-options`; figures in
  `data/src/options.rs`): one Deribit request per coin, asked again each
  minute only while the page is open, never stored (personal use only).
  Coin-settled contracts alone (`currency=BTC|ETH`); the USDC ones aren't
  in. Skew is the 25-delta put less the call, on the future's price with no
  interest. Volatility at a term is interpolated by variance.
- **Executives and filings** (`filings_page.rs`, still `filings`; reading in
  `data/src/filings.rs`): the company page's second view, US companies
  only. One request lists the filings, each Form 4 is one more, at most 80
  and a year back; read ones are kept in `<data dir>/sec/filings/`. Only
  codes P and S; 4/A left out. When 80 or the list itself cuts it short,
  `since` says from when it counts, and `unread` how many failed. Never run
  against the SEC (it refuses the build machine).
- **My panels** (`panel_page.rs`, the last tab of Macro, still
  `panel[:<template>]`): named lists of up to 24 symbols as cards over one
  period, kept in the store (`panels`). Series come through `relate_want`.
  Card names are `relate_page::name`: a board row shown by its change has
  the plain name for the series itself (`BLS:CPI` is "CPI", `BLS:CPI.YOY`
  "CPI, yearly"). A series with a point only when it changes (`ECB:DFR`) is
  drawn as steps up to today.
- **What came next** (`after_page.rs`, the Relate page's second way, still
  `after[:<example>]`; sums in `engine/src/after.rs`): the days a series
  falls or rises so much within a time, or crosses a level, and what a
  market did 1 week to 1 year after. An event is the day it starts to hold,
  30 days or more after the last one. Slow series count from about when
  they're published (`after::delay`), not from the period's date, or the
  study would know the future. "By luck": the same events shifted together
  round the market's history, so close events stay close; under 5% with 5
  times or more is `Term::clear`. Shares the series with Relate
  (`relate_want`).
- **Relationships** (`Page::Relate`; `relate_page.rs`, still `relate[:<A>+<B>]`; sums in
  `engine/src/relate.rs`): any two symbols through `Request::Fetch` on
  days, put on months or weeks. Changes are compared, never levels; rates
  (`is_rate`) by points and the rest by share. A lag counts as clear only
  past the 5 % margin for all 49 (or 53) lags together, widened by each
  series' own echo (Bartlett). Nothing clear: it shows them as they are.
  Months are the ones the figures are about, not when they came out.
- For screenshots without network: `cargo run -p opentern-data --example
  seed_history -- <new file>` fills a database with invented numbers, and
  `OPENTERN_DATA_DIR` points the app at its folder.

## Vehicles (29 Dec 2026)

Markets → Vehicles (`crates/app/src/vehicles/`), a page of its own like Real
estate (`App::own_page_open`). No free source of auction prices may be stored,
so nothing is downloaded.

- `cost.rs`: the sum for bringing a car to Spain, pure and tested. The rules
  were read at their official texts on `cost::CHECKED`; the header lists them.
  To review each January: the Finance Ministry's order of values (`VALUES`,
  `LEFT`: the one in use is for 2026) and the regions' registration rates. The
  0 % for US-made cars ends on 31 Dec 2029.
- New for VAT is either under six months *or* up to 6,000 km: an old car with
  few kilometres counts as new.
- `sales.rs`: the user's own log, JSON in the workspace (`vehicle_sales`).
  Asking prices never enter a median. Foreign prices are kept in euros at the
  ECB's rate of that day (`ECB:EUR…` in `history.db`, at most ten days old);
  without one the sale can't be added.
- Stills: `vehicles`, `vehicles:1` (the log), `vehicles:2` (adding a sale).
