//! The data-source catalogue the app shows in Settings → Data
//! providers: every source that can feed the terminal, what it
//! gives (live, delayed, scheduled releases, history), which
//! markets, what it costs, its limits, its licence (local
//! storage, attribution, redistribution), whether it needs a key
//! and whether this build implements it. Sources are tagged by
//! category (Macro / TradFi / Crypto, more than one when they
//! straddle) and cost class (free / paid with a usable free
//! plan / paid) so the catalogue can be filtered both ways.
//! The connection state shown beside each one is derived from
//! local reality — a key in the keychain, the last check, the
//! last successful sync — never a manual tick, and a catalogued
//! source without an adapter is never shown as connected. See
//! `docs/alternativas-y-datos.md` for the map. Prices and limits
//! were checked against the providers' public pages on
//! 2026-12-22; where a figure could not be confirmed it says so
//! in the row itself.

use crate::provider::{self, Result, Shared};

/// Which block of the terminal a source feeds (its shelf in the
/// catalogue).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Crypto,
    StocksForex,
    MacroUs,
    Europe,
    Fundamentals,
    Calendar,
    Breadth,
}

impl Block {
    pub fn label(self) -> &'static str {
        match self {
            Block::Crypto => "Crypto",
            Block::StocksForex => "Stocks and forex",
            Block::MacroUs => "US macro and cycle",
            Block::Europe => "Europe macro",
            Block::Fundamentals => "Fundamentals",
            Block::Calendar => "Economic calendar",
            Block::Breadth => "Market breadth",
        }
    }
}

/// The top-level category a provider belongs to. A source can
/// carry several (the INE is macro and feeds TradFi analysis);
/// the first is its main one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Macro,
    TradFi,
    Crypto,
}

impl Category {
    pub const ALL: [Category; 3] = [Category::Macro, Category::TradFi, Category::Crypto];

    pub fn label(self) -> &'static str {
        match self {
            Category::Macro => "Macro",
            Category::TradFi => "TradFi",
            Category::Crypto => "Crypto",
        }
    }
}

/// What using the API costs, honestly: usable at zero cost, a
/// paid provider whose free plan is genuinely usable, or paid
/// with no usable free API (a view-only web account does not
/// count as a free plan).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostClass {
    Free,
    PaidWithFree,
    Paid,
}

impl CostClass {
    pub const ALL: [CostClass; 3] = [CostClass::Free, CostClass::PaidWithFree, CostClass::Paid];

    pub fn label(self) -> &'static str {
        match self {
            CostClass::Free => "Free",
            CostClass::PaidWithFree => "Paid, with a free plan",
            CostClass::Paid => "Paid",
        }
    }
}

/// How fresh a source's data is, in plain words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    RealTime,
    Delayed,
    Scheduled,
    Historical,
}

impl Timing {
    pub fn label(self) -> &'static str {
        match self {
            Timing::RealTime => "real time",
            Timing::Delayed => "delayed",
            Timing::Scheduled => "official releases",
            Timing::Historical => "historical",
        }
    }
}

/// One connectable (or planned) source.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    /// Stable id, also the sync-log key where it syncs.
    pub id: &'static str,
    pub name: &'static str,
    pub block: Block,
    /// Category tags, main one first.
    pub categories: &'static [Category],
    pub cost_class: CostClass,
    /// What it gives, in one line.
    pub gives: &'static str,
    pub markets: &'static str,
    pub timing: Timing,
    pub cost: &'static str,
    pub limits: &'static str,
    /// Licence in plain words: local storage, attribution,
    /// redistribution, and the traps worth knowing.
    pub licence: &'static str,
    /// Needs the user's own key/account/gateway.
    pub needs_key: bool,
    /// Wired into this build (false: catalogued, not yet usable).
    pub implemented: bool,
}

#[allow(clippy::too_many_arguments)]
const fn src(
    id: &'static str,
    name: &'static str,
    block: Block,
    categories: &'static [Category],
    cost_class: CostClass,
    gives: &'static str,
    markets: &'static str,
    timing: Timing,
    cost: &'static str,
    limits: &'static str,
    licence: &'static str,
    needs_key: bool,
    implemented: bool,
) -> Source {
    Source {
        id,
        name,
        block,
        categories,
        cost_class,
        gives,
        markets,
        timing,
        cost,
        limits,
        licence,
        needs_key,
        implemented,
    }
}

pub const CATALOG: &[Source] = &[
    src(
        "binance",
        "Binance",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Spot and perpetual prices, history, order book, open interest; BTCUSDT 15m history stored locally (USDT, personal use)",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "Public rate limits by IP; history sync asks at most 2/second",
        "Personal/local use; no redistribution of the feed",
        false,
        true,
    ),
    src(
        "bybit",
        "Bybit",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Spot and perpetual prices and history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "Public rate limits by IP",
        "Personal/local use; no redistribution of the feed",
        false,
        true,
    ),
    src(
        "okx",
        "OKX",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Spot and perpetual prices, history, open interest",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "Public rate limits by IP",
        "Personal/local use; no redistribution of the feed",
        false,
        true,
    ),
    src(
        "coinbase",
        "Coinbase",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Spot prices and history; BTC-USD 15m history stored locally (USD, personal use)",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "10 requests/second public; history sync asks at most 2/second",
        "Market Data Terms: personal/research use, no redistribution or benchmarks",
        false,
        true,
    ),
    src(
        "kraken",
        "Kraken",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Spot prices and recent history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "About 1 request/second public",
        "Personal/local use; no redistribution of the feed",
        false,
        true,
    ),
    src(
        "bitfinex",
        "Bitfinex",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Spot prices and history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "30 candle requests/minute",
        "Personal/local use; no redistribution of the feed",
        false,
        true,
    ),
    src(
        "gemini",
        "Gemini",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Spot prices and history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "120 requests/minute public",
        "Personal/local use; no redistribution of the feed",
        false,
        true,
    ),
    src(
        "hyperliquid",
        "Hyperliquid",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Perpetual prices, history, open interest",
        "Crypto perpetuals",
        Timing::RealTime,
        "Free, no account",
        "1,200 weight/minute",
        "Personal/local use; no redistribution of the feed",
        false,
        true,
    ),
    src(
        "coingecko",
        "CoinGecko",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Market cap, dominance, rankings across coins (breadth)",
        "Crypto aggregate",
        Timing::Delayed,
        "Free Demo key; paid plans above",
        "100 calls/minute, 10,000/month, 365 days of history",
        "Demo: non-commercial, attribution required; no redistribution",
        true,
        false,
    ),
    src(
        "dexscreener",
        "DexScreener",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Live DEX pair search: price, liquidity, 24 h volume, market cap/FDV; shown live, never stored",
        "Crypto DEX tokens, many chains",
        Timing::RealTime,
        "Free, no account",
        "300 requests/minute pairs/search/tokens, 60/minute profiles; no candles or trade history",
        "API terms: personal use, no reselling or third-party access, no competing product; storage not granted, so live only",
        false,
        true,
    ),
    src(
        "defillama",
        "DeFiLlama",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Daily DeFi TVL, stablecoins by token and chain, and protocol/chain fees, revenue and holders revenue stored locally (LLAMA:); aggregates derived locally",
        "Crypto DeFi, many chains and protocols",
        Timing::Delayed,
        "Free public API, no key; Pro API paid",
        "No numeric free limit published; spaced sync, original series at most twice a day, fees/stablecoin-by-chain at most once a day, stops on 429",
        "Personal non-commercial use with attribution; local personal storage only, no export or redistribution",
        false,
        true,
    ),
    src(
        "coinmetrics",
        "Coin Metrics (Community)",
        Block::Crypto,
        &[Category::Crypto, Category::TradFi],
        CostClass::PaidWithFree,
        "Daily on-chain series stored locally: MVRV, realized price and NUPL (derived), active addresses, exchange flows and supply, price and market cap (BTC/ETH)",
        "Bitcoin and Ethereum",
        Timing::Historical,
        "Free Community API, no key; Pro by sales",
        "Daily data, 10 requests per 6 seconds per IP; sync asks once per asset, at most twice a day",
        "CC BY-NC 4.0 community data: attribution, non-commercial, local personal storage; no export or redistribution",
        false,
        true,
    ),
    src(
        "bgeometrics",
        "BGeometrics (bitcoin-data.com)",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Bitcoin on-chain cycle indicators stored locally: MVRV and Z-score, NUPL, realized price, SOPR and STH/LTH splits, supply in profit, Puell multiple, hash rate",
        "Bitcoin",
        Timing::Historical,
        "Free key (registration, no card); paid plans for more history and quota",
        "Free: 10 requests/hour, 15/day, last 4 years, most series without the recent 7 days; sync asks at most 12 a day, once per series",
        "Personal free use: local storage without a time limit; no sharing, selling or redistribution, no export",
        true,
        true,
    ),
    src(
        "coinmarketcap",
        "CoinMarketCap",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Listings, quotes, market cap, rankings, exchange and DEX data (queued, not wired: price/market cap already covered)",
        "Crypto aggregate",
        Timing::Delayed,
        "Free Basic key (15,000 credits/month); paid plans from $29/month",
        "15,000 credits/month, 50 requests/minute, 60-second updates on Basic; checked 2026-12-28 and left in the queue",
        "Basic: use in one product, no redistributing as a standalone service; local SQLite retention is amber (temporary/necessary storage only), so no permanent local archive until that is clear",
        true,
        false,
    ),
    src(
        "cryptoquant",
        "CryptoQuant",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Daily derivatives/market series stored locally (CQ:): BTC/ETH funding, open interest, liquidations, taker ratio, Coinbase premium, BTC fund holdings; no on-chain on Basic",
        "Bitcoin and Ethereum",
        Timing::Historical,
        "Free Basic key; on-chain API from Professional about $99/month",
        "Basic: 10,000 credits/month, 10 requests/minute, daily, about 30 days lookback, market/derivatives only; sync asks 10 grouped calls at most once a day, credits per call not published; checked 2026-12-28",
        "CC BY-NC 4.0 internal non-commercial with attribution; local personal storage, no export or redistribution of raw data",
        true,
        true,
    ),
    src(
        "dune",
        "Dune",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "SQL over decoded blockchain data, community dashboards and queries",
        "100+ chains (EVM, Solana, Bitcoin)",
        Timing::Historical,
        "View-only account with 0 API credits; API on paid plans (from about $65-75/month)",
        "View-only account: 0 credits/API; paid credits by compute and export size; checked 2026-12-28",
        "Paid plan terms; no zero-cost API to store from, so not wired",
        true,
        false,
    ),
    src(
        "coinglass",
        "CoinGlass",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Derivatives: open interest, funding, liquidations and heatmaps, ETF flows",
        "Crypto derivatives, many venues",
        Timing::Delayed,
        "API from $35/month; no zero-cost API plan",
        "Hobbyist 30 requests/minute, personal use; heatmaps on higher plans; checked 2026-12-28",
        "Attribution required; no reselling/redistributing, no bulk storage for independent databases; paid, so not wired",
        true,
        false,
    ),
    src(
        "arkham",
        "Arkham",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Entity labels, wallet intelligence, flows and alerts",
        "Bitcoin, EVM chains, Solana and more",
        Timing::Delayed,
        "No zero-cost API: trial only, temporary and by approval; Intel API paid, business terms",
        "Trial credits expire and need approval; credits per call or per row; checked 2026-12-28 (the name 'Arcam' is unconfirmed)",
        "Business/paid licence; entity labels are proprietary; not a zero-cost personal source, so not wired",
        true,
        false,
    ),
    src(
        "glassnode",
        "Glassnode",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "On-chain metrics and indicators: MVRV, SOPR, NUPL, supply cohorts",
        "Bitcoin, Ethereum and majors",
        Timing::Delayed,
        "No zero-cost API; Advanced about $49/month (light API); full API Professional from about $584/month",
        "Advanced light API: 14 days lookback, daily, 50 calls/day; full API is credit-based; checked 2026-12-28",
        "Personal use on Advanced; no redistribution; paid, so not wired",
        true,
        false,
    ),
    src(
        "blockworks",
        "Blockworks",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Blockworks Intel dashboards (ETF, stablecoins, protocol revenue, lending) opened in your browser with your free account; manual BW: record for values you transcribe",
        "Crypto assets, protocols, ETF",
        Timing::Delayed,
        "Free account read-only, no CSV or data API; Pro $4,500/year; full API by sales; trial credits expire in 30 days",
        "No free permanent data API (checked 2026-12-28); links and manual record only here",
        "Internal business use only, no scraping, deletion of data on termination; nothing from Blockworks is downloaded or stored, manual BW: rows stay local with Source: Blockworks, no export",
        true,
        false,
    ),
    src(
        "deribit",
        "Deribit DVOL",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "BTC/ETH DVOL 30-day implied volatility index, daily close in % since 2021, as DERIBIT: series in the local history database",
        "Crypto options",
        Timing::Scheduled,
        "Free, no key",
        "Public API, two calls at most twice a day",
        "Market data for personal use only: local storage, no export or redistribution",
        false,
        true,
    ),
    src(
        "coinalyze",
        "Coinalyze",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Multi-exchange derivatives: funding, open interest, liquidations, long/short (queued, not wired in yet)",
        "Crypto derivatives",
        Timing::Delayed,
        "Free API with your own key",
        "40 requests/minute on the free key (checked 2026-12-28)",
        "Personal use only, no export; next crypto piece after CryptoQuant",
        true,
        false,
    ),
    src(
        "zerion",
        "Zerion API",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Wallet/DeFi positions and token data by address (not wired in)",
        "Crypto wallets and DeFi",
        Timing::RealTime,
        "Developer plan free, 2,000 requests/day (checked 2026-12-28)",
        "Licence forbids archiving: live display only, and queried addresses would leave this computer to Zerion",
        "No local storage allowed; if ever wired in, off by default with the address disclosure said plainly",
        true,
        false,
    ),
    src(
        "checkonchain",
        "Checkonchain",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "On-chain charts and metrics for Bitcoin (manual web link only)",
        "Bitcoin on-chain",
        Timing::Delayed,
        "Web subscription; no free API or CSV download",
        "No API/CSV: not wired in; its metrics are already replicated by Coin Metrics and BGeometrics here",
        "Manual link only; nothing scraped or stored",
        true,
        false,
    ),
    src(
        "chainalysis",
        "Chainalysis",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Enterprise blockchain analytics and KYT/compliance (not wired in)",
        "Crypto compliance",
        Timing::Delayed,
        "Enterprise contracts; no free tier",
        "No usable free API for a personal terminal",
        "Paid licence only; manual link, nothing stored",
        true,
        false,
    ),
    src(
        "yahoo",
        "Yahoo Finance (unofficial)",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::Free,
        "Stock/ETF/forex/index prices and history, labelled unofficial",
        "US and world stocks, forex, indices",
        Timing::Delayed,
        "Free, no account",
        "Unofficial: undocumented limits, may block",
        "No official API or licence: fragile, never the only source",
        false,
        true,
    ),
    src(
        "alpaca",
        "Alpaca",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::PaidWithFree,
        "US stock prices (free IEX feed; SIP with a paid plan)",
        "US stocks",
        Timing::RealTime,
        "Free account; SIP is a paid add-on",
        "200 requests/minute on the free plan",
        "Personal use on free data; display/redistribution needs a licence",
        true,
        true,
    ),
    src(
        "oanda",
        "OANDA",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::PaidWithFree,
        "Forex and CFD prices (OANDA:EURUSD)",
        "Forex, metals, indices CFDs",
        Timing::RealTime,
        "Free practice account; live account for real prices",
        "120 requests/second",
        "Account terms; personal use, no redistribution",
        true,
        true,
    ),
    src(
        "upstox",
        "Upstox",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::Free,
        "Indian stock prices",
        "NSE and BSE",
        Timing::RealTime,
        "Upstox account",
        "Token lasts until the next morning",
        "Account terms; personal use, no redistribution",
        true,
        true,
    ),
    src(
        "ibkr",
        "Interactive Brokers",
        Block::StocksForex,
        &[Category::TradFi, Category::Macro],
        CostClass::Paid,
        "Prices for the markets your account subscribes to, read-only research (no execution here)",
        "Stocks, futures, forex, bonds worldwide",
        Timing::RealTime,
        "IBKR account + market-data subscriptions",
        "Local Client Portal gateway must run and stay logged in",
        "Exchange licences via your subscriptions; no redistribution",
        true,
        true,
    ),
    src(
        "twelvedata",
        "Twelve Data",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::PaidWithFree,
        "US stocks and ETFs, daily bars (TD:SPY, TD:QQQ, TD:DIA, TD:IWM are ETFs, not official indices)",
        "US stocks and ETFs, daily",
        Timing::Historical,
        "Free Basic key; paid plans above",
        "8 credits/minute, 800/day (UTC); 1 credit per search or symbol",
        "Basic is internal/personal use: local storage allowed, no showing third parties, no export or redistribution",
        true,
        true,
    ),
    src(
        "finnhub",
        "Finnhub",
        Block::StocksForex,
        &[Category::TradFi, Category::Crypto],
        CostClass::PaidWithFree,
        "US quotes, company profiles, earnings calendar, basic fundamentals",
        "US stocks mainly",
        Timing::RealTime,
        "Free key; paid from about $49.99/month",
        "60 calls/minute free; historical candles are premium",
        "Free plan is personal use; no redistribution",
        true,
        false,
    ),
    src(
        "massive",
        "Massive (formerly Polygon)",
        Block::StocksForex,
        &[Category::TradFi, Category::Crypto],
        CostClass::PaidWithFree,
        "US stocks/options end-of-day aggregates, reference data, corporate actions",
        "US stocks and options",
        Timing::Historical,
        "Free Basic key; Stocks Starter about $29/month",
        "5 calls/minute, end-of-day only, 2 years of history on free",
        "Individual use; display/redistribution needs a business plan",
        true,
        false,
    ),
    src(
        "eodhd",
        "EODHD",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::PaidWithFree,
        "European stocks and ETFs, end-of-day bars (EOD:SAN.MC; IBEX 35 via labelled ETFs, not the official index)",
        "European exchanges, Madrid (.MC) included, daily",
        Timing::Historical,
        "Free key; paid plans above",
        "20 calls/day free (midnight GMT), 1 year of EOD history; 1 call per search or symbol",
        "Personal non-commercial use: local storage allowed, no export or redistribution",
        true,
        true,
    ),
    src(
        "fmp",
        "Financial Modeling Prep",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::PaidWithFree,
        "Fundamentals, statements, ratios, end-of-day prices",
        "US stocks mainly",
        Timing::Historical,
        "Free Basic key; Starter about $29/month",
        "250 calls/day free, end-of-day, limited symbols",
        "Display/redistribution needs a separate licensing agreement",
        true,
        false,
    ),
    src(
        "alphavantage",
        "Alpha Vantage",
        Block::StocksForex,
        &[Category::TradFi, Category::Crypto, Category::Macro],
        CostClass::PaidWithFree,
        "Daily prices, forex, crypto, macro and news (reserve source)",
        "US stocks, forex, crypto",
        Timing::Delayed,
        "Free key; premium plans paid",
        "25 requests/day free",
        "Personal, non-commercial use on the free key",
        true,
        false,
    ),
    src(
        "fred",
        "FRED",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "99 US cycle series with vintages in the local history database",
        "US macro",
        Timing::Scheduled,
        "Free key",
        "120 requests/minute",
        "Grey area on archiving: local personal database only, attribution, never shared or exported",
        true,
        true,
    ),
    src(
        "nyfed",
        "New York Fed",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Effective federal funds rate (NYFED:EFFR, live) and the yield-curve recession probability 12 months ahead (NYFED:REC_PROB, monthly, derived locally from the Treasury 10Y-3M spread; not an official forecast)",
        "US rates and recession probability",
        Timing::Scheduled,
        "Free, no key",
        "EFFR daily publication; REC_PROB derived on this computer during the Treasury update, no request of its own (the Bank's official allmonth.xls file, from 1959, is a manual link in the series note, never fetched or parsed)",
        "Terms of Use (2023-06-09): personal or business use, storing, copying, distributing and derivatives allowed with attribution (© Federal Reserve Bank of New York. Content from the New York Fed subject to the Terms of Use at newyorkfed.org), no implied endorsement, derivatives labelled",
        false,
        true,
    ),
    src(
        "ice-move",
        "ICE BofA MOVE Index (manual/licensed only)",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Paid,
        "ICE BofA MOVE Index (implied volatility of US Treasury options); not implemented in OpenDesk",
        "US Treasury options volatility",
        Timing::Delayed,
        "Paid licence/subscription (ICE Data Indices; delivery by ICE Connect, API or files)",
        "Licensed data product with history from 1996; no free official route to store it, so OpenDesk stores and shows nothing",
        "ICE licensed data: storing, displaying or redistributing it needs an ICE licence; what would be needed is that licence/subscription, not a free key",
        true,
        false,
    ),
    src(
        "cboe-putcall",
        "Cboe put/call ratios (manual/licensed only)",
        Block::Breadth,
        &[Category::TradFi, Category::Macro],
        CostClass::Paid,
        "Cboe equity, index and total put/call ratios; not implemented in OpenDesk",
        "US options sentiment",
        Timing::Delayed,
        "Paid Cboe DataShop, or prior written consent; viewing one copy on the web for personal use is free",
        "Historical put/call files on the Cboe website end 2019-10-04 and the current daily ratio is a web page; no scraping, so OpenDesk stores and shows nothing",
        "Cboe website terms (2022-11-16): view, print or download one copy for personal non-commercial use; storing in a retrieval system, copying, deriving or redistributing needs prior written consent",
        true,
        false,
    ),
    src(
        "fred-calendar",
        "FRED release calendar",
        Block::Calendar,
        &[Category::Macro],
        CostClass::Free,
        "Upcoming US data publication dates (date only, no intraday hour)",
        "US macro",
        Timing::Scheduled,
        "Same free FRED key",
        "120 requests/minute shared with FRED",
        "Same terms as FRED: local personal use, attribution",
        true,
        true,
    ),
    src(
        "cftc-cot",
        "CFTC COT",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Weekly speculative net positioning as % of open interest for 12 futures (indices, 10Y, FX, BTC, VIX, gold, silver, WTI, natgas) as COT: series in the local history database",
        "US futures (rates, FX, commodities, equity indices, bitcoin)",
        Timing::Scheduled,
        "Free, no key",
        "Tuesday positions, Friday 15:30 ET release; Socrata API without token, two paged datasets at most once a day",
        "Public domain: copy, derive and export with CFTC attribution",
        false,
        true,
    ),
    src(
        "us-treasury",
        "US Treasury",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Daily par yield curve (nominal and real TIPS), bill coupon-equivalent yields and locally derived breakevens/spreads as UST: series in the local history database",
        "US rates and debt",
        Timing::Scheduled,
        "Free, no key",
        "Daily XML feed, one dataset-year per request, spaced; backfill once, then at most twice a day",
        "US government data: reuse and local storage with attribution (Source: U.S. Department of the Treasury)",
        false,
        true,
    ),
    src(
        "fiscaldata",
        "Fiscal Data (US Treasury)",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Federal debt daily (total, held by the public, intragovernmental), Treasury General Account cash daily and monthly receipts/outlays/deficit as FD: series in the local history database; latest settled Treasury auctions (high yield, bid-to-cover) in Research, display only",
        "US federal debt, cash, budget and auctions",
        Timing::Scheduled,
        "Free, no key",
        "REST without account or token, no published numeric limit; three datasets paged and spaced, at most twice a day",
        "Offered free, without restriction: copy, adapt and redistribute with attribution (Source: U.S. Department of the Treasury, Bureau of the Fiscal Service)",
        false,
        true,
    ),
    src(
        "cme-fedwatch",
        "CME FedWatch (manual only)",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Paid,
        "Fed rate probabilities by FOMC meeting, as a web tool to open by hand; not automated in OpenDesk",
        "US rates",
        Timing::Delayed,
        "Web viewing with a free account (delayed); FedWatch API from $25/month",
        "No scraping or scripts on cmegroup.com (prohibited); no clean free Fed funds futures (ZQ) source, so OpenDesk computes no probabilities",
        "CME data terms: personal viewing only, no extraction, storage or redistribution without written authorisation",
        true,
        false,
    ),
    src(
        "eia",
        "EIA",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Energy spot prices (WTI, Brent, Henry Hub) and weekly petroleum inventories as EIA: series in the local history database",
        "US and world energy, daily spot and weekly stocks",
        Timing::Scheduled,
        "Free key",
        "API v2, 5,000 rows per response; inventories Wednesdays 10:30 ET",
        "Public domain: reuse and local storage with attribution (Source: U.S. Energy Information Administration)",
        true,
        true,
    ),
    src(
        "imf",
        "IMF PCPS (commodity prices)",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Monthly average world benchmark prices for metals (gold, silver, copper, aluminium, nickel, zinc, lead, tin, iron ore) and agriculture (wheat, maize, soybeans, cocoa, palm oil, coffee, sugar, cotton) as IMF: series in the local history database; energy stays on the EIA and daily symbols on labelled Yahoo",
        "World metals and agriculture, monthly",
        Timing::Scheduled,
        "Free, no key",
        "SDMX 2.1 API without account or key; one small request with 17 series at most twice a day (bulk automated downloading is prohibited); updated in the first full week of each month",
        "IMF statistical data: download and local storage with attribution (Source: International Monetary Fund, Primary Commodity Price System); commercial reuse needs IMF permission, so personal local use only, no export or redistribution. LBMA/LME/CME prices are not used: paid licences and no scraping",
        false,
        true,
    ),
    src(
        "finra",
        "FINRA",
        Block::StocksForex,
        &[Category::TradFi, Category::Macro],
        CostClass::Free,
        "Short interest, ATS dark-pool volume (weeks delayed), TRACE bond aggregates",
        "US stocks and bonds",
        Timing::Historical,
        "Free API with a free FINRA account; full TRACE feeds are subscription",
        "Query API with a free public credential, data 2 to 4 weeks late; no live dark-pool feed (not wired in yet)",
        "Query API: personal use and derived data allowed. The website's downloadable files may not be used to build a database",
        false,
        false,
    ),
    src(
        "boe",
        "Bank of England",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "UK Bank Rate, SONIA, gilt yields, mortgage rates and approvals, money and bank reserves, as BOE: series in the local history database",
        "United Kingdom",
        Timing::Scheduled,
        "Free, no key",
        "Three requests at most twice a day",
        "Open Government Licence v3.0: reuse with attribution; exchange rates and LSEG data are excluded and not used",
        false,
        true,
    ),
    src(
        "boc",
        "Bank of Canada",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Canada policy rate, CORRA, prime and mortgage rates, core inflation, balance sheet and commodity index, as BOC: series in the local history database",
        "Canada",
        Timing::Scheduled,
        "Free, no key",
        "Three requests at most twice a day",
        "Reuse naming the Bank; its bond yields (CanDeal) and exchange rates (LSEG) belong to others and are not used",
        false,
        true,
    ),
    src(
        "ofr",
        "OFR Financial Stress Index",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Daily financial stress since 2000, with what credit, equities, safe assets, funding, volatility and each region add, as OFR: series in the local history database",
        "Global markets",
        Timing::Scheduled,
        "Free, no key",
        "One CSV with the whole history, at most twice a day",
        "US government work: reuse citing the Office of Financial Research",
        false,
        true,
    ),
    src(
        "gpr",
        "Geopolitical Risk Index",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "Newspaper-based geopolitical risk, daily and monthly since 1985, with threats, acts and 21 countries, as GPR: series in the local history database",
        "World and 21 countries",
        Timing::Scheduled,
        "Free, no key",
        "Two spreadsheets: the daily one at most twice a day, the monthly one every three days",
        "CC BY: reuse with attribution to Caldara and Iacoviello",
        false,
        true,
    ),
    src(
        "epu",
        "Economic Policy Uncertainty",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "Newspaper-based policy uncertainty: global and 20 countries monthly, United States daily since 1985, as EPU: series in the local history database",
        "World and 20 countries",
        Timing::Scheduled,
        "Free, no key",
        "Two files: the daily one at most twice a day, the monthly one every three days",
        "CC BY 4.0: reuse with attribution to PolicyUncertainty.com",
        false,
        true,
    ),
    src(
        "bis",
        "BIS statistics",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Private credit % of GDP, credit-to-GDP gap, debt service, real house prices, real effective exchange rates and JP/GB/CN policy rates as BIS: series in the local history database",
        "Global macro (Spain, US, China, Japan, Germany, euro area)",
        Timing::Scheduled,
        "Free, no key",
        "SDMX REST v2, one small CSV per series at most once a day; quarterly/monthly, published in arrears",
        "Use without restriction citing the BIS; local storage and export with attribution",
        false,
        true,
    ),
    src(
        "usda-wasde",
        "USDA WASDE",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Agricultural supply/demand: ending stocks and stocks-to-use for corn, soy and wheat (queued, not wired in yet)",
        "Agriculture",
        Timing::Scheduled,
        "Free, no key for the WASDE CSV history",
        "Monthly report; consolidated CSV since 2010, one request a month would do",
        "US government data: store and export with USDA attribution",
        false,
        false,
    ),
    src(
        "world-bank",
        "World Bank WDI",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "Annual structural indicators by country: market cap/GDP, credit, reserves, public debt (queued, not wired in yet)",
        "Global macro, annual",
        Timing::Historical,
        "Free, no key",
        "Indicators API v2; annual data 1-2 years in arrears, context not cycle",
        "CC BY 4.0 with attribution (third-party indicators excluded)",
        false,
        false,
    ),
    src(
        "oecd-cli",
        "OECD CLI",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "Composite leading indicators, monthly, Spain/G7/China (queued, not wired in yet)",
        "Global macro cycle",
        Timing::Scheduled,
        "Free, no key",
        "SDMX API, 60 downloads/hour; cache locally as the OECD itself recommends",
        "Reuse with OECD citation; check third-party metadata before exporting",
        false,
        false,
    ),
    src(
        "bls",
        "BLS",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "Primary US employment, CPI, PPI and JOLTS (queued: would replace the FRED grey area for those series)",
        "US macro",
        Timing::Scheduled,
        "Free key (v1 keyless: 25 queries/day; v2 key: 500/day)",
        "Monthly releases; latest vintage only, no ALFRED revisions",
        "Public domain with BLS citation; exportable",
        true,
        false,
    ),
    src(
        "bea",
        "BEA",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "Primary US GDP, PCE/core PCE prices, personal income and saving (queued, not wired in yet)",
        "US macro",
        Timing::Scheduled,
        "Free key required",
        "100 requests/minute; latest vintage only",
        "Reuse with the BEA API notice; exportable with attribution",
        true,
        false,
    ),
    src(
        "occ-putcall",
        "OCC put/call",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::Free,
        "Daily cleared options volume and put/call ratios (queued with caution, not wired in yet)",
        "US options",
        Timing::Scheduled,
        "Free batch CSV, no key",
        "One request a day would do; terms tension between the batch page and the web terms",
        "Personal use only if ever wired in: local storage, no export or redistribution",
        false,
        false,
    ),
    src(
        "ici-flows",
        "ICI fund/ETF flows",
        Block::StocksForex,
        &[Category::TradFi, Category::Macro],
        CostClass::PaidWithFree,
        "Weekly estimated US fund and ETF flows by category (queued with caution, not wired in yet)",
        "US funds and ETFs",
        Timing::Scheduled,
        "Weekly notes and history file free on the web; full statistics are subscription",
        "Weekly estimates, revised; XLS history",
        "Copyright ICI, no clear storage/export licence: personal only, no export, if ever wired in",
        false,
        false,
    ),
    src(
        "mempool-space",
        "mempool.space",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Bitcoin fees, mempool backlog, difficulty and Lightning statistics (queued, not wired in yet)",
        "Bitcoin network",
        Timing::RealTime,
        "Free, no key",
        "No published limit; prudent sync a few calls a day; fees/mempool have no history, only own snapshots",
        "No express data licence: personal local use with attribution, no export, if ever wired in",
        false,
        false,
    ),
    src(
        "ecb",
        "ECB Data Portal",
        Block::Europe,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Official euro rates, €STR, yield curves, money/credit aggregates, Eurosystem balance sheet, euribor, daily FX reference fixings (euro pairs; crosses derived locally)",
        "Euro area",
        Timing::Scheduled,
        "Free, no key",
        "No published limit; spaced requests, local cache",
        "Reuse with attribution (ECB open data)",
        false,
        true,
    ),
    src(
        "eurostat",
        "Eurostat",
        Block::Europe,
        &[Category::Macro],
        CostClass::Free,
        "Inflation, activity, sentiment, labour, fiscal/external accounts, house prices (euro area and Spain)",
        "Euro area and Spain",
        Timing::Scheduled,
        "Free, no key",
        "Datasets update twice a day",
        "Reuse with attribution (European Commission open data)",
        false,
        true,
    ),
    src(
        "ine",
        "INE (Spain)",
        Block::Europe,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Spain: core CPI, EPA employment, mortgages, home sales, house prices by region and rents by province",
        "Spain",
        Timing::Scheduled,
        "Free, no key",
        "Tempus3 JSON API, no authentication",
        "Reuse with attribution (Spanish open-data law), local storage allowed",
        false,
        true,
    ),
    src(
        "mivau",
        "MIVAU (Spain)",
        Block::Europe,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Appraised housing value in €/m² by province since 1995, as MIVAU: series in the local history database",
        "Spain",
        Timing::Scheduled,
        "Free, no key",
        "One CSV at most every three days; quarterly. Appraisals, not sale prices",
        "Reuse with attribution (CC BY 4.0); local storage and export allowed",
        false,
        true,
    ),
    src(
        "fhfa",
        "FHFA House Price Index",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "US house price index by state and for the 100 largest metros since 1991, as FHFA: series in the local history database",
        "United States",
        Timing::Scheduled,
        "Free, no key",
        "Two text files at most every three days; quarterly, purchase-only, seasonally adjusted",
        "US government work; local storage and export citing the FHFA",
        false,
        true,
    ),
    src(
        "bde",
        "Banco de España",
        Block::Europe,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Spain: bank non-performing loan ratio (Boletín Estadístico table 4.3)",
        "Spain and euro area",
        Timing::Scheduled,
        "Free, no key",
        "JSON web service and CSV series",
        "Open data (CC BY 4.0 catalogue sets): attribution, local storage allowed",
        false,
        true,
    ),
    src(
        "cnmv",
        "CNMV (Spain)",
        Block::Europe,
        &[Category::TradFi, Category::Macro],
        CostClass::Free,
        "News headlines: Spanish listed companies' inside information and other relevant facts, and the CNMV's press notes",
        "Spanish listed companies",
        Timing::Scheduled,
        "Free, no key",
        "Public RSS feeds, read every 15 minutes; the company feeds only carry the current session, so earlier days are the ones stored while the app was open",
        "Private use is free; publishing must cite the CNMV and not alter the text. Only headline, time and link are stored",
        false,
        true,
    ),
    src(
        "fed-news",
        "Federal Reserve news",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "News headlines: the Federal Reserve Board's press releases and speeches",
        "United States",
        Timing::Scheduled,
        "Free, no key",
        "Public RSS feeds, read every 15 minutes",
        "Public domain unless marked; cite the Board. Only headline, time and link are stored",
        false,
        true,
    ),
    src(
        "ecb-news",
        "ECB news",
        Block::Europe,
        &[Category::Macro],
        CostClass::Free,
        "News headlines: the ECB's press releases, speeches, interviews and press conferences",
        "Euro area",
        Timing::Scheduled,
        "Free, no key",
        "Public RSS feed, read every 15 minutes",
        "Free use citing the ECB as the source. Only headline, time and link are stored",
        false,
        true,
    ),
    src(
        "cnmv-accounts",
        "CNMV company reports",
        Block::Fundamentals,
        &[Category::TradFi],
        CostClass::Free,
        "Half-yearly accounts of Spanish listed companies, banks and insurers: revenue, profit, cash, debt, EPS, margins",
        "Spain, 111 listed companies, from 2016",
        Timing::Historical,
        "Free, no key",
        "XBRL reports from the CNMV's public register, on demand from the company page; each is downloaded once",
        "Private use is free; publishing must cite the CNMV and not alter the figures",
        false,
        true,
    ),
    src(
        "sec",
        "SEC EDGAR",
        Block::Fundamentals,
        &[Category::TradFi],
        CostClass::Free,
        "Filed annual figures: revenue, profit, cash, debt, EPS, margins",
        "US listed companies",
        Timing::Historical,
        "Free, no key",
        "At most 10 requests/second, identified app",
        "Public filings, fair-access rules; local storage allowed",
        false,
        true,
    ),
    src(
        "sec-form-d",
        "SEC Form D (private rounds)",
        Block::Fundamentals,
        &[Category::TradFi],
        CostClass::Free,
        "Private rounds filed in the US: company or fund, industry, state, sum raised, offering size and number of investors",
        "US private companies and funds",
        Timing::Historical,
        "Free, no key",
        "One file per quarter (about 3.5 MB), the last eight; checked at most every three days. No investors' names or valuations",
        "Public filings, fair-access rules; local storage allowed citing the SEC",
        false,
        true,
    ),
    src(
        "sosovalue",
        "SoSoValue (ETF flows)",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "BTC/ETH spot ETF net inflow and assets by issuer, 30-day window",
        "US crypto ETF",
        Timing::Delayed,
        "Free API key: 10,000 requests/month, 100/minute, 30 days of ETF history",
        "Free history is a 30-day window; flows settle T+1",
        "Terms forbid collecting/storing/aggregating into an independent database without written consent, so no local series here; attribution Powered by SoSoValue; needs written permission to store",
        true,
        false,
    ),
    src(
        "token-unlocks",
        "Token unlocks / vesting",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Unlock calendars and vesting schedules by token",
        "Crypto assets",
        Timing::Scheduled,
        "Tokenomist API from about $69/month; DeFiLlama emissions on Pro; no free API found (checked 2026-12-28)",
        "Web calendars are view-only; no free structured feed",
        "Paid licence; manual BW: events or links only here, no scraping",
        true,
        false,
    ),
    src(
        "crypto-fundraising",
        "Crypto fundraising / M&A",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Funding rounds, investors, valuations and acquisitions",
        "Crypto companies",
        Timing::Delayed,
        "CryptoRank/Crunchbase/DeFiLlama raises are paid; SEC Form D is free but noisy, without investor or valuation",
        "No free structured feed with investors/valuations",
        "Paid licence; links and manual notes only here",
        true,
        false,
    ),
    src(
        "farside-etf",
        "Farside Investors (ETF flows)",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Daily BTC/ETH ETF flows by fund on the web",
        "US crypto ETF",
        Timing::Delayed,
        "Web table free to read; no official API or CSV licence found (checked 2026-12-28)",
        "Rows fill in fund by fund during the day; no structured feed",
        "No storage licence; link/manual contrast only, no scraping",
        false,
        false,
    ),
    src(
        "breadth-local",
        "Local breadth",
        Block::Breadth,
        &[Category::TradFi, Category::Crypto],
        CostClass::Free,
        "Advancers/decliners, median, share above SMA50/SMA200 and 52-week highs/lows, from the heatmap universe",
        "S&P 500, NIFTY 500 and top coins (the map's universes)",
        Timing::Delayed,
        "Free, computed on this computer",
        "As fresh as the prices already fetched; nothing extra is fetched",
        "Computed locally as an approximation over the map's universe, not the official exchange-wide line; the underlying prices keep their own licences",
        false,
        true,
    ),
];

pub fn source(id: &str) -> Option<&'static Source> {
    CATALOG.iter().find(|s| s.id == id)
}

/// Lowercases and folds accents, so "cripto", "amplitud" or
/// "euríbor" find what "crypto", "breadth" or "euribor" would.
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

/// Spanish words for the English catalogue text, so the search
/// box works in the language the app is showing. Each pair maps
/// a Spanish term to words that appear in the rows.
const SYNONYMS: &[(&str, &[&str])] = &[
    ("cripto", &["crypto"]),
    ("criptomonedas", &["crypto"]),
    ("acciones", &["stocks", "stock"]),
    ("bolsa", &["stocks", "exchanges"]),
    ("amplitud", &["breadth"]),
    ("calendario", &["calendar"]),
    ("gratuito", &["free"]),
    ("gratis", &["free"]),
    ("pago", &["paid", "$"]),
    ("licencia", &["licence", "license", "attribution", "redistribution"]),
    ("vivienda", &["house", "housing"]),
    ("morosidad", &["non-performing"]),
    ("paro", &["unemployment", "employment"]),
    ("empleo", &["employment"]),
    ("inflacion", &["inflation", "cpi", "hicp"]),
    ("tipos", &["rates", "yield"]),
    ("bonos", &["bonds", "yield", "debt"]),
    ("deuda", &["debt"]),
    ("energia", &["energy", "oil", "gas"]),
    ("petroleo", &["oil"]),
    ("fundamentales", &["fundamentals", "statements", "revenue"]),
    ("resultados", &["earnings", "revenue", "profit"]),
    ("derivados", &["derivatives", "perpetual", "options", "futures"]),
    ("futuros", &["futures", "perpetual"]),
    ("opciones", &["options"]),
    ("liquidaciones", &["liquidations"]),
    ("carteras", &["wallet"]),
    ("etiquetas", &["labels"]),
    ("flujos", &["flows"]),
    ("mineros", &["miner"]),
    ("posicionamiento", &["positioning"]),
    ("cortos", &["short"]),
    ("europa", &["europe", "euro"]),
    ("espana", &["spain", "spanish"]),
    ("eeuu", &["us "]),
    ("historico", &["historical", "history"]),
    ("precios", &["prices", "price", "quotes"]),
    ("clave", &["key"]),
    ("sin clave", &["no key", "no account"]),
    ("recesion", &["recession"]),
    ("probabilidad", &["probability"]),
    ("volatilidad", &["volatility"]),
    ("sentimiento", &["sentiment"]),
    ("noticias", &["news"]),
    ("titulares", &["headlines"]),
];

impl Source {
    /// Everything the search box can match, folded.
    fn haystack(&self) -> String {
        let mut h = format!(
            "{} {} {} {} {} {} {} {} {}",
            self.name,
            self.gives,
            self.markets,
            self.block.label(),
            self.cost,
            self.limits,
            self.licence,
            self.cost_class.label(),
            self.timing.label()
        );
        for c in self.categories {
            h.push(' ');
            h.push_str(c.label());
        }
        fold(&h)
    }

    /// Whether this source matches a free-text search, in
    /// English or Spanish (accents optional). Every word of the
    /// query must match, directly or through a synonym.
    pub fn matches(&self, query: &str) -> bool {
        let needle = fold(query.trim());
        if needle.is_empty() {
            return true;
        }
        let hay = self.haystack();
        needle.split_whitespace().all(|word| {
            hay.contains(word)
                || SYNONYMS
                    .iter()
                    .filter(|(es, _)| *es == word)
                    .any(|(_, ens)| ens.iter().any(|en| hay.contains(en)))
        })
    }
}

/// The catalogue rows passing the category filter, the cost
/// filter and the search box (any of them unset passes all).
pub fn filtered(category: Option<Category>, cost_class: Option<CostClass>, query: &str) -> Vec<&'static Source> {
    CATALOG
        .iter()
        .filter(|s| category.is_none_or(|c| s.categories.contains(&c)))
        .filter(|s| cost_class.is_none_or(|c| s.cost_class == c))
        .filter(|s| s.matches(query))
        .collect()
}

/// The connection state shown beside a source, derived from what
/// is true on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Implemented, no key needed: usable right now.
    ReadyNoKey,
    /// Key saved and the last check/sync succeeded (ms, 0 = checked
    /// just now in Settings).
    Connected { last_ok_ms: i64 },
    /// Implemented and needs a key that is not saved yet.
    NoKey,
    /// Key saved, but nothing has proved it yet: no check and
    /// no successful sync. Never shown as connected (a source
    /// whose key is not checked on its own, like BGeometrics
    /// with its 15/day quota, sits here until its first sync).
    KeySaved,
    /// Key saved, but the last check or sync failed.
    Error { message: String },
    /// Catalogued but not wired into this build yet. With a key
    /// saved it still is not connected; the key is only checked.
    NotImplemented { key_saved: bool },
}

/// Derives a source's state. `has_key`: a key/gateway is saved.
/// `check`: the last Settings check for it (`Some(Ok)` fine,
/// `Some(Err(msg))` failed, `None` not checked). `last_sync_ok_ms`
/// and `last_sync_error`: from the local sync log, when it syncs.
pub fn state(
    s: &Source,
    has_key: bool,
    check: Option<std::result::Result<(), String>>,
    last_sync_ok_ms: i64,
    last_sync_error: Option<&str>,
) -> State {
    if !s.implemented {
        return State::NotImplemented { key_saved: has_key };
    }
    if !s.needs_key {
        return match last_sync_error {
            Some(m) if last_sync_ok_ms == 0 => State::Error { message: m.to_string() },
            _ => State::ReadyNoKey,
        };
    }
    if !has_key {
        return State::NoKey;
    }
    if let Some(Err(m)) = check {
        return State::Error { message: m };
    }
    if let Some(m) = last_sync_error
        && check.is_none()
    {
        return State::Error { message: m.to_string() };
    }
    if last_sync_ok_ms == 0 {
        // A saved key, even one that passed its check, is not a
        // connection: only a real sync earns "connected".
        return State::KeySaved;
    }
    State::Connected {
        last_ok_ms: last_sync_ok_ms,
    }
}

/// One cheap authenticated request proving a CoinGecko Demo key
/// works. The key travels in its header, never in the URL. The
/// data adapter itself is not wired yet (see the catalogue): this
/// only validates the key Dani saves.
pub fn check_coingecko(key: &str) -> Result<()> {
    provider::get_json_with(
        &Shared,
        "https://api.coingecko.com/api/v3/coins/markets?vs_currency=usd&per_page=1&page=1",
        &[("x-cg-demo-api-key", key)],
    )
    .map(|_| ())
}

/// Same for a Twelve Data Basic key (`api_usage` costs no credits
/// worth counting and proves the key). The daily US stock/ETF
/// adapter is `twelvedata`; this check alone never marks the
/// source connected (only a real sync does).
pub fn check_twelvedata(key: &str) -> Result<()> {
    let auth = format!("apikey {key}");
    provider::get_json_with(
        &Shared,
        "https://api.twelvedata.com/api_usage",
        &[("Authorization", &auth)],
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_covers_every_block_once_per_id() {
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        for b in [
            Block::Crypto,
            Block::StocksForex,
            Block::MacroUs,
            Block::Europe,
            Block::Fundamentals,
            Block::Calendar,
            Block::Breadth,
        ] {
            assert!(CATALOG.iter().any(|s| s.block == b), "{}", b.label());
        }
        // Dani's examples are all catalogued.
        for id in ["coingecko", "fred", "ibkr", "ecb", "eurostat", "twelvedata"] {
            assert!(source(id).is_some(), "{id}");
        }
        // IBKR is read-only research here: no execution is promised.
        assert!(source("ibkr").unwrap().gives.contains("no execution"));
        for s in CATALOG {
            assert!(
                !s.gives.is_empty()
                    && !s.limits.is_empty()
                    && !s.cost.is_empty()
                    && !s.licence.is_empty()
                    && !s.categories.is_empty(),
                "{}",
                s.id
            );
        }
    }

    #[test]
    fn catalogue_counts_and_cost_classes_are_honest() {
        assert_eq!(CATALOG.len(), 79);
        // The providers Dani asked for on 2026-12-22 are in;
        // DEXTools is out by his explicit decision.
        for id in [
            "blockworks",
            "coinmarketcap",
            "dexscreener",
            "dune",
            "defillama",
            "cryptoquant",
            "coinglass",
            "arkham",
            "glassnode",
            "coinmetrics",
            "bgeometrics",
            "cftc-cot",
            "finra",
            "ine",
            "bde",
            "us-treasury",
            "fiscaldata",
            "imf",
            "cme-fedwatch",
            "ice-move",
            "cboe-putcall",
            "eia",
            "cnmv",
            "cnmv-accounts",
            "finnhub",
            "massive",
            "bis",
            "deribit",
            "coinalyze",
            "zerion",
            "checkonchain",
            "chainalysis",
            "usda-wasde",
            "world-bank",
            "oecd-cli",
            "mempool-space",
            "occ-putcall",
            "ici-flows",
            "bls",
            "bea",
            "eodhd",
            "fmp",
            "alphavantage",
            "sosovalue",
            "token-unlocks",
            "crypto-fundraising",
            "farside-etf",
        ] {
            assert!(source(id).is_some(), "{id}");
        }
        assert!(source("dextools").is_none());
        // Paid APIs are never labelled free, and a view-only web
        // account does not count as a free plan.
        for id in [
            "dune",
            "coinglass",
            "arkham",
            "glassnode",
            "blockworks",
            "ibkr",
            "ice-move",
            "cboe-putcall",
            "checkonchain",
            "chainalysis",
        ] {
            assert_eq!(source(id).unwrap().cost_class, CostClass::Paid, "{id}");
        }
        for id in [
            "dexscreener",
            "defillama",
            "ine",
            "bde",
            "cftc-cot",
            "bis",
            "deribit",
            "usda-wasde",
            "bls",
            "bea",
        ] {
            assert_eq!(source(id).unwrap().cost_class, CostClass::Free, "{id}");
        }
        for id in [
            "coinmarketcap",
            "cryptoquant",
            "bgeometrics",
            "finnhub",
            "eodhd",
            "coinalyze",
            "zerion",
            "ici-flows",
        ] {
            assert_eq!(source(id).unwrap().cost_class, CostClass::PaidWithFree, "{id}");
        }
        // Every category and cost class has rows to filter to.
        for c in Category::ALL {
            assert!(!filtered(Some(c), None, "").is_empty(), "{}", c.label());
        }
        for c in CostClass::ALL {
            assert!(!filtered(None, Some(c), "").is_empty(), "{}", c.label());
        }
        // Multi-tagged officials show under each of their tags.
        assert!(filtered(Some(Category::Macro), None, "").iter().any(|s| s.id == "ine"));
        assert!(filtered(Some(Category::TradFi), None, "").iter().any(|s| s.id == "ine"));
        // Category + cost combine.
        let free_crypto = filtered(Some(Category::Crypto), Some(CostClass::Free), "");
        assert!(free_crypto.iter().any(|s| s.id == "dexscreener"));
        assert!(free_crypto.iter().all(|s| s.cost_class == CostClass::Free));
        assert!(!free_crypto.iter().any(|s| s.id == "glassnode"));
    }

    #[test]
    fn search_works_in_spanish() {
        let ids = |q: &str| filtered(None, None, q).iter().map(|s| s.id).collect::<Vec<_>>();
        assert!(ids("amplitud").contains(&"breadth-local"));
        assert!(ids("calendario").contains(&"fred-calendar"));
        assert!(ids("cripto").contains(&"dexscreener"));
        assert!(ids("vivienda").contains(&"ine"));
        assert!(ids("liquidaciones").contains(&"coinglass"));
        assert!(ids("gratuito").contains(&"defillama"));
        assert!(!ids("gratuito").contains(&"glassnode"));
        assert!(ids("euríbor").contains(&"ecb"));
        assert!(ids("morosidad").contains(&"bde"));
        assert!(ids("on-chain").contains(&"glassnode"));
        // English still works, and every word must match.
        assert!(ids("yield curve").contains(&"us-treasury"));
        assert!(ids("recesión").contains(&"nyfed"));
        assert!(ids("probabilidad recesion").contains(&"nyfed"));
        assert!(ids("volatilidad").contains(&"ice-move"));
        assert!(ids("put/call").contains(&"cboe-putcall"));
        assert!(ids("yield zzz").is_empty());
    }

    #[test]
    fn state_comes_from_local_reality() {
        let fred = source("fred").unwrap();
        assert_eq!(state(fred, false, None, 0, None), State::NoKey);
        assert_eq!(
            state(fred, true, Some(Ok(())), 123, None),
            State::Connected { last_ok_ms: 123 }
        );
        assert!(matches!(
            state(fred, true, Some(Err("refused".into())), 123, None),
            State::Error { .. }
        ));
        assert!(matches!(
            state(fred, true, None, 0, Some("offline")),
            State::Error { .. }
        ));
        // On-chain: Coin Metrics needs no key; BGeometrics is
        // NoKey without one, KeySaved until a sync proves it
        // (its key is never checked on its own: 15/day quota),
        // Connected only after a real sync, Error with the
        // sync's message when that sync failed.
        let cm = source("coinmetrics").unwrap();
        assert!(cm.implemented && !cm.needs_key);
        assert_eq!(state(cm, false, None, 0, None), State::ReadyNoKey);
        assert!(matches!(state(cm, false, None, 0, Some("503")), State::Error { .. }));
        let bgeo = source("bgeometrics").unwrap();
        assert!(bgeo.implemented && bgeo.needs_key);
        assert_eq!(state(bgeo, false, None, 0, None), State::NoKey);
        assert_eq!(state(bgeo, true, None, 0, None), State::KeySaved);
        assert_eq!(state(bgeo, true, None, 456, None), State::Connected { last_ok_ms: 456 });
        assert!(matches!(
            state(bgeo, true, None, 0, Some("refused")),
            State::Error { .. }
        ));
        // EODHD: implemented for European daily bars; its key is
        // never checked on its own (20 calls/day), so a saved key
        // is pending until a real sync proves it.
        let eod = source("eodhd").unwrap();
        assert!(eod.implemented && eod.needs_key);
        assert_eq!(state(eod, false, None, 0, None), State::NoKey);
        assert_eq!(state(eod, true, None, 0, None), State::KeySaved);
        assert_eq!(state(eod, true, None, 321, None), State::Connected { last_ok_ms: 321 });
        assert!(eod.licence.contains("no export"));
        // Twelve Data: implemented for US daily bars; a saved key
        // that checks out is still only pending until a real sync.
        let td = source("twelvedata").unwrap();
        assert!(td.implemented && td.needs_key);
        assert_eq!(state(td, false, None, 0, None), State::NoKey);
        assert_eq!(state(td, true, Some(Ok(())), 0, None), State::KeySaved);
        assert_eq!(
            state(td, true, Some(Ok(())), 789, None),
            State::Connected { last_ok_ms: 789 }
        );
        assert!(td.licence.contains("no export"));
        // EIA: implemented for energy spot/inventories; its
        // key is never checked on its own, so a saved key is
        // pending until a real sync proves it.
        let eia = source("eia").unwrap();
        assert!(eia.implemented && eia.needs_key);
        assert_eq!(state(eia, false, None, 0, None), State::NoKey);
        assert_eq!(state(eia, true, None, 0, None), State::KeySaved);
        assert_eq!(state(eia, true, None, 654, None), State::Connected { last_ok_ms: 654 });
        assert!(eia.licence.contains("Public domain"));
        // Treasury: implemented, no key, sync state real.
        // CME FedWatch: manual only, never connected.
        let ust = source("us-treasury").unwrap();
        assert!(ust.implemented && !ust.needs_key);
        assert_eq!(state(ust, false, None, 0, None), State::ReadyNoKey);
        assert!(matches!(state(ust, false, None, 0, Some("503")), State::Error { .. }));
        let fd = source("fiscaldata").unwrap();
        assert!(fd.implemented && !fd.needs_key);
        assert_eq!(state(fd, false, None, 0, None), State::ReadyNoKey);
        assert!(matches!(state(fd, false, None, 0, Some("503")), State::Error { .. }));
        assert!(fd.licence.contains("without restriction"));
        let imf = source("imf").unwrap();
        assert!(imf.implemented && !imf.needs_key);
        assert_eq!(state(imf, false, None, 0, None), State::ReadyNoKey);
        assert!(matches!(state(imf, false, None, 0, Some("503")), State::Error { .. }));
        assert!(imf.licence.contains("no export"));
        // NY Fed: EFFR live plus the locally derived recession
        // probability; free, no key, attribution in the licence.
        let ny = source("nyfed").unwrap();
        assert!(ny.implemented && !ny.needs_key);
        assert!(ny.gives.contains("NYFED:REC_PROB"));
        assert!(ny.gives.contains("derived locally"));
        assert!(ny.licence.contains("Federal Reserve Bank of New York"));
        assert_eq!(state(ny, false, None, 0, None), State::ReadyNoKey);
        // ICE MOVE and Cboe put/call: catalogued honestly, paid,
        // never implemented or connected without a licence /
        // written consent; nothing is stored.
        for (id, needle) in [("ice-move", "ICE licence"), ("cboe-putcall", "written consent")] {
            let s = source(id).unwrap();
            assert!(!s.implemented && s.cost_class == CostClass::Paid, "{id}");
            assert!(s.licence.contains(needle), "{id}: {}", s.licence);
            assert_eq!(
                state(s, true, Some(Ok(())), 999, None),
                State::NotImplemented { key_saved: true },
                "{id}"
            );
        }
        assert!(source("cboe-putcall").unwrap().limits.contains("2019-10-04"));
        assert!(source("ice-move").unwrap().limits.contains("1996"));
        let fw = source("cme-fedwatch").unwrap();
        assert!(!fw.implemented && fw.cost_class == CostClass::Paid);
        assert!(fw.limits.contains("No scraping"));
        assert_eq!(
            state(fw, true, Some(Ok(())), 999, None),
            State::NotImplemented { key_saved: true }
        );
        let ecb = source("ecb").unwrap();
        assert_eq!(state(ecb, false, None, 0, None), State::ReadyNoKey);
        assert!(matches!(state(ecb, false, None, 0, Some("503")), State::Error { .. }));
        // A saved key never makes an unwired adapter "connected".
        let cg = source("coingecko").unwrap();
        assert_eq!(
            state(cg, true, Some(Ok(())), 0, None),
            State::NotImplemented { key_saved: true }
        );
        // DeFi: both free and keyless. DeFiLlama syncs daily
        // series into the local database; DexScreener is live
        // search only, so its state is ReadyNoKey and a failed
        // first search is the error it shows.
        for id in ["dexscreener", "defillama", "ine", "bde"] {
            let s = source(id).unwrap();
            assert!(s.implemented && !s.needs_key, "{id}");
            assert_eq!(state(s, false, None, 0, None), State::ReadyNoKey, "{id}");
            assert!(
                matches!(state(s, false, None, 0, Some("503")), State::Error { .. }),
                "{id}"
            );
        }
        assert!(source("dexscreener").unwrap().licence.contains("live only"));
        assert!(source("defillama").unwrap().licence.contains("no export"));
        // CryptoQuant Basic: implemented for daily
        // derivatives; its key is never checked on its own
        // (credits per call are unpublished), so a saved key
        // is pending until a real sync proves it.
        let cq = source("cryptoquant").unwrap();
        assert!(cq.implemented && cq.needs_key);
        assert_eq!(state(cq, false, None, 0, None), State::NoKey);
        assert_eq!(state(cq, true, None, 0, None), State::KeySaved);
        assert_eq!(state(cq, true, None, 987, None), State::Connected { last_ok_ms: 987 });
        assert!(matches!(state(cq, true, None, 0, Some("refused")), State::Error { .. }));
        assert!(cq.licence.contains("CC BY-NC 4.0") && cq.licence.contains("no export"));
        assert!(cq.limits.contains("30 days") && cq.gives.contains("no on-chain"));
        // The other six checked 2026-12-28 stay queued and
        // unwired: no free API (Blockworks, Dune, CoinGlass,
        // Glassnode, Arkham) or amber retention (CoinMarketCap).
        for id in [
            "blockworks",
            "dune",
            "coinglass",
            "glassnode",
            "arkham",
            "coinmarketcap",
        ] {
            let s = source(id).unwrap();
            assert!(!s.implemented, "{id}");
            assert_eq!(
                state(s, true, Some(Ok(())), 999, None),
                State::NotImplemented { key_saved: true },
                "{id}"
            );
        }
        assert!(source("coinmarketcap").unwrap().licence.contains("amber"));
        // COT, BIS and Deribit: implemented, no key, sync
        // state real; DVOL is personal-only with no export.
        for id in [
            "cftc-cot",
            "bis",
            "deribit",
            "fhfa",
            "mivau",
            "sec-form-d",
            "ofr",
            "gpr",
            "epu",
        ] {
            let s = source(id).unwrap();
            assert!(s.implemented && !s.needs_key, "{id}");
            assert_eq!(state(s, false, None, 0, None), State::ReadyNoKey, "{id}");
            assert!(
                matches!(state(s, false, None, 0, Some("503")), State::Error { .. }),
                "{id}"
            );
        }
        assert!(source("cftc-cot").unwrap().licence.contains("Public domain"));
        assert!(source("bis").unwrap().licence.contains("citing the BIS"));
        assert!(source("deribit").unwrap().licence.contains("no export"));
        // Queued honest rows: never connected, key or not.
        for id in [
            "coinalyze",
            "zerion",
            "checkonchain",
            "chainalysis",
            "usda-wasde",
            "world-bank",
            "oecd-cli",
            "mempool-space",
            "occ-putcall",
            "ici-flows",
            "bls",
            "bea",
        ] {
            let s = source(id).unwrap();
            assert!(!s.implemented, "{id}");
            assert_eq!(
                state(s, true, Some(Ok(())), 999, None),
                State::NotImplemented { key_saved: true },
                "{id}"
            );
        }
        assert!(source("zerion").unwrap().limits.contains("addresses would leave"));
        assert!(source("blockworks").unwrap().licence.contains("deletion"));
        // Nor does a catalogued paid provider, key or not.
        for id in ["glassnode", "dune", "finnhub"] {
            let s = source(id).unwrap();
            assert!(!s.implemented, "{id}");
            assert_eq!(
                state(s, true, Some(Ok(())), 999, None),
                State::NotImplemented { key_saved: true },
                "{id}"
            );
        }
    }
}
