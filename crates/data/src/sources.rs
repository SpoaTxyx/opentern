//! The data-source catalogue the app shows in Settings → Data
//! providers: every source that can feed the terminal, what it
//! gives (live, delayed, scheduled releases, history), which
//! markets, what it costs, its limits, whether it needs a key and
//! whether this build implements it. The connection state shown
//! beside each one is derived from local reality — a key in the
//! keychain, the last check, the last successful sync — never a
//! manual tick. See `docs/alternativas-y-datos.md` for the map.

use crate::provider::{self, Result, Shared};

/// Which block of the terminal a source feeds.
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
    /// What it gives, in one line.
    pub gives: &'static str,
    pub markets: &'static str,
    pub timing: Timing,
    pub cost: &'static str,
    pub limits: &'static str,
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
    gives: &'static str,
    markets: &'static str,
    timing: Timing,
    cost: &'static str,
    limits: &'static str,
    needs_key: bool,
    implemented: bool,
) -> Source {
    Source {
        id,
        name,
        block,
        gives,
        markets,
        timing,
        cost,
        limits,
        needs_key,
        implemented,
    }
}

pub const CATALOG: &[Source] = &[
    // Crypto: public exchange data, no key, each price is that
    // exchange's own.
    src(
        "binance",
        "Binance",
        Block::Crypto,
        "Spot and perpetual prices, history, order book, open interest; BTCUSDT 15m history stored locally (USDT, personal use)",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "Public rate limits by IP; history sync asks at most 2/second",
        false,
        true,
    ),
    src(
        "bybit",
        "Bybit",
        Block::Crypto,
        "Spot and perpetual prices and history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "Public rate limits by IP",
        false,
        true,
    ),
    src(
        "okx",
        "OKX",
        Block::Crypto,
        "Spot and perpetual prices, history, open interest",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "Public rate limits by IP",
        false,
        true,
    ),
    src(
        "coinbase",
        "Coinbase",
        Block::Crypto,
        "Spot prices and history; BTC-USD 15m history stored locally (USD, personal use)",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "10 requests/second public; history sync asks at most 2/second",
        false,
        true,
    ),
    src(
        "kraken",
        "Kraken",
        Block::Crypto,
        "Spot prices and recent history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "About 1 request/second public",
        false,
        true,
    ),
    src(
        "bitfinex",
        "Bitfinex",
        Block::Crypto,
        "Spot prices and history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "30 candle requests/minute",
        false,
        true,
    ),
    src(
        "gemini",
        "Gemini",
        Block::Crypto,
        "Spot prices and history",
        "Crypto",
        Timing::RealTime,
        "Free, no account",
        "120 requests/minute public",
        false,
        true,
    ),
    src(
        "hyperliquid",
        "Hyperliquid",
        Block::Crypto,
        "Perpetual prices, history, open interest",
        "Crypto perpetuals",
        Timing::RealTime,
        "Free, no account",
        "1,200 weight/minute",
        false,
        true,
    ),
    src(
        "coingecko",
        "CoinGecko",
        Block::Crypto,
        "Market cap, dominance, rankings across coins (breadth)",
        "Crypto aggregate",
        Timing::Delayed,
        "Free Demo key",
        "100 calls/minute, 10,000/month, 365 days of history; attribution required",
        true,
        false,
    ),
    // Stocks and forex.
    src(
        "yahoo",
        "Yahoo Finance (unofficial)",
        Block::StocksForex,
        "Stock/ETF/forex/index prices and history, labelled unofficial",
        "US and world stocks, forex, indices",
        Timing::Delayed,
        "Free, no account",
        "Unofficial: undocumented limits, may block",
        false,
        true,
    ),
    src(
        "alpaca",
        "Alpaca",
        Block::StocksForex,
        "US stock prices (free IEX feed; SIP with a paid plan)",
        "US stocks",
        Timing::RealTime,
        "Free account",
        "200 requests/minute on the free plan",
        true,
        true,
    ),
    src(
        "oanda",
        "OANDA",
        Block::StocksForex,
        "Forex and CFD prices (OANDA:EURUSD)",
        "Forex, metals, indices CFDs",
        Timing::RealTime,
        "Free practice account",
        "120 requests/second",
        true,
        true,
    ),
    src(
        "upstox",
        "Upstox",
        Block::StocksForex,
        "Indian stock prices",
        "NSE and BSE",
        Timing::RealTime,
        "Upstox account",
        "Token lasts until the next morning",
        true,
        true,
    ),
    src(
        "ibkr",
        "Interactive Brokers",
        Block::StocksForex,
        "Prices for the markets your account subscribes to, read-only research (no execution here)",
        "Stocks, futures, forex, bonds worldwide",
        Timing::RealTime,
        "IBKR account + market-data subscriptions",
        "Local Client Portal gateway must run and stay logged in",
        true,
        true,
    ),
    src(
        "twelvedata",
        "Twelve Data",
        Block::StocksForex,
        "US stocks/ETF, forex and crypto from one API",
        "US stocks, forex, crypto",
        Timing::RealTime,
        "Free Basic key",
        "8 credits/minute, 800/day; personal/internal use only on Basic",
        true,
        false,
    ),
    // Macro.
    src(
        "fred",
        "FRED",
        Block::MacroUs,
        "36 US cycle series with vintages in the local history database",
        "US macro",
        Timing::Scheduled,
        "Free key",
        "120 requests/minute",
        true,
        true,
    ),
    src(
        "nyfed",
        "New York Fed",
        Block::MacroUs,
        "Effective federal funds rate (NYFED:EFFR)",
        "US rates",
        Timing::Scheduled,
        "Free, no key",
        "Daily publication",
        false,
        true,
    ),
    src(
        "ecb",
        "ECB Data Portal",
        Block::Europe,
        "Official euro rates, €STR, AAA yield curve, EUR reference rates",
        "Euro area",
        Timing::Scheduled,
        "Free, no key",
        "No published limit; spaced requests, local cache",
        false,
        true,
    ),
    src(
        "eurostat",
        "Eurostat",
        Block::Europe,
        "HICP inflation, GDP growth, unemployment (euro area and Spain)",
        "Euro area and Spain",
        Timing::Scheduled,
        "Free, no key",
        "Datasets update twice a day",
        false,
        true,
    ),
    src(
        "sec",
        "SEC EDGAR",
        Block::Fundamentals,
        "Filed annual figures: revenue, profit, cash, debt, EPS, margins",
        "US listed companies",
        Timing::Historical,
        "Free, no key",
        "At most 10 requests/second, identified app",
        false,
        true,
    ),
    src(
        "fred-calendar",
        "FRED release calendar",
        Block::Calendar,
        "Upcoming US data publication dates (date only, no intraday hour)",
        "US macro",
        Timing::Scheduled,
        "Same free FRED key",
        "120 requests/minute shared with FRED",
        true,
        true,
    ),
    src(
        "breadth-local",
        "Local breadth (planned)",
        Block::Breadth,
        "Share of stocks above their average, new highs/lows from the heatmap universe",
        "US stocks",
        Timing::Delayed,
        "Free, computed on this computer",
        "As fresh as the prices already fetched",
        false,
        false,
    ),
];

pub fn source(id: &str) -> Option<&'static Source> {
    CATALOG.iter().find(|s| s.id == id)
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
/// worth counting and proves the key). Adapter not wired yet.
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
                !s.gives.is_empty() && !s.limits.is_empty() && !s.cost.is_empty(),
                "{}",
                s.id
            );
        }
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
        let ecb = source("ecb").unwrap();
        assert_eq!(state(ecb, false, None, 0, None), State::ReadyNoKey);
        assert!(matches!(state(ecb, false, None, 0, Some("503")), State::Error { .. }));
        // A saved key never makes an unwired adapter "connected".
        let cg = source("coingecko").unwrap();
        assert_eq!(
            state(cg, true, Some(Ok(())), 0, None),
            State::NotImplemented { key_saved: true }
        );
    }
}
