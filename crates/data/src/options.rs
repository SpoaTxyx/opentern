//! Bitcoin's and Ether's options as they stand now, from Deribit, where
//! most of them trade: every contract's open interest, volume and implied
//! volatility in one request (`public/get_book_summary_by_currency`, no
//! key; read against the live service 2026-12-29).
//!
//! Deribit's data is for personal use, so nothing here is written to the
//! disk. Deribit receives the IP and the coin asked for.
//!
//! What's worked out here:
//! - Max pain: the price at which the contracts expiring that day would
//!   pay their holders least.
//! - Volatility at the money: between the two strikes around the
//!   expiry's forward price.
//! - Skew: the volatility of the put with a delta of −0.25 less that of
//!   the call with 0.25. Above 0, protection against falls costs more.

use crate::provider::{Error, Result, Shared};
use serde_json::Value;
use std::collections::BTreeMap;

const DAY_MS: f64 = 86_400_000.0;
const YEAR: f64 = 365.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Coin {
    Btc,
    Eth,
}

impl Coin {
    pub fn code(self) -> &'static str {
        match self {
            Coin::Btc => "BTC",
            Coin::Eth => "ETH",
        }
    }
}

/// One contract.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contract {
    /// When it expires (ms).
    pub expiry: i64,
    pub strike: f64,
    pub call: bool,
    /// Open, in coins.
    pub open: f64,
    /// Traded in the last 24 hours, in coins.
    pub volume: f64,
    /// Implied volatility, as a share (0.5 = 50 %).
    pub iv: Option<f64>,
    /// The future its price is reckoned from.
    pub forward: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub coin: Coin,
    /// The coin's price now, in dollars.
    pub spot: f64,
    pub at: i64,
    pub contracts: Vec<Contract>,
}

/// One expiry's figures. Amounts in coins.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Expiry {
    pub at: i64,
    pub calls: f64,
    pub puts: f64,
    pub volume: f64,
    pub max_pain: Option<f64>,
    pub atm: Option<f64>,
    pub skew: Option<f64>,
}

impl Expiry {
    /// Years left.
    pub fn years(&self, now: i64) -> f64 {
        ((self.at - now) as f64 / DAY_MS / YEAR).max(0.0)
    }

    /// How far the price is expected to go by then, up or down, as a
    /// share: one standard deviation.
    pub fn swing(&self, now: i64) -> Option<f64> {
        Some(self.atm? * self.years(now).sqrt())
    }
}

/// `BTC-25JUN27-150000-P` → (expiry, strike, call).
fn name(s: &str) -> Option<(i64, f64, bool)> {
    let mut p = s.split('-').skip(1);
    let (date, strike, side) = (p.next()?, p.next()?, p.next()?);
    let split = date.find(|c: char| c.is_ascii_alphabetic())?;
    let day: i8 = date[..split].parse().ok()?;
    let month = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ]
    .iter()
    .position(|m| date.get(split..split + 3) == Some(*m))? as i8
        + 1;
    let year: i16 = date.get(split + 3..)?.parse().ok()?;
    // They expire at 08:00 UTC.
    let at = jiff::civil::Date::new(2000 + year, month, day)
        .ok()?
        .at(8, 0, 0, 0)
        .to_zoned(jiff::tz::TimeZone::UTC)
        .ok()?;
    let call = match side {
        "C" => true,
        "P" => false,
        _ => return None,
    };
    Some((at.timestamp().as_millisecond(), strike.parse().ok()?, call))
}

pub fn parse(v: &Value, coin: Coin, now: i64) -> Option<Chain> {
    let rows = v["result"].as_array()?;
    let num = |r: &Value, k: &str| r[k].as_f64().filter(|x| x.is_finite());
    let contracts: Vec<Contract> = rows
        .iter()
        .filter_map(|r| {
            let (expiry, strike, call) = name(r["instrument_name"].as_str()?)?;
            (expiry > now).then_some(Contract {
                expiry,
                strike,
                call,
                open: num(r, "open_interest").unwrap_or(0.0),
                volume: num(r, "volume").unwrap_or(0.0),
                iv: num(r, "mark_iv").filter(|x| *x > 0.0).map(|x| x / 100.0),
                forward: num(r, "underlying_price")?,
            })
        })
        .collect();
    let spot = rows.iter().find_map(|r| num(r, "estimated_delivery_price"))?;
    (!contracts.is_empty() && spot > 0.0).then_some(Chain {
        coin,
        spot,
        at: now,
        contracts,
    })
}

pub fn fetch(coin: Coin) -> Result<Chain> {
    let url = format!(
        "https://www.deribit.com/api/v2/public/get_book_summary_by_currency?currency={}&kind=option",
        coin.code()
    );
    let v = crate::provider::get_json(&Shared, &url)?;
    parse(&v, coin, crate::provider_now_ms()).ok_or_else(|| Error::Bad("Deribit answered with no options.".into()))
}

/// The normal distribution's area below `x` (Abramowitz and Stegun
/// 26.2.17, good to seven decimals).
fn below(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.231_641_9 * x.abs());
    let d = (-x * x / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt();
    let poly =
        t * (0.319_381_530 + t * (-0.356_563_782 + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    let up = d * poly;
    if x >= 0.0 { 1.0 - up } else { up }
}

/// How much the option moves for each dollar of its future (no interest:
/// Deribit's are priced off the future).
fn delta(c: &Contract, years: f64) -> Option<f64> {
    let iv = c.iv?;
    let sd = iv * years.sqrt();
    (sd > 0.0 && c.strike > 0.0).then(|| {
        let d1 = (c.forward / c.strike).ln() / sd + sd / 2.0;
        if c.call { below(d1) } else { below(d1) - 1.0 }
    })
}

/// `y` at `x` along points sorted by `x`; None outside them.
fn between(p: &[(f64, f64)], x: f64) -> Option<f64> {
    let i = p.partition_point(|q| q.0 < x);
    let b = p.get(i)?;
    if b.0 == x {
        return Some(b.1);
    }
    let a = p.get(i.checked_sub(1)?)?;
    Some(a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0))
}

/// The strike where the contracts pay their holders least.
pub fn max_pain<'a>(of: impl Iterator<Item = &'a Contract> + Clone) -> Option<f64> {
    let mut strikes: Vec<f64> = of.clone().map(|c| c.strike).collect();
    strikes.sort_by(f64::total_cmp);
    strikes.dedup();
    if of.clone().all(|c| c.open <= 0.0) {
        return None;
    }
    let pays = |at: f64| -> f64 {
        of.clone()
            .map(|c| c.open * if c.call { at - c.strike } else { c.strike - at }.max(0.0))
            .sum()
    };
    strikes.into_iter().min_by(|a, b| pays(*a).total_cmp(&pays(*b)))
}

impl Chain {
    /// The contracts of one expiry, or of all.
    pub fn of(&self, expiry: Option<i64>) -> impl Iterator<Item = &Contract> + Clone {
        self.contracts
            .iter()
            .filter(move |c| expiry.is_none_or(|e| c.expiry == e))
    }

    /// Volatility by strike of one expiry, from the contracts out of the
    /// money, which are the ones that trade.
    pub fn smile(&self, expiry: i64) -> Vec<(f64, f64)> {
        let mut v: Vec<(f64, f64)> = self
            .of(Some(expiry))
            .filter(|c| c.call == (c.strike >= c.forward))
            .filter_map(|c| Some((c.strike, c.iv?)))
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    }

    /// Open calls and puts at each strike.
    pub fn strikes(&self, expiry: Option<i64>) -> Vec<(f64, f64, f64)> {
        let mut m: BTreeMap<u64, (f64, f64)> = BTreeMap::new();
        for c in self.of(expiry) {
            let e = m.entry(c.strike.to_bits()).or_default();
            *if c.call { &mut e.0 } else { &mut e.1 } += c.open;
        }
        m.into_iter().map(|(k, (c, p))| (f64::from_bits(k), c, p)).collect()
    }

    /// Each expiry, soonest first.
    pub fn expiries(&self) -> Vec<Expiry> {
        let mut days: Vec<i64> = self.contracts.iter().map(|c| c.expiry).collect();
        days.sort_unstable();
        days.dedup();
        days.into_iter()
            .map(|at| {
                let of = self.of(Some(at));
                let mut e = Expiry {
                    at,
                    max_pain: max_pain(of.clone()),
                    ..Default::default()
                };
                for c in of.clone() {
                    *if c.call { &mut e.calls } else { &mut e.puts } += c.open;
                    e.volume += c.volume;
                }
                if let Some(f) = of.clone().next().map(|c| c.forward) {
                    e.atm = between(&self.smile(at), f);
                }
                let years = e.years(self.at);
                let wing = |call: bool, want: f64| {
                    let mut p: Vec<(f64, f64)> = of
                        .clone()
                        .filter(|c| c.call == call)
                        .filter_map(|c| Some((delta(c, years)?, c.iv?)))
                        .collect();
                    p.sort_by(|a, b| a.0.total_cmp(&b.0));
                    between(&p, want)
                };
                e.skew = wing(false, -0.25).zip(wing(true, 0.25)).map(|(p, c)| p - c);
                e
            })
            .collect()
    }
}

/// The volatility at the money for a term of `days`, between the expiries
/// around it (by variance, as it adds up over time).
pub fn at_term(e: &[Expiry], now: i64, days: f64) -> Option<f64> {
    let t = days / YEAR;
    let p: Vec<(f64, f64)> = e
        .iter()
        .filter_map(|e| Some((e.years(now), e.atm?.powi(2) * e.years(now))))
        .collect();
    Some((between(&p, t)? / t).sqrt())
}

/// Made-up options for demo mode.
pub fn demo(coin: Coin, spot: f64, now: i64) -> Chain {
    let day = DAY_MS as i64;
    let today = now.div_euclid(day);
    let step = match coin {
        Coin::Btc => 5_000.0,
        Coin::Eth => 200.0,
    };
    let middle = (spot / step).round();
    let mut contracts = Vec::new();
    for (k, days) in [1, 3, 10, 31, 59, 87, 178, 269, 360].into_iter().enumerate() {
        let expiry = (today + days) * day + day / 3;
        let years = days as f64 / YEAR;
        let forward = spot * (1.0 + 0.05 * years);
        let term = 0.42 + 0.1 * years.sqrt();
        for i in -8i32..=12 {
            let strike = (middle + f64::from(i)) * step;
            if strike <= 0.0 {
                continue;
            }
            let x = (strike / forward).ln();
            let iv = term - 0.12 * x + 0.5 * x * x;
            for call in [true, false] {
                let far = f64::from(i) - if call { 3.0 } else { -2.0 };
                let open = (900.0 + 350.0 * ((k * 7 + i.unsigned_abs() as usize * 3) % 5) as f64)
                    * (-far * far / 18.0).exp()
                    * if k % 3 == 0 { 1.6 } else { 0.7 };
                contracts.push(Contract {
                    expiry,
                    strike,
                    call,
                    open,
                    volume: open * 0.06,
                    iv: Some(iv),
                    forward,
                });
            }
        }
    }
    Chain {
        coin,
        spot,
        at: now,
        contracts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: i64 = 1_798_514_843_334;

    #[test]
    fn reads_deribits_summary() {
        let row = |n: &str| {
            json!({"instrument_name": n, "open_interest": 1.1, "volume": 0.0, "mark_iv": 66.7,
                   "underlying_price": 49786.95, "estimated_delivery_price": 48872.93})
        };
        let v = json!({"result": [row("BTC-25JUN27-150000-P"), row("BTC-1JAN20-1000-C"), row("odd")]});
        let c = parse(&v, Coin::Btc, NOW).unwrap();
        assert_eq!((c.spot, c.contracts.len()), (48872.93, 1));
        let o = c.contracts[0];
        assert_eq!((o.strike, o.call, o.iv), (150_000.0, false, Some(0.667)));
        // 25 June 2027, 08:00 UTC.
        assert_eq!(o.expiry, 1_813_910_400_000);
        assert!(parse(&json!({"result": []}), Coin::Btc, NOW).is_none());
    }

    #[test]
    fn max_pain_pays_least() {
        let c = |strike, call, open| Contract {
            expiry: NOW + 1,
            strike,
            call,
            open,
            volume: 0.0,
            iv: None,
            forward: 100.0,
        };
        // At 100: the call at 90 pays 10. At 90: the put at 100 pays 3 × 10.
        let v = [c(90.0, true, 1.0), c(100.0, false, 3.0), c(120.0, true, 5.0)];
        assert_eq!(max_pain(v.iter()), Some(100.0));
        assert_eq!(max_pain([c(90.0, true, 0.0)].iter()), None);
    }

    #[test]
    fn volatility_at_the_money_and_its_skew() {
        assert!((below(1.96) - 0.975).abs() < 1e-4 && (below(-1.96) - 0.025).abs() < 1e-4);
        let c = demo(Coin::Btc, 50_000.0, NOW);
        let e = c.expiries();
        assert_eq!(e.len(), 9);
        let month = &e[3];
        // As the made-up smile was drawn: 42 % and a bit more with time.
        assert!((month.atm.unwrap() - 0.449).abs() < 0.01, "{:?}", month.atm);
        assert!(month.skew.unwrap() > 0.0);
        let t = at_term(&e, NOW, 30.0).unwrap();
        assert!((t - 0.449).abs() < 0.01, "{t}");
        assert_eq!(at_term(&e, NOW, 4000.0), None);
        let all: f64 = c.strikes(None).iter().map(|s| s.1 + s.2).sum();
        let sum: f64 = e.iter().map(|e| e.calls + e.puts).sum();
        assert!((all - sum).abs() < 1e-6);
    }
}
