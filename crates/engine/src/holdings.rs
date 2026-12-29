//! The person's own portfolio, worked out from the purchases and sales
//! they type in: positions, gains, how the whole has done and where its
//! risk is. Everything ends in one base currency, each trade at its own
//! day's exchange rate.
//!
//! - Sales take the oldest units first (FIFO).
//! - The return is time-weighted: money going in or out isn't a gain. Of
//!   a day's trades, purchases count from its start and sales until its
//!   end.
//! - Dividends, interest and cash aren't in it.

use opentern_core::Symbol;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A purchase (`qty` above 0) or a sale (below), at a price in the
/// symbol's own currency.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trade {
    pub id: u64,
    pub symbol: Symbol,
    /// Days since 1970.
    pub day: i64,
    pub qty: f64,
    pub price: f64,
    #[serde(default)]
    pub fee: f64,
}

/// What a currency is worth in the base one on a day.
pub type Rate<'a> = &'a dyn Fn(&str, i64) -> Option<f64>;

/// Daily closes, oldest first, by day.
pub type Closes = Vec<(i64, f64)>;

#[derive(Clone, Debug, PartialEq)]
pub struct Position {
    pub symbol: Symbol,
    pub qty: f64,
    /// Paid per unit still held, fees in, in its own currency.
    pub avg: f64,
    /// The same units' cost in the base currency.
    pub cost: f64,
    /// Made on what was sold, in the base currency.
    pub realised: f64,
}

/// What's held is counted as none under this many units.
const DUST: f64 = 1e-9;

/// In the order they happened; on one day, purchases first.
fn ordered(trades: &[Trade]) -> Vec<&Trade> {
    let mut v: Vec<&Trade> = trades.iter().collect();
    v.sort_by_key(|t| (t.day, t.qty < 0.0, t.id));
    v
}

/// Whether some sale is of more than was held by then.
pub fn oversold(trades: &[Trade]) -> bool {
    let mut held: HashMap<&str, f64> = HashMap::new();
    ordered(trades).into_iter().any(|t| {
        let q = held.entry(&t.symbol.id).or_default();
        *q += t.qty;
        *q < -DUST
    })
}

/// Every symbol traded, the ones sold out included (`qty` 0). None when a
/// trade's exchange rate isn't known.
pub fn positions(trades: &[Trade], rate: Rate) -> Option<Vec<Position>> {
    struct Lot {
        qty: f64,
        own: f64,
        base: f64,
    }
    let mut lots: BTreeMap<&str, (Vec<Lot>, f64, &Symbol)> = BTreeMap::new();
    for t in ordered(trades) {
        let fx = rate(&t.symbol.currency, t.day)?;
        let e = lots.entry(&t.symbol.id).or_insert_with(|| (Vec::new(), 0.0, &t.symbol));
        if t.qty > 0.0 {
            let own = t.price + t.fee / t.qty;
            e.0.push(Lot {
                qty: t.qty,
                own,
                base: own * fx,
            });
            continue;
        }
        let mut left = -t.qty;
        let got = (t.price - t.fee / left) * fx;
        while left > DUST {
            let Some(l) = e.0.first_mut() else { break };
            let q = l.qty.min(left);
            e.1 += q * (got - l.base);
            l.qty -= q;
            left -= q;
            if l.qty <= DUST {
                e.0.remove(0);
            }
        }
    }
    Some(
        lots.into_values()
            .map(|(lots, realised, symbol)| {
                let qty: f64 = lots.iter().map(|l| l.qty).sum();
                let own: f64 = lots.iter().map(|l| l.qty * l.own).sum();
                Position {
                    symbol: symbol.clone(),
                    qty,
                    avg: if qty > 0.0 { own / qty } else { 0.0 },
                    cost: lots.iter().map(|l| l.qty * l.base).sum(),
                    realised,
                }
            })
            .collect(),
    )
}

/// One day of the whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub day: i64,
    pub value: f64,
    /// Put in by then, less what was taken out.
    pub put_in: f64,
    /// The time-weighted return so far, from 1.
    pub index: f64,
    /// What the same money, moved on the same days, would be worth in the
    /// benchmark; None where it can't be known.
    pub bench: Option<f64>,
}

/// The last close on or before a day.
pub fn at(c: &Closes, day: i64) -> Option<f64> {
    let i = c.partition_point(|x| x.0 <= day);
    Some(c.get(i.checked_sub(1)?)?.1)
}

/// The whole, day by day, from the first trade. `closes` by symbol id, in
/// its own currency; `bench` in the base one. None while something is
/// missing: a symbol without closes or a currency without a rate.
pub fn curve(
    trades: &[Trade],
    closes: &HashMap<String, Closes>,
    rate: Rate,
    bench: Option<&Closes>,
) -> Option<Vec<Point>> {
    let all = ordered(trades);
    let first = all.first()?.day;
    let mut days: BTreeSet<i64> = all.iter().map(|t| t.day).collect();
    for t in &all {
        let c = closes.get(&t.symbol.id)?;
        days.extend(c.iter().map(|x| x.0).filter(|d| *d >= first));
    }
    let mut held: BTreeMap<&str, (f64, &Trade)> = BTreeMap::new();
    let mut next = all.iter().peekable();
    let (mut put_in, mut index, mut before) = (0.0, 1.0, 0.0);
    let mut units = Some(0.0);
    let mut out = Vec::with_capacity(days.len());
    for day in days {
        let (mut inflow, mut outflow) = (0.0, 0.0);
        while let Some(t) = next.next_if(|t| t.day <= day) {
            let fx = rate(&t.symbol.currency, t.day)?;
            if t.qty > 0.0 {
                inflow += (t.qty * t.price + t.fee) * fx;
            } else {
                outflow += (-t.qty * t.price - t.fee) * fx;
            }
            let h = held.entry(&t.symbol.id).or_insert((0.0, t));
            h.0 = (h.0 + t.qty).max(0.0);
            h.1 = t;
        }
        let mut value = 0.0;
        for (id, (qty, last)) in &held {
            if *qty <= DUST {
                continue;
            }
            // Bought before its closes start: what was paid stands in.
            let px = at(&closes[*id], day).unwrap_or(last.price);
            value += qty * px * rate(&last.symbol.currency, day)?;
        }
        let start = before + inflow;
        if start > 0.0 {
            index *= (value + outflow) / start;
        }
        put_in += inflow - outflow;
        let price = bench.and_then(|b| at(b, day)).filter(|p| *p > 0.0);
        units = units.zip(price).map(|(u, p)| (u + (inflow - outflow) / p).max(0.0));
        out.push(Point {
            day,
            value,
            put_in,
            index,
            bench: units.zip(price).map(|(u, p)| u * p),
        });
        before = value;
    }
    Some(out)
}

/// The yearly rate that turns the money moved into today's value: what
/// the person's own timing earned. `flows` are (day, put in; taken out
/// below 0). None under a month, or without an answer.
pub fn yearly(flows: &[(i64, f64)], value: f64, day: i64) -> Option<f64> {
    let first = flows.iter().map(|f| f.0).min()?;
    if day - first < 30 {
        return None;
    }
    let end = |r: f64| -> f64 {
        flows
            .iter()
            .map(|(d, a)| a * (1.0 + r).powf((day - d) as f64 / 365.0))
            .sum::<f64>()
            - value
    };
    let (mut lo, mut hi) = (-0.9999, 100.0);
    if !(end(lo) < 0.0 && end(hi) > 0.0) {
        return None;
    }
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        if end(mid) < 0.0 { lo = mid } else { hi = mid }
    }
    Some((lo + hi) / 2.0)
}

/// Swings and falls of the whole, from its time-weighted return.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Risk {
    /// Standard deviation of the daily returns, per year.
    pub volatility: f64,
    /// The deepest fall from a high, as a share of it (0 to 1).
    pub fall: f64,
}

/// None under a month of days.
pub fn risk(c: &[Point]) -> Option<Risk> {
    let (first, last) = (c.first()?, c.last()?);
    if c.len() < 21 || last.day - first.day < 28 {
        return None;
    }
    let r: Vec<f64> = c
        .windows(2)
        .filter(|w| w[0].index > 0.0)
        .map(|w| w[1].index / w[0].index - 1.0)
        .collect();
    let per_year = r.len() as f64 * 365.0 / (last.day - first.day) as f64;
    let (mut high, mut fall) = (0.0f64, 0.0f64);
    for p in c {
        high = high.max(p.index);
        fall = fall.max(1.0 - p.index / high);
    }
    Some(Risk {
        volatility: variance(&r)?.sqrt() * per_year.sqrt(),
        fall,
    })
}

fn covariance(a: &[f64], b: &[f64]) -> Option<f64> {
    let n = a.len().min(b.len());
    if n < 2 {
        return None;
    }
    let mean = |v: &[f64]| v[..n].iter().sum::<f64>() / n as f64;
    let (ma, mb) = (mean(a), mean(b));
    Some((0..n).map(|i| (a[i] - ma) * (b[i] - mb)).sum::<f64>() / (n - 1) as f64)
}

fn variance(a: &[f64]) -> Option<f64> {
    covariance(a, a)
}

/// Where the risk of what's held today is: each holding's share of the
/// whole's swings over the last year (they add up to 1; one that moves
/// against the rest is below 0), and the whole's beta against `bench`.
/// `held` is (value, closes), everything in the base currency.
pub fn shares(held: &[(f64, Closes)], bench: Option<&Closes>, day: i64) -> Option<(Vec<f64>, Option<f64>)> {
    let total: f64 = held.iter().map(|h| h.0).sum();
    // The days all of them have closed since a year ago.
    let start = held
        .iter()
        .map(|(_, c)| c.first().map(|x| x.0))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max()?
        .max(day - 365);
    // Days when the one that trades least does: a coin's weekends would
    // count as still days for the stocks.
    let least = held
        .iter()
        .map(|(_, c)| c.iter().filter(|x| x.0 >= start).map(|x| x.0).collect::<Vec<_>>())
        .min_by_key(Vec::len)?;
    if total <= 0.0 || least.len() < 40 {
        return None;
    }
    let moves = |c: &Closes| -> Option<Vec<f64>> {
        least
            .windows(2)
            .map(|w| Some(at(c, w[1])? / at(c, w[0])? - 1.0))
            .collect()
    };
    let each: Vec<Vec<f64>> = held
        .iter()
        .map(|(v, c)| Some(moves(c)?.into_iter().map(|r| r * v / total).collect()))
        .collect::<Option<_>>()?;
    let whole: Vec<f64> = (0..least.len() - 1).map(|i| each.iter().map(|e| e[i]).sum()).collect();
    let var = variance(&whole).filter(|v| *v > 0.0)?;
    let shares = each
        .iter()
        .map(|e| Some(covariance(e, &whole)? / var))
        .collect::<Option<_>>()?;
    let beta = bench.and_then(moves).and_then(|b| {
        let v = variance(&b).filter(|v| *v > 0.0)?;
        Some(covariance(&whole, &b)? / v)
    });
    Some((shares, beta))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trade(id: u64, symbol: &str, currency: &str, day: i64, qty: f64, price: f64, fee: f64) -> Trade {
        let mut symbol = Symbol::bare(symbol);
        symbol.currency = currency.into();
        Trade {
            id,
            symbol,
            day,
            qty,
            price,
            fee,
        }
    }

    fn euros(c: &str, day: i64) -> Option<f64> {
        match c {
            "EUR" => Some(1.0),
            // The dollar goes from 0.8 to 0.9 euros on day 10.
            "USD" => Some(if day < 10 { 0.8 } else { 0.9 }),
            _ => None,
        }
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }

    #[test]
    fn sales_take_the_oldest_units_at_each_days_rate() {
        let t = [
            trade(1, "NYSE:A", "USD", 1, 10.0, 100.0, 10.0),
            trade(2, "NYSE:A", "USD", 12, 10.0, 200.0, 0.0),
            trade(3, "NYSE:A", "USD", 20, -15.0, 220.0, 0.0),
        ];
        let p = &positions(&t, &euros).unwrap()[0];
        near(p.qty, 5.0);
        near(p.avg, 200.0);
        near(p.cost, 900.0);
        // 10 × (198 − 80.8) + 5 × (198 − 180).
        near(p.realised, 1172.0 + 90.0);
        assert!(!oversold(&t));
        assert!(oversold(&[trade(1, "NYSE:A", "USD", 1, -1.0, 1.0, 0.0)]));
        assert!(positions(&[trade(1, "X:B", "ZZZ", 1, 1.0, 1.0, 0.0)], &euros).is_none());
    }

    #[test]
    fn money_going_in_is_not_a_gain() {
        let t = [
            trade(1, "NYSE:A", "EUR", 0, 1.0, 100.0, 0.0),
            trade(2, "NYSE:A", "EUR", 1, 1.0, 110.0, 0.0),
            trade(3, "NYSE:A", "EUR", 3, -2.0, 121.0, 0.0),
        ];
        let closes = HashMap::from([(
            "NYSE:A".to_string(),
            vec![(0, 100.0), (1, 110.0), (2, 110.0), (3, 121.0), (4, 500.0)],
        )]);
        let bench = vec![(-5, 50.0), (3, 100.0)];
        let c = curve(&t, &closes, &euros, Some(&bench)).unwrap();
        assert_eq!(c.len(), 5);
        near(c[0].index, 1.0);
        // The second unit at 110 counts from the day's start, and so
        // halves nothing: 220 / (100 + 110).
        near(c[1].index, 220.0 / 210.0);
        near(c[3].index, 220.0 / 210.0 * 1.1);
        // Sold out: nothing moves any more.
        near(c[4].index, c[3].index);
        near(c[4].value, 0.0);
        near(c[3].put_in, -32.0);
        // 210 at 50 are 4.2 units; 242 taken out at 100.
        near(c[2].bench.unwrap(), 210.0);
        near(c[3].bench.unwrap(), 420.0 - 242.0);
    }

    #[test]
    fn a_years_rate_from_the_money_moved() {
        near((yearly(&[(0, 100.0)], 110.0, 365).unwrap() * 1e6).round(), 1e5);
        assert_eq!(yearly(&[(0, 100.0)], 110.0, 10), None);
        assert!(yearly(&[(0, 100.0)], 0.0, 365).is_none());
    }

    #[test]
    fn risk_shares_add_up() {
        let wave = |k: f64| -> Closes { (0..200).map(|d| (d, 100.0 + k * ((d % 7) as f64 - 3.0))).collect() };
        let flat: Closes = (0..200).map(|d| (d, 100.0)).collect();
        let (s, beta) = shares(&[(50.0, wave(1.0)), (50.0, flat)], Some(&wave(1.0)), 199).unwrap();
        near(s[0], 1.0);
        near(s[1], 0.0);
        near(beta.unwrap(), 0.5);
        assert!(shares(&[(0.0, wave(1.0))], None, 199).is_none());
        let c: Vec<Point> = (0..40)
            .map(|d| Point {
                day: d,
                value: 1.0,
                put_in: 1.0,
                index: if d == 20 { 0.75 } else { 1.0 },
                bench: None,
            })
            .collect();
        near(risk(&c).unwrap().fall, 0.25);
    }
}
