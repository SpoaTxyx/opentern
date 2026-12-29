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
    /// What it gives, in one plain line. This and the next texts are
    /// shown (translated), so: no series prefixes or internal notes.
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
        "Live crypto prices and history, order book and open interest",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "A shared limit per internet connection.",
        "For personal use on this computer. Its data can't be shared.",
        false,
        true,
    ),
    src(
        "bybit",
        "Bybit",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Live crypto prices and history, perpetuals included",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "A shared limit per internet connection.",
        "For personal use on this computer. Its data can't be shared.",
        false,
        true,
    ),
    src(
        "okx",
        "OKX",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Live crypto prices, history and open interest",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "A shared limit per internet connection.",
        "For personal use on this computer. Its data can't be shared.",
        false,
        true,
    ),
    src(
        "coinbase",
        "Coinbase",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Crypto prices in dollars and their history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "10 requests a second.",
        "For personal use and research. Its data can't be shared or used to build indices.",
        false,
        true,
    ),
    src(
        "kraken",
        "Kraken",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Crypto prices and recent history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "About 1 request a second.",
        "For personal use on this computer. Its data can't be shared.",
        false,
        true,
    ),
    src(
        "bitfinex",
        "Bitfinex",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Crypto prices and their history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "30 history requests a minute.",
        "For personal use on this computer. Its data can't be shared.",
        false,
        true,
    ),
    src(
        "gemini",
        "Gemini",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Crypto prices and their history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "120 requests a minute.",
        "For personal use on this computer. Its data can't be shared.",
        false,
        true,
    ),
    src(
        "hyperliquid",
        "Hyperliquid",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Crypto perpetual prices, history and open interest",
        "Crypto perpetuals",
        Timing::RealTime,
        "Free, no account",
        "A shared limit per minute, plenty for normal use.",
        "For personal use on this computer. Its data can't be shared.",
        false,
        true,
    ),
    src(
        "coingecko",
        "CoinGecko",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Market size, dominance and rankings of thousands of coins (breadth)",
        "Crypto aggregate",
        Timing::Delayed,
        "Free with a key; paid plans above",
        "100 requests a minute and 10,000 a month; one year of history.",
        "For non-commercial use, citing CoinGecko. Its data can't be shared.",
        true,
        false,
    ),
    src(
        "dexscreener",
        "DexScreener",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Search any token on decentralised exchanges: price, liquidity, volume and size",
        "Crypto DEX tokens, many chains",
        Timing::RealTime,
        "Free, no account",
        "300 searches a minute; no price history.",
        "For personal use. It doesn't allow storing its data, so it's only shown live.",
        false,
        true,
    ),
    src(
        "defillama",
        "DeFiLlama",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "Money held in DeFi, stablecoins, and the fees and revenue of protocols and chains, day by day",
        "Crypto DeFi, many chains and protocols",
        Timing::Delayed,
        "Free, no key; its Pro plan is paid",
        "No limit published; asked at most twice a day.",
        "For personal use, citing the source. Its data can't be shared or exported.",
        false,
        true,
    ),
    src(
        "coinmetrics",
        "Coin Metrics (Community)",
        Block::Crypto,
        &[Category::Crypto, Category::TradFi],
        CostClass::PaidWithFree,
        "Bitcoin and Ethereum on-chain, day by day: value against cost, active addresses, exchange flows and supply",
        "Bitcoin and Ethereum",
        Timing::Historical,
        "Free, no key; its Pro plan is paid",
        "10 requests every 6 seconds; asked at most twice a day.",
        "For non-commercial use, citing the source (CC BY-NC 4.0). Its data can't be shared or exported.",
        false,
        true,
    ),
    src(
        "bgeometrics",
        "BGeometrics (bitcoin-data.com)",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Where Bitcoin is in its cycle: MVRV, NUPL, SOPR, supply in profit, miners and hash rate",
        "Bitcoin",
        Timing::Historical,
        "Free with a key, no card; paid plans for more",
        "15 requests a day; the last 4 years, most series without the latest 7 days.",
        "For personal use, kept on this computer. Its data can't be shared, sold or exported.",
        true,
        true,
    ),
    src(
        "coinmarketcap",
        "CoinMarketCap",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Prices, market size and rankings of coins and exchanges; other sources already cover them here",
        "Crypto aggregate",
        Timing::Delayed,
        "Free with a key; paid from $29 a month",
        "15,000 credits a month (checked 2026-12-28).",
        "Its free plan only clearly allows storing data for a while, so nothing is kept from it.",
        true,
        false,
    ),
    src(
        "cryptoquant",
        "CryptoQuant",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Crypto derivatives, day by day: funding, open interest, liquidations and Bitcoin held by funds",
        "Bitcoin and Ethereum",
        Timing::Historical,
        "Free with a key; on-chain data is paid, about $99 a month",
        "10,000 credits a month and about the last 30 days; asked once a day (checked 2026-12-28).",
        "For non-commercial use, citing the source (CC BY-NC 4.0). Its data can't be shared or exported.",
        true,
        true,
    ),
    src(
        "dune",
        "Dune",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Community dashboards and your own queries on more than 100 blockchains",
        "100+ chains (EVM, Solana, Bitcoin)",
        Timing::Historical,
        "Free to look at on its website; its data needs a paid plan, from about $65 a month",
        "A free account can't download data (checked 2026-12-28).",
        "Under its paid plan's terms.",
        true,
        false,
    ),
    src(
        "coinglass",
        "CoinGlass",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Crypto derivatives across exchanges: open interest, funding, liquidations and ETF flows",
        "Crypto derivatives, many venues",
        Timing::Delayed,
        "Paid, from $35 a month",
        "30 requests a minute on its first plan (checked 2026-12-28).",
        "For personal use, citing the source. Its data can't be resold or copied in bulk.",
        true,
        false,
    ),
    src(
        "arkham",
        "Arkham",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Who is behind crypto wallets, and what they move",
        "Bitcoin, EVM chains, Solana and more",
        Timing::Delayed,
        "Paid; its trial is temporary and needs approval",
        "Charged by request (checked 2026-12-28).",
        "Business licence; its wallet labels are its own.",
        true,
        false,
    ),
    src(
        "glassnode",
        "Glassnode",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "On-chain metrics and indicators for Bitcoin, Ethereum and other large coins",
        "Bitcoin, Ethereum and majors",
        Timing::Delayed,
        "Paid, from about $49 a month",
        "Its first plan gives 14 days and 50 requests a day (checked 2026-12-28).",
        "For personal use on this computer. Its data can't be shared.",
        true,
        false,
    ),
    src(
        "blockworks",
        "Blockworks",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Its research and dashboards open in your browser with your free account; you can note values by hand",
        "Crypto assets, protocols, ETF",
        Timing::Delayed,
        "Free to read; Pro costs $4,500 a year",
        "Its data can't be downloaded for free (checked 2026-12-28).",
        "Nothing is copied from it. The values you note stay on this computer, marked as Blockworks.",
        true,
        false,
    ),
    src(
        "growthepie",
        "growthepie",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "How much Ethereum and its layer 2 networks are used: transactions, active addresses and fees, daily since 2020",
        "Ethereum and its networks",
        Timing::Scheduled,
        "Free, no key",
        "10 requests a minute. They plan a paid service in 2027 and access may change.",
        "For personal use, naming growthepie. Kept on this computer and left out of exports.",
        false,
        true,
    ),
    src(
        "fear-greed",
        "Crypto Fear & Greed",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "The mood of the crypto market in one number a day, from extreme fear (0) to extreme greed (100), since 2018",
        "Crypto sentiment",
        Timing::Scheduled,
        "Free, no key",
        "Asked four times a day at most.",
        "Free to use naming Alternative.me next to the figure. Kept on this computer and left out of exports.",
        false,
        true,
    ),
    src(
        "deribit",
        "Deribit DVOL",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "How much movement the options market expects from Bitcoin and Ethereum (DVOL volatility), daily since 2021",
        "Crypto options",
        Timing::Scheduled,
        "Free, no key",
        "Asked at most twice a day.",
        "For personal use, kept on this computer. Its data can't be shared or exported.",
        false,
        true,
    ),
    src(
        "coinalyze",
        "Coinalyze",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Crypto derivatives across exchanges: funding, open interest, liquidations and long/short ratio",
        "Crypto derivatives",
        Timing::Delayed,
        "Free with a key",
        "40 requests a minute (checked 2026-12-28).",
        "For personal use. Its data can't be exported.",
        true,
        false,
    ),
    src(
        "zerion",
        "Zerion API",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "What a crypto wallet holds, by its address",
        "Crypto wallets and DeFi",
        Timing::RealTime,
        "Free developer plan",
        "2,000 requests a day (checked 2026-12-28).",
        "Its data can't be stored, and the addresses you look up would be sent to Zerion.",
        true,
        false,
    ),
    src(
        "checkonchain",
        "Checkonchain",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Bitcoin on-chain charts on its website; Coin Metrics and BGeometrics cover them here",
        "Bitcoin on-chain",
        Timing::Delayed,
        "Paid subscription",
        "It has no data to connect to, only its website.",
        "Only to read on its website; nothing is copied.",
        true,
        false,
    ),
    src(
        "chainalysis",
        "Chainalysis",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Blockchain investigation and compliance for companies",
        "Crypto compliance",
        Timing::Delayed,
        "Paid, by company contract",
        "Not available to individuals.",
        "Paid licence only.",
        true,
        false,
    ),
    src(
        "yahoo",
        "Yahoo Finance (unofficial)",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::Free,
        "Prices and history of stocks, ETFs, currencies, indices and futures worldwide; not an official service",
        "US and world stocks, forex, indices",
        Timing::Delayed,
        "Free, no account",
        "Its limits aren't published, and it can stop answering.",
        "It has no official licence, so it's never the only source for something important.",
        false,
        true,
    ),
    src(
        "alpaca",
        "Alpaca",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::PaidWithFree,
        "US stock prices, live from one exchange (IEX); from all of them on its paid plan",
        "US stocks",
        Timing::RealTime,
        "Free account; all exchanges are a paid extra",
        "200 requests a minute.",
        "For personal use on this computer. Its data can't be shared.",
        true,
        true,
    ),
    src(
        "oanda",
        "OANDA",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::PaidWithFree,
        "Live currency, metal and index prices (CFDs)",
        "Forex, metals, indices CFDs",
        Timing::RealTime,
        "Free practice account; a real account for real prices",
        "120 requests a second.",
        "Under your account's terms, for personal use. Its data can't be shared.",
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
        "Needs an Upstox account",
        "You sign in again each morning.",
        "Under your account's terms, for personal use. Its data can't be shared.",
        true,
        true,
    ),
    src(
        "ibkr",
        "Interactive Brokers",
        Block::StocksForex,
        &[Category::TradFi, Category::Macro],
        CostClass::Paid,
        "Prices of the markets your account subscribes to; only to look at, no execution",
        "Stocks, futures, forex, bonds worldwide",
        Timing::RealTime,
        "Needs an account and its market-data subscriptions",
        "Its program (Client Portal) must be open and signed in on this computer.",
        "Under each exchange's licence, through your subscriptions. Its data can't be shared.",
        true,
        true,
    ),
    src(
        "twelvedata",
        "Twelve Data",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::PaidWithFree,
        "US stocks and ETFs, one price a day; indices through their ETFs (SPY, QQQ, DIA, IWM)",
        "US stocks and ETFs, daily",
        Timing::Historical,
        "Free with a key; paid plans above",
        "8 requests a minute and 800 a day.",
        "For personal use, kept on this computer. Its data can't be shared or exported.",
        true,
        true,
    ),
    src(
        "finnhub",
        "Finnhub",
        Block::StocksForex,
        &[Category::TradFi, Category::Crypto],
        CostClass::PaidWithFree,
        "US stock quotes, company profiles, earnings dates and basic accounts",
        "US stocks mainly",
        Timing::RealTime,
        "Free with a key; paid from about $50 a month",
        "60 requests a minute; price history is paid.",
        "For personal use on this computer. Its data can't be shared.",
        true,
        false,
    ),
    src(
        "massive",
        "Massive (formerly Polygon)",
        Block::StocksForex,
        &[Category::TradFi, Category::Crypto],
        CostClass::PaidWithFree,
        "US stocks and options at the close, splits and dividends",
        "US stocks and options",
        Timing::Historical,
        "Free with a key; paid from about $29 a month",
        "5 requests a minute and 2 years of history.",
        "For individuals; showing its data to others needs a business plan.",
        true,
        false,
    ),
    src(
        "eodhd",
        "EODHD",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::PaidWithFree,
        "European stocks and ETFs at the close, Madrid included; the IBEX 35 through its ETFs",
        "European exchanges, Madrid (.MC) included, daily",
        Timing::Historical,
        "Free with a key; paid plans above",
        "20 requests a day and 1 year of history.",
        "For non-commercial use, kept on this computer. Its data can't be shared or exported.",
        true,
        true,
    ),
    src(
        "fmp",
        "Financial Modeling Prep",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::PaidWithFree,
        "Company accounts, ratios and closing prices, mainly US",
        "US stocks mainly",
        Timing::Historical,
        "Free with a key; paid from about $29 a month",
        "250 requests a day, on some symbols.",
        "Showing or sharing its data needs a separate agreement.",
        true,
        false,
    ),
    src(
        "alphavantage",
        "Alpha Vantage",
        Block::StocksForex,
        &[Category::TradFi, Category::Crypto, Category::Macro],
        CostClass::PaidWithFree,
        "Daily prices of stocks, currencies and crypto, macro and news; kept in reserve",
        "US stocks, forex, crypto",
        Timing::Delayed,
        "Free with a key; paid plans above",
        "25 requests a day.",
        "For personal, non-commercial use.",
        true,
        false,
    ),
    src(
        "fred",
        "FRED",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "The US economy in 99 series: growth, jobs, inflation, rates, credit and housing, with their revisions",
        "US macro",
        Timing::Scheduled,
        "Free with a key",
        "120 requests a minute.",
        "Its terms aren't clear about keeping copies, so they stay on this computer, citing FRED, and are never shared or exported.",
        true,
        true,
    ),
    src(
        "fama-french",
        "Fama-French factors",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::Free,
        "Which kinds of shares are winning: small, cheap, profitable or rising ones, in the US and Europe",
        "US and European stocks",
        Timing::Scheduled,
        "Free, no key",
        "Monthly, about five weeks late.",
        "For your own charts only. Kept on this computer; its data can't be shared or exported.",
        false,
        true,
    ),
    src(
        "nyfed",
        "New York Fed",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "The Fed's interest rate day by day, and the probability of a US recession within 12 months, worked out here from the yield curve (not an official forecast)",
        "US rates and recession probability",
        Timing::Scheduled,
        "Free, no key",
        "The rate comes out once a day; the probability needs no requests.",
        "Free to use citing it: © Federal Reserve Bank of New York, under the Terms of Use at newyorkfed.org, which doesn't endorse this app.",
        false,
        true,
    ),
    src(
        "ice-move",
        "ICE BofA MOVE Index (manual/licensed only)",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Paid,
        "How much movement is expected in US government bonds (MOVE, the volatility index of bonds)",
        "US Treasury options volatility",
        Timing::Delayed,
        "Paid licence",
        "No free official way to get it, so nothing is shown.",
        "Showing or keeping it needs an ICE licence.",
        true,
        false,
    ),
    src(
        "cboe-putcall",
        "Cboe put/call ratios (manual/licensed only)",
        Block::Breadth,
        &[Category::TradFi, Category::Macro],
        CostClass::Paid,
        "Bearish against bullish options in the US (put/call ratio from Cboe)",
        "US options sentiment",
        Timing::Delayed,
        "Free to look at on its website; its data is paid",
        "Its free files end in 2019, so nothing is shown.",
        "Keeping or copying it needs Cboe's written permission.",
        true,
        false,
    ),
    src(
        "fred-calendar",
        "FRED release calendar",
        Block::Calendar,
        &[Category::Macro],
        CostClass::Free,
        "Calendar of upcoming US data: which day each figure comes out",
        "US macro",
        Timing::Scheduled,
        "Free with the same FRED key",
        "Gives the day, not the time.",
        "For personal use, citing the source. Its data can't be shared or exported.",
        true,
        true,
    ),
    src(
        "cftc-cot",
        "CFTC COT",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "How large speculators are positioned in 12 US futures: indices, bonds, currencies, Bitcoin, gold, oil and gas",
        "US futures (rates, FX, commodities, equity indices, bitcoin)",
        Timing::Scheduled,
        "Free, no key",
        "Weekly: Tuesday's positions, published on Friday.",
        "Public domain, citing the CFTC.",
        false,
        true,
    ),
    src(
        "us-treasury",
        "US Treasury",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "What the US pays to borrow at each term (yield curve), day by day, and expected inflation",
        "US rates and debt",
        Timing::Scheduled,
        "Free, no key",
        "Asked at most twice a day.",
        "Free to use and keep, citing the U.S. Department of the Treasury.",
        false,
        true,
    ),
    src(
        "fiscaldata",
        "Fiscal Data (US Treasury)",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "US public debt, the government's cash, its monthly income and spending, and its debt auctions",
        "US federal debt, cash, budget and auctions",
        Timing::Scheduled,
        "Free, no key",
        "Asked at most twice a day.",
        "Free to use and keep, citing the U.S. Department of the Treasury, Bureau of the Fiscal Service.",
        false,
        true,
    ),
    src(
        "cme-fedwatch",
        "CME FedWatch (manual only)",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Paid,
        "What the market expects the Fed to do at each meeting; opens on its website",
        "US rates",
        Timing::Delayed,
        "Free to look at with an account; its data is paid, from $25 a month",
        "It forbids automatic reading, so nothing is shown here.",
        "Only to read on its website; copying it needs CME's written permission.",
        true,
        false,
    ),
    src(
        "eia",
        "EIA",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Oil and gas prices, and weekly US oil stocks",
        "US and world energy, daily spot and weekly stocks",
        Timing::Scheduled,
        "Free with a key",
        "Stocks come out on Wednesdays.",
        "Public domain, citing the U.S. Energy Information Administration.",
        true,
        true,
    ),
    src(
        "imf",
        "IMF PCPS (commodity prices)",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Monthly world prices of metals and food: gold, copper, wheat, coffee and more",
        "World metals and agriculture, monthly",
        Timing::Scheduled,
        "Free, no key",
        "Monthly; bulk downloads aren't allowed.",
        "For personal use, citing the International Monetary Fund. Its data can't be shared or exported.",
        false,
        true,
    ),
    src(
        "finra",
        "FINRA",
        Block::StocksForex,
        &[Category::TradFi, Category::Macro],
        CostClass::Free,
        "Bets against US stocks (short interest) and trading outside exchanges",
        "US stocks and bonds",
        Timing::Historical,
        "Free with an account",
        "Arrives 2 to 4 weeks late.",
        "For personal use through its data service; its website's files can't be used to build a database.",
        false,
        false,
    ),
    src(
        "boe",
        "Bank of England",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "UK interest rates: Bank Rate, SONIA, government bonds, mortgages, plus money supply and bank reserves",
        "United Kingdom",
        Timing::Scheduled,
        "Free, no key",
        "Asked at most twice a day.",
        "Free to use and keep, citing the Bank of England.",
        false,
        true,
    ),
    src(
        "boc",
        "Bank of Canada",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Canada's interest rates, core inflation, central bank balance sheet and commodity index",
        "Canada",
        Timing::Scheduled,
        "Free, no key",
        "Asked at most twice a day.",
        "Free to use and keep, citing the Bank of Canada.",
        false,
        true,
    ),
    src(
        "boj",
        "Bank of Japan",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Japan's interest rates, money, producer prices, central bank balance sheet and the Tankan business survey",
        "Japan",
        Timing::Scheduled,
        "Free, no key",
        "The overnight rate twice a day at most, the rest every three days.",
        "For non-commercial use, naming the Bank of Japan. Kept on this computer and left out of exports.",
        false,
        true,
    ),
    src(
        "mof-japan",
        "Japan's Ministry of Finance",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Yields of Japan's government bonds from 1 to 40 years, daily since 1974",
        "Japan",
        Timing::Scheduled,
        "Free, no key",
        "Asked at most twice a day.",
        "Free to use and keep, citing the Ministry of Finance.",
        false,
        true,
    ),
    src(
        "ofr",
        "OFR Financial Stress Index",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "How much stress there is in the financial markets, day by day since 2000, and which markets cause it",
        "Global markets",
        Timing::Scheduled,
        "Free, no key",
        "Asked at most twice a day.",
        "Free to use and keep, citing the Office of Financial Research.",
        false,
        true,
    ),
    src(
        "ofr-monitors",
        "OFR hedge funds and repo",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "What US hedge funds own, owe and earn; overnight loans against bonds (repo), money market funds and failed deliveries",
        "United States",
        Timing::Scheduled,
        "Free, no key",
        "Repo daily; hedge funds each quarter, some three months late.",
        "Free to use and keep, citing the Office of Financial Research.",
        false,
        true,
    ),
    src(
        "gpr",
        "Geopolitical Risk Index",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "Risk of wars and tension between countries, measured from newspapers since 1985, worldwide and in 21 countries",
        "World and 21 countries",
        Timing::Scheduled,
        "Free, no key",
        "Asked at most twice a day; countries, every three days.",
        "Free to use, citing Caldara and Iacoviello (CC BY).",
        false,
        true,
    ),
    src(
        "epu",
        "Economic Policy Uncertainty",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "How unclear economic policy is, measured from newspapers, worldwide and in 20 countries",
        "World and 20 countries",
        Timing::Scheduled,
        "Free, no key",
        "Asked at most twice a day; countries, every three days.",
        "Free to use, citing PolicyUncertainty.com (CC BY 4.0).",
        false,
        true,
    ),
    src(
        "bis",
        "BIS statistics",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Private debt, house prices, currency strength and interest rates of the main countries",
        "Global macro (Spain, US, China, Japan, Germany, euro area)",
        Timing::Scheduled,
        "Free, no key",
        "Quarterly and monthly, published with a delay.",
        "Free to use and keep, citing the BIS.",
        false,
        true,
    ),
    src(
        "usda-psd",
        "USDA harvests (PSD)",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "World and US crops (wheat, corn, rice, soy, palm oil, sugar, coffee, cotton): how much is grown, used and left over, since 1960",
        "Agriculture",
        Timing::Scheduled,
        "Free, no key",
        "Renewed once a month, with the WASDE report.",
        "Free to use and keep, citing the USDA.",
        false,
        true,
    ),
    src(
        "world-bank",
        "World Bank WDI",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "Yearly figures by country, some since 1960: size of the stock market, growth, credit, reserves and trade",
        "Global macro, annual",
        Timing::Historical,
        "Free, no key",
        "Each year's figure comes out the summer after.",
        "Free to use and keep, citing the World Bank.",
        false,
        true,
    ),
    src(
        "oecd-cli",
        "OECD CLI",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "Early signs of where each economy is heading, month by month",
        "Global macro cycle",
        Timing::Scheduled,
        "Free, no key",
        "60 downloads an hour.",
        "Free to use citing the OECD, except figures from third parties.",
        false,
        true,
    ),
    src(
        "bls",
        "BLS",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "US jobs, wages and inflation from the office that measures them",
        "US macro",
        Timing::Scheduled,
        "Free, no key",
        "25 requests a day; one or two are used.",
        "Public domain, citing the BLS.",
        false,
        true,
    ),
    src(
        "bea",
        "BEA",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "US growth, consumer prices, income and saving from the office that measures them",
        "US macro",
        Timing::Scheduled,
        "Free with a key",
        "100 requests a minute; without revisions.",
        "Free to use and keep, citing the BEA.",
        true,
        false,
    ),
    src(
        "occ-putcall",
        "OCC put/call",
        Block::StocksForex,
        &[Category::TradFi],
        CostClass::Free,
        "Volume of US options, bearish against bullish, day by day",
        "US options",
        Timing::Scheduled,
        "Free, no key",
        "One request a day would be enough.",
        "Its terms contradict each other: personal use only, without sharing or exporting.",
        false,
        false,
    ),
    src(
        "ici-flows",
        "ICI fund/ETF flows",
        Block::StocksForex,
        &[Category::TradFi, Category::Macro],
        CostClass::PaidWithFree,
        "Money going in and out of US funds and ETFs, week by week",
        "US funds and ETFs",
        Timing::Scheduled,
        "Free weekly summary; the full figures are paid",
        "Estimates, revised later.",
        "It doesn't say whether its data can be kept: personal use only, without exporting.",
        false,
        false,
    ),
    src(
        "mempool-space",
        "mempool.space",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Free,
        "State of the Bitcoin network: fees, waiting transactions and mining difficulty",
        "Bitcoin network",
        Timing::RealTime,
        "Free, no key",
        "No limit published; no history of fees.",
        "It doesn't state a licence: personal use only, citing the source and without exporting.",
        false,
        false,
    ),
    src(
        "ecb",
        "ECB Data Portal",
        Block::Europe,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Official euro area rates, euribor, yield curves, money and credit, and the day's official exchange rates",
        "Euro area",
        Timing::Scheduled,
        "Free, no key",
        "No limit published; requests are spaced out.",
        "Free to use and keep, citing the ECB.",
        false,
        true,
    ),
    src(
        "eurostat",
        "Eurostat",
        Block::Europe,
        &[Category::Macro],
        CostClass::Free,
        "Inflation, activity, jobs, public accounts and house prices in the euro area and Spain",
        "Euro area and Spain",
        Timing::Scheduled,
        "Free, no key",
        "Updated twice a day.",
        "Free to use and keep, citing Eurostat.",
        false,
        true,
    ),
    src(
        "ine",
        "INE (Spain)",
        Block::Europe,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Spain: inflation, jobs, mortgages, home sales, house prices by region and rents by province",
        "Spain",
        Timing::Scheduled,
        "Free, no key",
        "No limit published; requests are spaced out.",
        "Free to use and keep, citing the INE.",
        false,
        true,
    ),
    src(
        "mivau",
        "MIVAU (Spain)",
        Block::Europe,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Appraised price of housing per m² in each Spanish province since 1995",
        "Spain",
        Timing::Scheduled,
        "Free, no key",
        "Quarterly. Appraisals, not sale prices.",
        "Free to use and keep, citing the ministry (CC BY 4.0).",
        false,
        true,
    ),
    src(
        "fhfa",
        "FHFA House Price Index",
        Block::MacroUs,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "House prices in each US state and its 100 largest cities since 1991",
        "United States",
        Timing::Scheduled,
        "Free, no key",
        "Quarterly; purchases only.",
        "Free to use and keep, citing the FHFA.",
        false,
        true,
    ),
    src(
        "bde",
        "Banco de España",
        Block::Europe,
        &[Category::Macro, Category::TradFi],
        CostClass::Free,
        "Share of bank loans not being repaid in Spain (non-performing loans)",
        "Spain and euro area",
        Timing::Scheduled,
        "Free, no key",
        "No limit published; requests are spaced out.",
        "Free to use and keep, citing the Banco de España (CC BY 4.0).",
        false,
        true,
    ),
    src(
        "cnmv",
        "CNMV (Spain)",
        Block::Europe,
        &[Category::TradFi, Category::Macro],
        CostClass::Free,
        "News headlines from Spanish listed companies, inside information included, and from the CNMV",
        "Spanish listed companies",
        Timing::Scheduled,
        "Free, no key",
        "Read every 15 minutes. It only gives the current day, so earlier days are those stored while the app was open.",
        "Free for private use; publishing must cite the CNMV without altering the text. Only headline, time and link are kept.",
        false,
        true,
    ),
    src(
        "fed-news",
        "Federal Reserve news",
        Block::MacroUs,
        &[Category::Macro],
        CostClass::Free,
        "News headlines from the US Federal Reserve: press releases and speeches",
        "United States",
        Timing::Scheduled,
        "Free, no key",
        "Read every 15 minutes.",
        "Public domain unless marked, citing the Federal Reserve. Only headline, time and link are kept.",
        false,
        true,
    ),
    src(
        "ecb-news",
        "ECB news",
        Block::Europe,
        &[Category::Macro],
        CostClass::Free,
        "News headlines from the European Central Bank: press releases, speeches and interviews",
        "Euro area",
        Timing::Scheduled,
        "Free, no key",
        "Read every 15 minutes.",
        "Free to use, citing the ECB. Only headline, time and link are kept.",
        false,
        true,
    ),
    src(
        "cnmv-accounts",
        "CNMV company reports",
        Block::Fundamentals,
        &[Category::TradFi],
        CostClass::Free,
        "Half-yearly accounts of 111 Spanish listed companies since 2016: revenue, profit, cash, debt and margins",
        "Spain, 111 listed companies, from 2016",
        Timing::Historical,
        "Free, no key",
        "Each report is downloaded once, when you open the company.",
        "Free for private use; publishing must cite the CNMV without altering the figures.",
        false,
        true,
    ),
    src(
        "sec",
        "SEC EDGAR",
        Block::Fundamentals,
        &[Category::TradFi],
        CostClass::Free,
        "Accounts of US listed companies: revenue, profit, cash, debt and margins",
        "US listed companies",
        Timing::Historical,
        "Free, no key; it asks for a contact email",
        "10 requests a second.",
        "Public filings; free to keep, citing the SEC.",
        false,
        true,
    ),
    src(
        "sec-form-d",
        "SEC Form D (private rounds)",
        Block::Fundamentals,
        &[Category::TradFi],
        CostClass::Free,
        "Money raised by private US companies and funds: who, how much and from how many investors",
        "US private companies and funds",
        Timing::Historical,
        "Free, no key; it asks for a contact email",
        "The last eight quarters. Without investors' names or valuations.",
        "Public filings; free to keep, citing the SEC.",
        false,
        true,
    ),
    src(
        "sosovalue",
        "SoSoValue (ETF flows)",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::PaidWithFree,
        "Money going in and out of Bitcoin and Ethereum ETFs",
        "US crypto ETF",
        Timing::Delayed,
        "Free with a key",
        "10,000 requests a month; only the last 30 days.",
        "Keeping its data needs its written permission, so nothing is stored.",
        true,
        false,
    ),
    src(
        "token-unlocks",
        "Token unlocks / vesting",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "When new tokens of each project come onto the market",
        "Crypto assets",
        Timing::Scheduled,
        "Paid, from about $69 a month",
        "Only to look at on its websites (checked 2026-12-28).",
        "Paid licence only.",
        true,
        false,
    ),
    src(
        "crypto-fundraising",
        "Crypto fundraising / M&A",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Funding rounds and acquisitions of crypto companies, with investors and valuations",
        "Crypto companies",
        Timing::Delayed,
        "Paid",
        "No free source gives investors and valuations.",
        "Paid licence only.",
        true,
        false,
    ),
    src(
        "farside-etf",
        "Farside Investors (ETF flows)",
        Block::Crypto,
        &[Category::Crypto],
        CostClass::Paid,
        "Money going in and out of each Bitcoin and Ethereum ETF, on its website",
        "US crypto ETF",
        Timing::Delayed,
        "Free to look at on its website",
        "It has no data to connect to, only its website.",
        "Only to read on its website; nothing is copied.",
        false,
        false,
    ),
    src(
        "breadth-local",
        "Local breadth",
        Block::Breadth,
        &[Category::TradFi, Category::Crypto],
        CostClass::Free,
        "How many stocks or coins rise with the market, how many are above their average and at yearly highs",
        "S&P 500, NIFTY 500 and top coins (the map's universes)",
        Timing::Delayed,
        "Free, computed on this computer",
        "Uses the prices already downloaded.",
        "An approximation from the map's stocks, not the exchanges' official figure. The prices keep their own licences.",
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
        self.matches_as(query, "")
    }

    /// The same, with what the screen says about it (its texts as
    /// translated) searched too.
    pub fn matches_as(&self, query: &str, shown: &str) -> bool {
        let needle = fold(query.trim());
        if needle.is_empty() {
            return true;
        }
        let hay = format!("{} {}", self.haystack(), fold(shown));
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
        assert_eq!(CATALOG.len(), 85);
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
            "usda-psd",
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
            "usda-psd",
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
        assert!(eod.licence.contains("can't be shared or exported"));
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
        assert!(td.licence.contains("can't be shared or exported"));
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
        assert!(fd.licence.contains("Free to use and keep"));
        let imf = source("imf").unwrap();
        assert!(imf.implemented && !imf.needs_key);
        assert_eq!(state(imf, false, None, 0, None), State::ReadyNoKey);
        assert!(matches!(state(imf, false, None, 0, Some("503")), State::Error { .. }));
        assert!(imf.licence.contains("can't be shared or exported"));
        // NY Fed: EFFR live plus the locally derived recession
        // probability; free, no key, attribution in the licence.
        let ny = source("nyfed").unwrap();
        assert!(ny.implemented && !ny.needs_key);
        assert!(ny.gives.contains("not an official forecast"));
        assert!(ny.gives.contains("worked out here"));
        assert!(ny.licence.contains("Federal Reserve Bank of New York"));
        assert_eq!(state(ny, false, None, 0, None), State::ReadyNoKey);
        // ICE MOVE and Cboe put/call: catalogued honestly, paid,
        // never implemented or connected without a licence /
        // written consent; nothing is stored.
        for (id, needle) in [("ice-move", "ICE licence"), ("cboe-putcall", "written permission")] {
            let s = source(id).unwrap();
            assert!(!s.implemented && s.cost_class == CostClass::Paid, "{id}");
            assert!(s.licence.contains(needle), "{id}: {}", s.licence);
            assert_eq!(
                state(s, true, Some(Ok(())), 999, None),
                State::NotImplemented { key_saved: true },
                "{id}"
            );
        }
        assert!(source("cboe-putcall").unwrap().limits.contains("2019"));
        assert!(source("ice-move").unwrap().limits.contains("nothing is shown"));
        let fw = source("cme-fedwatch").unwrap();
        assert!(!fw.implemented && fw.cost_class == CostClass::Paid);
        assert!(fw.limits.contains("forbids automatic reading"));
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
        assert!(source("dexscreener").unwrap().licence.contains("only shown live"));
        assert!(
            source("defillama")
                .unwrap()
                .licence
                .contains("can't be shared or exported")
        );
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
        assert!(cq.licence.contains("CC BY-NC 4.0") && cq.licence.contains("can't be shared or exported"));
        assert!(cq.limits.contains("30 days") && cq.cost.contains("on-chain data is paid"));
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
        assert!(source("coinmarketcap").unwrap().licence.contains("nothing is kept"));
        // COT, BIS and Deribit: implemented, no key, sync
        // state real; DVOL is personal-only with no export.
        for id in [
            "cftc-cot",
            "bis",
            "deribit",
            "fear-greed",
            "world-bank",
            "fama-french",
            "growthepie",
            "boj",
            "mof-japan",
            "usda-psd",
            "ofr-monitors",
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
        assert!(
            source("deribit")
                .unwrap()
                .licence
                .contains("can't be shared or exported")
        );
        // Queued honest rows: never connected, key or not.
        for id in [
            "coinalyze",
            "zerion",
            "checkonchain",
            "chainalysis",
            "mempool-space",
            "occ-putcall",
            "ici-flows",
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
        assert!(source("zerion").unwrap().licence.contains("sent to Zerion"));
        assert!(source("blockworks").unwrap().licence.contains("Nothing is copied"));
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
