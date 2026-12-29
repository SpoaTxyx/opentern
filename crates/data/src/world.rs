//! The world at a glance: the main stock indices, rates, currencies,
//! commodities and coins on one board, with their change over every
//! period and a year of daily closes, for Research's front page and its
//! World page.
//!
//! Prices come from the same places as the charts a click opens: Yahoo's
//! spark (three requests) and Binance for the coins. Everything is
//! delayed or end of day as its source gives it; nothing is stored. The
//! rates' "price" is a yield in percent, so their change reads better in
//! basis points ([`Row::points`]).

use crate::overview::{self, PERIODS, Period};
use crate::provider::{self, Error, Result};
use opentern_core::Symbol;
use std::collections::HashMap;
use std::sync::Arc;

/// What a row is, in page order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Stocks,
    Rates,
    Currencies,
    Commodities,
    Crypto,
}

impl Class {
    pub const ALL: [Class; 5] = [
        Class::Stocks,
        Class::Rates,
        Class::Currencies,
        Class::Commodities,
        Class::Crypto,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Class::Stocks => "Stock markets",
            Class::Rates => "Rates and volatility",
            Class::Currencies => "Currencies",
            Class::Commodities => "Commodities",
            Class::Crypto => "Crypto",
        }
    }

    pub fn from_key(s: &str) -> Option<Class> {
        Some(match s {
            "stocks" => Class::Stocks,
            "rates" => Class::Rates,
            "currencies" => Class::Currencies,
            "commodities" => Class::Commodities,
            "crypto" => Class::Crypto,
            _ => return None,
        })
    }
}

/// What's on the board: our symbol ids and a short name (a key in the
/// interface's catalogs).
pub const LIST: &[(Class, &str, &str)] = &[
    (Class::Stocks, "SP:SPX", "S&P 500"),
    (Class::Stocks, "NASDAQ:NDX", "Nasdaq 100"),
    (Class::Stocks, "DJ:DJI", "Dow Jones"),
    (Class::Stocks, "TVC:RUT", "Russell 2000"),
    (Class::Stocks, "TVC:SX5E", "Euro Stoxx 50"),
    (Class::Stocks, "YAHOO:^IBEX", "IBEX 35"),
    (Class::Stocks, "XETR:DAX", "DAX"),
    (Class::Stocks, "TVC:CAC40", "CAC 40"),
    (Class::Stocks, "TVC:UKX", "FTSE 100"),
    (Class::Stocks, "SIX:SMI", "SMI"),
    (Class::Stocks, "TVC:NI225", "Nikkei 225"),
    (Class::Stocks, "TVC:HSI", "Hang Seng"),
    (Class::Stocks, "SSE:000001", "Shanghai"),
    (Class::Stocks, "TVC:KOSPI", "KOSPI"),
    (Class::Stocks, "TWSE:TAIEX", "Taiwan"),
    (Class::Stocks, "NSE:NIFTY", "Nifty 50"),
    (Class::Stocks, "ASX:XJO", "ASX 200"),
    (Class::Stocks, "TSX:TSX", "TSX"),
    (Class::Stocks, "BMFBOVESPA:IBOV", "Ibovespa"),
    (Class::Rates, "TVC:US03MY", "US 3 months"),
    (Class::Rates, "TVC:US05Y", "US 5 years"),
    (Class::Rates, "TVC:US10Y", "US 10 years"),
    (Class::Rates, "TVC:US30Y", "US 30 years"),
    (Class::Rates, "CBOE:VIX", "VIX"),
    (Class::Currencies, "TVC:DXY", "Dollar index"),
    (Class::Currencies, "FX:EURUSD", "EUR/USD"),
    (Class::Currencies, "FX:GBPUSD", "GBP/USD"),
    (Class::Currencies, "FX:USDJPY", "USD/JPY"),
    (Class::Currencies, "FX:USDCHF", "USD/CHF"),
    (Class::Currencies, "FX:USDCNY", "USD/CNY"),
    (Class::Currencies, "FX:AUDUSD", "AUD/USD"),
    (Class::Currencies, "FX:USDMXN", "USD/MXN"),
    (Class::Currencies, "FX:EURGBP", "EUR/GBP"),
    (Class::Currencies, "FX:EURJPY", "EUR/JPY"),
    (Class::Currencies, "FX:EURCHF", "EUR/CHF"),
    (Class::Commodities, "COMEX:GC1!", "Gold"),
    (Class::Commodities, "COMEX:SI1!", "Silver"),
    (Class::Commodities, "COMEX:HG1!", "Copper"),
    (Class::Commodities, "NYMEX:PL1!", "Platinum"),
    (Class::Commodities, "ICEEUR:BRN1!", "Brent"),
    (Class::Commodities, "NYMEX:CL1!", "WTI"),
    (Class::Commodities, "NYMEX:NG1!", "Natural gas"),
    (Class::Commodities, "CBOT:ZW1!", "Wheat"),
    (Class::Commodities, "CBOT:ZC1!", "Corn"),
    (Class::Crypto, "BINANCE:BTCUSDT", "Bitcoin"),
    (Class::Crypto, "BINANCE:ETHUSDT", "Ethereum"),
    (Class::Crypto, "BINANCE:SOLUSDT", "Solana"),
    (Class::Crypto, "BINANCE:BNBUSDT", "BNB"),
    (Class::Crypto, "BINANCE:XRPUSDT", "XRP"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub class: Class,
    pub symbol: Symbol,
    pub name: &'static str,
    pub last: f64,
    /// Percent change per `Period` (by `Period::index`); NaN when unknown.
    pub change: [f64; PERIODS],
    /// Daily closes over about the last 13 months, oldest first, as (bar
    /// time in Unix seconds, close).
    pub history: Arc<[(i64, f32)]>,
}

impl Row {
    pub fn change(&self, p: Period) -> f64 {
        self.change[p.index()]
    }

    /// Whether the price is a yield in percent.
    pub fn is_yield(&self) -> bool {
        self.symbol.currency == "%"
    }

    /// The change in percentage points (what a yield moved), NaN when
    /// unknown.
    pub fn points(&self, p: Period) -> f64 {
        let c = self.change(p) / 100.0;
        if c > -1.0 {
            self.last - self.last / (1.0 + c)
        } else {
            f64::NAN
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct World {
    /// In `LIST` order; one that didn't come is left out.
    pub rows: Vec<Row>,
    /// Unix ms.
    pub at: i64,
    pub demo: bool,
}

impl World {
    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.symbol.id == id)
    }

    /// Fills what didn't come this time (one source busy, the other not)
    /// with the board before, and takes that one's time, so an older price
    /// never passes for a new one. Not from a board over a day old. Whether
    /// anything was filled.
    pub fn fill_from(&mut self, before: &World) -> bool {
        if before.demo != self.demo || self.at - before.at > 86_400_000 {
            return false;
        }
        let gone: Vec<Row> = before
            .rows
            .iter()
            .filter(|r| self.row(&r.symbol.id).is_none())
            .cloned()
            .collect();
        if gone.is_empty() {
            return false;
        }
        self.rows.extend(gone);
        self.rows.sort_by_key(|r| LIST.iter().position(|x| x.1 == r.symbol.id));
        self.at = before.at;
        true
    }
}

/// Where the last price sits between a year's lowest and highest close,
/// 0 to 1; None with under 200 closes in the last 52 weeks (the same
/// demand the breadth's 52-week extremes make) or a flat year.
pub fn year_place(history: &[(i64, f32)], last: f64) -> Option<f64> {
    let from = history.last()?.0 - 364 * 86_400;
    let year = history.iter().filter(|(t, _)| *t >= from).map(|(_, c)| *c as f64);
    let (mut lo, mut hi, mut n) = (last, last, 0);
    for c in year {
        lo = lo.min(c);
        hi = hi.max(c);
        n += 1;
    }
    (n >= 200 && hi > lo).then(|| (last - lo) / (hi - lo))
}

/// The symbol a click opens: as the app lists it where it does, so the
/// chart, its hours and its ticks are the usual ones.
fn symbol(class: Class, id: &str, name: &str) -> Symbol {
    let listed = opentern_core::indices()
        .into_iter()
        .chain(opentern_core::commodities())
        .chain(opentern_core::starter_watchlist())
        .find(|s| s.id == id);
    if let Some(s) = listed {
        return s;
    }
    let ticker = id.split_once(':').map_or(id, |x| x.1);
    let (kind, currency, tick) = match class {
        // Not in the app's own index list: the id search gives it.
        Class::Stocks => (opentern_core::AssetKind::Index, "EUR", 0.1),
        Class::Crypto => (opentern_core::AssetKind::Crypto, "USDT", 0.0001),
        _ => {
            let quote = ticker.get(3..).unwrap_or("USD");
            let tick = if quote == "JPY" { 0.001 } else { 0.00001 };
            (opentern_core::AssetKind::Forex, quote, tick)
        }
    };
    Symbol {
        id: id.into(),
        description: name.into(),
        kind,
        currency: currency.into(),
        tick_size: tick,
        min_qty: 0.0,
        timezone: if class == Class::Stocks { "Europe/Madrid" } else { "UTC" }.into(),
    }
}

/// The whole board. Fails only when nothing came at all.
pub fn world(demo: bool) -> Result<World> {
    let at = provider::now_ms();
    let now_s = at / 1000;
    if demo {
        return Ok(made_up(at));
    }
    let of = |crypto: bool| LIST.iter().filter(move |x| (x.0 == Class::Crypto) == crypto);
    let tickers: Vec<String> = of(false).map(|x| crate::yahoo::ticker(x.1)).collect();
    let pairs: Vec<String> = of(true)
        .filter_map(|x| x.1.strip_prefix("BINANCE:").map(str::to_string))
        .collect();
    let (sparks, closes, days) = std::thread::scope(|s| {
        let coins = s.spawn(|| (overview::binance_closes(&pairs), overview::binance_days(&pairs)));
        let sparks = overview::sparks(&tickers, "2y");
        let (closes, days) = coins.join().unwrap_or_default();
        (sparks, closes, days)
    });
    let rows: Vec<Row> = LIST
        .iter()
        .filter_map(|&(class, id, name)| {
            let (last, change, history) = match class {
                Class::Crypto => coin(id.strip_prefix("BINANCE:")?, &closes, &days, now_s)?,
                _ => from_spark(sparks.get(&crate::yahoo::ticker(id))?, now_s)?,
            };
            Some(Row {
                class,
                symbol: symbol(class, id, name),
                name,
                last,
                change,
                history,
            })
        })
        .collect();
    if rows.is_empty() {
        return Err(Error::Bad("No prices came this time.".into()));
    }
    Ok(World { rows, at, demo: false })
}

type Line = (f64, [f64; PERIODS], Arc<[(i64, f32)]>);

/// The regular session's price against the closes before it; the day is
/// Yahoo's own, since a future's bars skip sessions and change contract.
fn from_spark(s: &overview::Spark, now_s: i64) -> Option<Line> {
    let last = s.regular;
    if !(last.is_finite() && last > 0.0) {
        return None;
    }
    let change = overview::changes(&s.times, &s.closes, last, s.day, now_s);
    Some((last, change, overview::history(&s.times, &s.closes)))
}

/// A coin: its day from the UTC open, as its watchlist row, the rest
/// from daily closes.
fn coin(
    pair: &str,
    closes: &HashMap<String, (Vec<i64>, Vec<f64>)>,
    days: &HashMap<String, (f64, f64)>,
    now_s: i64,
) -> Option<Line> {
    let (open, last) = *days.get(pair)?;
    let day = (last / open - 1.0) * 100.0;
    let (times, bars) = closes.get(pair).cloned().unwrap_or_default();
    let mut change = overview::changes(&times, &bars, last, Some(day), now_s);
    if bars.is_empty() {
        change = [f64::NAN; PERIODS];
        change[Period::Day.index()] = day;
    }
    Some((last, change, overview::history(&times, &bars)))
}

/// Made-up numbers for demo mode and tests: a steady walk per symbol.
fn made_up(at: i64) -> World {
    let now_s = at / 1000;
    let start = |id: &str| match id {
        "SP:SPX" => 6900.0,
        "NASDAQ:NDX" => 25500.0,
        "YAHOO:^IBEX" => 16900.0,
        "TVC:US03MY" => 3.6,
        "TVC:US05Y" => 3.8,
        "TVC:US10Y" => 4.2,
        "TVC:US30Y" => 4.8,
        "CBOE:VIX" => 17.0,
        "COMEX:GC1!" => 4300.0,
        "BINANCE:BTCUSDT" => 91000.0,
        "BINANCE:ETHUSDT" => 3100.0,
        "FX:USDJPY" | "FX:EURJPY" => 156.0,
        _ if id.starts_with("FX:") => 1.1,
        _ => 80.0 + overview::unit(id, 3) * 400.0,
    };
    let rows = LIST
        .iter()
        .map(|&(class, id, name)| {
            let step = match class {
                Class::Currencies => 0.008,
                Class::Crypto => 0.05,
                _ => 0.022,
            };
            let last = start(id);
            let n = 280;
            let drift = (overview::unit(id, 7) - 0.42) * 0.06;
            let mut closes = vec![0.0; n];
            let mut v = last;
            for i in (0..n).rev() {
                closes[i] = v;
                v = (v * (1.0 - (overview::unit(id, 100 + i as u64) - 0.5 + drift) * step)).max(1e-6);
            }
            let times: Vec<i64> = (0..n as i64)
                .map(|i| now_s - (n as i64 - 1 - i) * 86_400 * 7 / 5)
                .collect();
            Row {
                class,
                symbol: symbol(class, id, name),
                name,
                last,
                change: overview::changes(&times, &closes, last, None, now_s),
                history: overview::history(&times, &closes),
            }
        })
        .collect();
    World { rows, at, demo: true }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_has_a_real_symbol() {
        let mut seen = std::collections::HashSet::new();
        for &(class, id, name) in LIST {
            assert!(seen.insert(id), "{id} is there twice");
            let s = symbol(class, id, name);
            assert_eq!(s.id, id);
            assert!(s.tick_size > 0.0);
            // Yahoo knows it by another name than ours, or the id would be
            // asked as it is and never answer.
            if class != Class::Crypto {
                let t = crate::yahoo::ticker(id);
                assert!(t.contains(['^', '=', '.']), "{id} → {t}");
            }
        }
        assert_eq!(crate::yahoo::ticker("YAHOO:^IBEX"), "^IBEX");
    }

    #[test]
    fn a_yield_moves_in_points() {
        let w = world(true).unwrap();
        assert_eq!(w.rows.len(), LIST.len());
        let mut r = w.row("TVC:US10Y").unwrap().clone();
        assert!(r.is_yield());
        assert!(!w.row("CBOE:VIX").unwrap().is_yield());
        r.last = 4.2;
        r.change[Period::Day.index()] = (4.2 / 4.0 - 1.0) * 100.0;
        assert!((r.points(Period::Day) - 0.2).abs() < 1e-9);
        r.change[Period::Day.index()] = f64::NAN;
        assert!(r.points(Period::Day).is_nan());
    }

    #[test]
    fn a_spark_and_a_coin_measure_like_their_charts() {
        const D: i64 = 86_400;
        let now = 1_798_500_000;
        let times: Vec<i64> = (0..10).map(|i| now - (9 - i) * D).collect();
        let closes: Vec<f64> = (0..10).map(|i| 100.0 + i as f64).collect();
        let s = overview::Spark {
            // An after-hours trade doesn't move the board.
            price: 150.0,
            regular: 109.0,
            times: times.clone(),
            closes: closes.clone(),
            day: None,
        };
        let (last, change, h) = from_spark(&s, now).unwrap();
        assert_eq!(last, 109.0);
        assert!((change[Period::Day.index()] - (109.0 / 108.0 - 1.0) * 100.0).abs() < 1e-9);
        assert!(change[Period::Year.index()].is_nan(), "ten days don't make a year");
        assert_eq!(h.len(), 10);
        // A coin with no daily closes still has its day.
        let days = HashMap::from([("BTCUSDT".to_string(), (100.0, 110.0))]);
        let (last, change, h) = coin("BTCUSDT", &HashMap::new(), &days, now).unwrap();
        assert_eq!(last, 110.0);
        assert!((change[0] - 10.0).abs() < 1e-9 && change[1].is_nan() && h.is_empty());
        assert!(coin("NOPE", &HashMap::new(), &days, now).is_none());
    }

    #[test]
    fn the_place_in_the_year_needs_a_year() {
        const D: i64 = 86_400;
        let h: Vec<(i64, f32)> = (0..260).map(|i| (i * D * 7 / 5, 100.0 + (i % 101) as f32)).collect();
        assert_eq!(year_place(&h, 150.0), Some(0.5));
        assert_eq!(year_place(&h, 200.0), Some(1.0));
        assert_eq!(year_place(&h[..50], 150.0), None);
        assert_eq!(year_place(&[], 1.0), None);
    }
}
