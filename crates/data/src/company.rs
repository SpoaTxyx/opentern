//! A company's accounts over the years, from the filings it sent to the
//! SEC (`companyfacts`: every figure tagged in every 10-K, 10-Q, 20-F and
//! 40-F since about 2009). US companies report under US GAAP; foreign
//! ones listed there (Santander, BBVA, Telefónica, ASML) under IFRS, in
//! their own currency, usually once a year.
//!
//! How the figures are read:
//!
//! - A period is told by its own start and end, never by the filing's
//!   `fy`/`fp`: those name the report, which also carries the figures of
//!   earlier years.
//! - Of several filings with the same period the latest one counts, so a
//!   restated year shows as restated.
//! - Companies change tags over time; each line tries its tags in order
//!   and fills a period from the first that has it.
//! - The fourth quarter isn't filed on its own. It is worked out as the
//!   year minus its other three quarters, only when all three are there.
//!   Cash flows are filed as running totals and are split the same way.
//!   Earnings per share and share counts don't add up that way, so the
//!   fourth quarter has none.
//! - What isn't there stays empty.
//!
//! The parsed accounts are kept as one small file per company in the data
//! folder (the filings are public domain) and asked for again after a
//! day. Privacy: the SEC receives the IP, the company asked for and the
//! contact the user chose to give, if any.

use crate::provider::{Error, Result};
use crate::transform::{days, parse_date};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A line of the accounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Revenue,
    GrossProfit,
    OperatingIncome,
    NetIncome,
    Eps,
    Shares,
    Research,
    OperatingCash,
    Capex,
    Dividends,
    Buybacks,
    Assets,
    CurrentAssets,
    Cash,
    Liabilities,
    CurrentLiabilities,
    LongDebt,
    Equity,
}

/// How a line is measured.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Over a period, adding up to the year.
    Flow,
    /// Over a period, not adding up (per share, average shares).
    Rate,
    /// On a day.
    Stock,
}

impl Item {
    pub const ALL: [Item; 18] = [
        Item::Revenue,
        Item::GrossProfit,
        Item::OperatingIncome,
        Item::NetIncome,
        Item::Eps,
        Item::Shares,
        Item::Research,
        Item::OperatingCash,
        Item::Capex,
        Item::Dividends,
        Item::Buybacks,
        Item::Assets,
        Item::CurrentAssets,
        Item::Cash,
        Item::Liabilities,
        Item::CurrentLiabilities,
        Item::LongDebt,
        Item::Equity,
    ];

    fn shape(self) -> Shape {
        match self {
            Item::Eps | Item::Shares => Shape::Rate,
            Item::Assets
            | Item::CurrentAssets
            | Item::Cash
            | Item::Liabilities
            | Item::CurrentLiabilities
            | Item::LongDebt
            | Item::Equity => Shape::Stock,
            _ => Shape::Flow,
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Item::Revenue => "revenue",
            Item::GrossProfit => "gross_profit",
            Item::OperatingIncome => "operating_income",
            Item::NetIncome => "net_income",
            Item::Eps => "eps",
            Item::Shares => "shares",
            Item::Research => "research",
            Item::OperatingCash => "operating_cash",
            Item::Capex => "capex",
            Item::Dividends => "dividends",
            Item::Buybacks => "buybacks",
            Item::Assets => "assets",
            Item::CurrentAssets => "current_assets",
            Item::Cash => "cash",
            Item::Liabilities => "liabilities",
            Item::CurrentLiabilities => "current_liabilities",
            Item::LongDebt => "long_debt",
            Item::Equity => "equity",
        }
    }

    pub(crate) fn from_key(s: &str) -> Option<Item> {
        Item::ALL.into_iter().find(|i| i.key() == s)
    }

    /// The tags that carry the line, best first.
    pub(crate) fn tags(self, ifrs: bool) -> &'static [&'static str] {
        match (self, ifrs) {
            (Item::Revenue, false) => &[
                "RevenueFromContractWithCustomerExcludingAssessedTax",
                "Revenues",
                "RevenuesNetOfInterestExpense",
                "SalesRevenueNet",
                "RevenueFromContractWithCustomerIncludingAssessedTax",
                "SalesRevenueGoodsNet",
            ],
            (Item::Revenue, true) => &["Revenue", "RevenueFromContractsWithCustomers"],
            (Item::GrossProfit, _) => &["GrossProfit"],
            (Item::OperatingIncome, false) => &["OperatingIncomeLoss"],
            (Item::OperatingIncome, true) => &["ProfitLossFromOperatingActivities"],
            (Item::NetIncome, false) => &[
                "NetIncomeLoss",
                "NetIncomeLossAvailableToCommonStockholdersBasic",
                "ProfitLoss",
            ],
            (Item::NetIncome, true) => &["ProfitLossAttributableToOwnersOfParent", "ProfitLoss"],
            (Item::Eps, false) => &[
                "EarningsPerShareDiluted",
                "EarningsPerShareBasicAndDiluted",
                "EarningsPerShareBasic",
            ],
            (Item::Eps, true) => &["DilutedEarningsLossPerShare", "BasicEarningsLossPerShare"],
            (Item::Shares, false) => &[
                "WeightedAverageNumberOfDilutedSharesOutstanding",
                "WeightedAverageNumberOfSharesOutstandingBasic",
            ],
            (Item::Shares, true) => &["AdjustedWeightedAverageShares", "WeightedAverageShares"],
            (Item::Research, false) => &["ResearchAndDevelopmentExpense"],
            (Item::Research, true) => &["ResearchAndDevelopmentExpense"],
            (Item::OperatingCash, false) => &[
                "NetCashProvidedByUsedInOperatingActivities",
                "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
            ],
            (Item::OperatingCash, true) => &["CashFlowsFromUsedInOperatingActivities"],
            (Item::Capex, false) => &[
                "PaymentsToAcquirePropertyPlantAndEquipment",
                "PaymentsToAcquireProductiveAssets",
            ],
            (Item::Capex, true) => &["PurchaseOfPropertyPlantAndEquipmentClassifiedAsInvestingActivities"],
            (Item::Dividends, false) => &["PaymentsOfDividendsCommonStock", "PaymentsOfDividends"],
            (Item::Dividends, true) => &["DividendsPaidClassifiedAsFinancingActivities"],
            (Item::Buybacks, false) => &["PaymentsForRepurchaseOfCommonStock"],
            (Item::Buybacks, true) => &["PaymentsToAcquireOrRedeemEntitysShares"],
            (Item::Assets, _) => &["Assets"],
            (Item::CurrentAssets, false) => &["AssetsCurrent"],
            (Item::CurrentAssets, true) => &["CurrentAssets"],
            (Item::Cash, false) => &[
                "CashAndCashEquivalentsAtCarryingValue",
                "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                "CashAndDueFromBanks",
            ],
            (Item::Cash, true) => &["CashAndCashEquivalents"],
            (Item::Liabilities, _) => &["Liabilities"],
            (Item::CurrentLiabilities, false) => &["LiabilitiesCurrent"],
            (Item::CurrentLiabilities, true) => &["CurrentLiabilities"],
            (Item::LongDebt, false) => &["LongTermDebtNoncurrent", "LongTermDebt"],
            (Item::LongDebt, true) => &["LongtermBorrowings", "NoncurrentPortionOfNoncurrentBorrowings"],
            (Item::Equity, false) => &[
                "StockholdersEquity",
                "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest",
            ],
            (Item::Equity, true) => &["EquityAttributableToOwnersOfParent", "Equity"],
        }
    }
}

/// One closed year or quarter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Period {
    /// Its last day (`YYYY-MM-DD`).
    pub end: String,
    pub values: BTreeMap<Item, f64>,
}

impl Period {
    pub fn get(&self, i: Item) -> Option<f64> {
        self.values.get(&i).copied()
    }

    fn over(&self, a: Item, b: Item) -> Option<f64> {
        let (a, b) = (self.get(a)?, self.get(b)?);
        (b > 0.0).then_some(a / b)
    }

    /// Cash from operations less what was spent on plant and equipment.
    pub fn free_cash(&self) -> Option<f64> {
        Some(self.get(Item::OperatingCash)? - self.get(Item::Capex)?)
    }

    pub fn gross_margin(&self) -> Option<f64> {
        self.over(Item::GrossProfit, Item::Revenue)
    }

    pub fn operating_margin(&self) -> Option<f64> {
        self.over(Item::OperatingIncome, Item::Revenue)
    }

    pub fn net_margin(&self) -> Option<f64> {
        self.over(Item::NetIncome, Item::Revenue)
    }

    pub fn return_on_equity(&self) -> Option<f64> {
        self.over(Item::NetIncome, Item::Equity)
    }

    pub fn current_ratio(&self) -> Option<f64> {
        self.over(Item::CurrentAssets, Item::CurrentLiabilities)
    }

    pub fn debt_to_equity(&self) -> Option<f64> {
        self.over(Item::LongDebt, Item::Equity)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Company {
    pub cik: u64,
    pub ticker: String,
    pub name: String,
    /// The accounts' currency ("USD", "EUR").
    pub currency: String,
    /// Closed years, oldest first.
    pub years: Vec<Period>,
    /// Closed quarters, oldest first; empty for those that only file years.
    pub quarters: Vec<Period>,
    /// `quarters` holds half-years: Spanish companies report twice a year.
    pub halves: bool,
    /// When it was downloaded (ms).
    pub fetched_at: i64,
}

impl Company {
    /// The last four quarters added up (or two halves), when the newest
    /// are really one year: what a price is compared with.
    pub fn trailing(&self, i: Item) -> Option<f64> {
        if self.halves {
            let h = self.quarters.last_chunk::<2>()?;
            let span = days(parse_date(&h[1].end)?) - days(parse_date(&h[0].end)?);
            return (170..=190).contains(&span).then(|| h.iter().map(|p| p.get(i)).sum())?;
        }
        let q = self.quarters.last_chunk::<4>()?;
        let span = days(parse_date(&q[3].end)?) - days(parse_date(&q[0].end)?);
        if !(260..=290).contains(&span) {
            return None;
        }
        q.iter().map(|p| p.get(i)).sum()
    }
}

/// One figure as filed.
struct Fact {
    start: Option<i64>,
    end: i64,
    value: f64,
    filed: i64,
}

fn facts(rows: &Value) -> Vec<Fact> {
    let day = |v: &Value| v.as_str().and_then(parse_date).map(days);
    rows.as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            r["form"].as_str().is_some_and(|f| {
                ["10-K", "10-Q", "20-F", "40-F", "10-KT"]
                    .iter()
                    .any(|k| f.starts_with(k))
            })
        })
        .filter_map(|r| {
            Some(Fact {
                start: day(&r["start"]),
                end: day(&r["end"])?,
                value: r["val"].as_f64()?,
                filed: day(&r["filed"]).unwrap_or(0),
            })
        })
        .collect()
}

/// Values by length and end: `(start, end) → value`, the latest filing's.
type Spans = BTreeMap<(i64, i64), f64>;

fn spans(facts: Vec<Fact>) -> Spans {
    let mut best: BTreeMap<(i64, i64), (i64, f64)> = BTreeMap::new();
    for f in facts {
        // A balance is on a day: it spans nothing.
        let k = (f.start.unwrap_or(f.end), f.end);
        let e = best.entry(k).or_insert((f.filed, f.value));
        if f.filed >= e.0 {
            *e = (f.filed, f.value);
        }
    }
    best.into_iter().map(|(k, (_, v))| (k, v)).collect()
}

const YEAR: std::ops::RangeInclusive<i64> = 350..=380;
const QUARTER: std::ops::RangeInclusive<i64> = 80..=100;
/// Fiscal quarters end within days of each other from one tag to the next.
const NEAR: i64 = 6;

/// The quarter ending each day, from the quarters filed and from the
/// differences between running totals that started the same day.
fn quarters(s: &Spans, adds_up: bool) -> BTreeMap<i64, f64> {
    let mut out: BTreeMap<i64, f64> = s
        .iter()
        .filter(|((a, b), _)| QUARTER.contains(&(b - a)))
        .map(|((_, b), v)| (*b, *v))
        .collect();
    if !adds_up {
        return out;
    }
    let near = |m: &BTreeMap<i64, f64>, d: i64| m.range(d - NEAR..=d + NEAR).next().is_some();
    // Six months minus three, nine minus six, the year minus nine.
    for ((a, b), v) in s {
        if near(&out, *b) || b - a <= *QUARTER.end() {
            continue;
        }
        let before = s
            .range((*a, *a)..(*a, *b))
            .find(|((_, e), _)| QUARTER.contains(&(b - e)))
            .map(|(_, v)| *v);
        if let Some(p) = before {
            out.insert(*b, v - p);
        }
    }
    // The year minus its three quarters, where no running total helps.
    for ((a, b), v) in s.iter().filter(|((a, b), _)| YEAR.contains(&(b - a))) {
        if near(&out, *b) {
            continue;
        }
        let three: Vec<f64> = out.range(a + 60..b - 60).map(|(_, v)| *v).collect();
        if three.len() == 3 {
            out.insert(*b, v - three.iter().sum::<f64>());
        }
    }
    out
}

pub(crate) fn date_text(day: i64) -> String {
    jiff::civil::date(1970, 1, 1)
        .checked_add(jiff::Span::new().days(day))
        .map(|d| d.to_string())
        .unwrap_or_default()
}

/// The currency most of the accounts are in.
fn currency(tax: &Value) -> Option<String> {
    let mut n: BTreeMap<&str, usize> = BTreeMap::new();
    for tag in [
        "Assets",
        "NetIncomeLoss",
        "ProfitLoss",
        "Revenue",
        "Revenues",
        "Equity",
        "StockholdersEquity",
    ] {
        for (unit, rows) in tax[tag]["units"].as_object().into_iter().flatten() {
            if unit.len() == 3 {
                *n.entry(unit).or_default() += rows.as_array().map_or(0, Vec::len);
            }
        }
    }
    n.into_iter().max_by_key(|x| x.1).map(|x| x.0.to_string())
}

/// Reads a `companyfacts` reply. `None` when it has no accounts.
pub fn parse(v: &Value, ticker: &str) -> Option<Company> {
    let (gaap, ifrs) = (&v["facts"]["us-gaap"], &v["facts"]["ifrs-full"]);
    // Some moved from one to the other: the one with more recent assets.
    let last = |tax: &Value| {
        tax["Assets"]["units"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(_, r)| r.as_array()?.last()?["end"].as_str().map(str::to_string))
            .max()
    };
    let is_ifrs = last(ifrs) > last(gaap);
    let tax = if is_ifrs { ifrs } else { gaap };
    let cur = currency(tax)?;
    let mut lines: Vec<(Item, Vec<Spans>)> = Vec::new();
    for item in Item::ALL {
        let unit = match item {
            Item::Eps => format!("{cur}/shares"),
            Item::Shares => "shares".to_string(),
            _ => cur.clone(),
        };
        let found = item
            .tags(is_ifrs)
            .iter()
            .map(|tag| spans(facts(&tax[*tag]["units"][&unit])))
            .filter(|s| !s.is_empty())
            .collect();
        lines.push((item, found));
    }
    // The years and quarters that exist are those with net income (or
    // revenue): a balance alone doesn't make one.
    let main = |i: Item| lines.iter().find(|l| l.0 == i).map(|l| l.1.as_slice()).unwrap_or(&[]);
    let mut year_ends: Vec<i64> = Vec::new();
    let mut quarter_ends: Vec<i64> = Vec::new();
    for s in [Item::NetIncome, Item::Revenue].into_iter().flat_map(main) {
        for (a, b) in s.keys() {
            if YEAR.contains(&(b - a)) {
                year_ends.push(*b);
            }
        }
        quarter_ends.extend(quarters(s, true).keys());
    }
    for ends in [&mut year_ends, &mut quarter_ends] {
        ends.sort_unstable();
        ends.dedup_by(|a, b| *a - *b <= NEAR);
    }
    // Only fiscal years: a twelve-month figure ending mid-year (some
    // companies file trailing ones) doesn't belong with them.
    if let Some(&end) = year_ends.last() {
        year_ends.retain(|e| {
            let off = (end - e).rem_euclid(365);
            off <= 20 || off >= 345
        });
    }
    let pick = |ends: &[i64], year: bool| -> Vec<Period> {
        let mut out: Vec<Period> = ends
            .iter()
            .map(|e| Period {
                end: date_text(*e),
                values: BTreeMap::new(),
            })
            .collect();
        for (item, tags) in &lines {
            for s in tags {
                let by_end: BTreeMap<i64, f64> = match (item.shape(), year) {
                    (Shape::Stock, _) => s.iter().map(|((_, b), v)| (*b, *v)).collect(),
                    (_, true) => s
                        .iter()
                        .filter(|((a, b), _)| YEAR.contains(&(b - a)))
                        .map(|((_, b), v)| (*b, *v))
                        .collect(),
                    (shape, false) => quarters(s, shape == Shape::Flow),
                };
                for (e, p) in ends.iter().zip(&mut out) {
                    if let Some((_, v)) = by_end.range(e - NEAR..=e + NEAR).min_by_key(|(d, _)| (*d - e).abs()) {
                        p.values.entry(*item).or_insert(*v);
                    }
                }
            }
        }
        out
    };
    let (years, quarters) = (pick(&year_ends, true), pick(&quarter_ends, false));
    if years.is_empty() && quarters.is_empty() {
        return None;
    }
    Some(Company {
        cik: v["cik"].as_u64().unwrap_or(0),
        ticker: ticker.to_string(),
        name: v["entityName"].as_str().unwrap_or_default().to_string(),
        currency: cur,
        years,
        quarters,
        halves: false,
        fetched_at: 0,
    })
}

// ------------------------------------------------------------- kept files

fn periods_json(p: &[Period]) -> Value {
    p.iter()
        .map(|p| {
            let values: serde_json::Map<String, Value> =
                p.values.iter().map(|(i, v)| (i.key().to_string(), json!(v))).collect();
            json!({ "end": p.end, "values": values })
        })
        .collect()
}

fn periods_from(v: &Value) -> Vec<Period> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(Period {
                end: p["end"].as_str()?.to_string(),
                values: p["values"]
                    .as_object()?
                    .iter()
                    .filter_map(|(k, v)| Some((Item::from_key(k)?, v.as_f64()?)))
                    .collect(),
            })
        })
        .collect()
}

pub fn to_json(c: &Company) -> String {
    json!({
        "cik": c.cik, "ticker": c.ticker, "name": c.name, "currency": c.currency,
        "years": periods_json(&c.years), "quarters": periods_json(&c.quarters),
        "halves": c.halves, "fetched_at": c.fetched_at,
    })
    .to_string()
}

pub fn from_json(s: &str) -> Option<Company> {
    let v: Value = serde_json::from_str(s).ok()?;
    Some(Company {
        cik: v["cik"].as_u64()?,
        ticker: v["ticker"].as_str()?.to_string(),
        name: v["name"].as_str()?.to_string(),
        currency: v["currency"].as_str()?.to_string(),
        years: periods_from(&v["years"]),
        quarters: periods_from(&v["quarters"]),
        halves: v["halves"].as_bool().unwrap_or(false),
        fetched_at: v["fetched_at"].as_i64().unwrap_or(0),
    })
}

/// A company the SEC lists, or a Spanish one (`cnmv.rs`).
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub cik: u64,
    pub ticker: String,
    pub name: String,
    /// "NASDAQ", "NYSE", "OTC"… or nothing.
    pub exchange: String,
}

impl Listed {
    /// The chart symbol, for those on the exchanges the app has prices of.
    pub fn symbol(&self) -> Option<String> {
        match self.exchange.as_str() {
            "NASDAQ" | "NYSE" => Some(format!("{}:{}", self.exchange, self.ticker)),
            crate::cnmv::EXCHANGE => Some(format!("YAHOO:{}", self.ticker)),
            _ => None,
        }
    }
}

/// Reads `company_tickers_exchange.json`: rows of the columns it names,
/// largest company first.
pub fn parse_list(v: &Value) -> Vec<Listed> {
    let col = |name: &str| v["fields"].as_array()?.iter().position(|f| f.as_str() == Some(name));
    let (Some(cik), Some(name), Some(ticker), Some(exchange)) =
        (col("cik"), col("name"), col("ticker"), col("exchange"))
    else {
        return Vec::new();
    };
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some(Listed {
                cik: r[cik].as_u64()?,
                ticker: r[ticker].as_str()?.to_string(),
                name: r[name].as_str()?.to_string(),
                exchange: r[exchange].as_str().unwrap_or_default().to_uppercase(),
            })
        })
        .collect()
}

/// Upper case without accents: "telefonica" finds Telefónica.
fn plain(s: &str) -> String {
    s.to_uppercase()
        .chars()
        .map(|c| match c {
            'Á' | 'À' => 'A',
            'É' | 'È' => 'E',
            'Í' | 'Ï' => 'I',
            'Ó' | 'Ò' => 'O',
            'Ú' | 'Ü' => 'U',
            'Ñ' => 'N',
            c => c,
        })
        .collect()
}

/// Companies matching what's typed: the exact ticker, tickers starting
/// with it, then names with a word starting with it.
pub fn find<'a>(list: &'a [Listed], typed: &str, limit: usize) -> Vec<&'a Listed> {
    let q = plain(typed.trim());
    if q.is_empty() {
        return Vec::new();
    }
    let rank = |c: &Listed| {
        let name = plain(&c.name);
        if c.ticker == q {
            Some(0)
        } else if name.starts_with(&q) {
            Some(1)
        } else if c.ticker.starts_with(&q) {
            Some(2)
        } else if name.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q)) {
            Some(3)
        } else {
            None
        }
    };
    let mut hits: Vec<(u8, usize, &Listed)> = list
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Some((rank(c)?, i, c)))
        .collect();
    hits.sort_by_key(|h| (h.0, h.1));
    hits.truncate(limit);
    hits.into_iter().map(|h| h.2).collect()
}

const DAY_MS: i64 = 86_400_000;

/// Where the downloaded accounts are kept.
pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("sec")
}

pub(crate) fn write(path: &Path, text: &str) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

fn fetch_list_raw(contact: Option<&str>) -> Result<Value> {
    crate::sec::get("https://www.sec.gov/files/company_tickers_exchange.json", contact)
}

/// The SEC's list, asked for now and not kept.
pub fn fetch_list(contact: Option<&str>) -> Result<Vec<Listed>> {
    fetch_list_raw(contact).map(|v| parse_list(&v))
}

/// The companies the SEC lists, from the kept copy when it's under a
/// month old (or when there's no connection).
pub fn list(dir: &Path, contact: Option<&str>, offline: bool) -> Result<Vec<Listed>> {
    let path = dir.join("companies.json");
    let age = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok());
    let kept = || {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
        Some(parse_list(&v)).filter(|l| !l.is_empty())
    };
    if (offline || age.is_some_and(|a| a.as_secs() < 30 * 86_400))
        && let Some(l) = kept()
    {
        return Ok(l);
    }
    if offline {
        return Err(Error::Offline);
    }
    match fetch_list_raw(contact) {
        Ok(v) => {
            write(&path, &v.to_string());
            Ok(parse_list(&v))
        }
        Err(e) => kept().ok_or(e),
    }
}

/// A company's accounts: the kept copy when it's under a day old, else
/// downloaded, else the kept one whatever its age.
pub fn load(dir: &Path, of: &Listed, contact: Option<&str>, offline: bool) -> Result<Company> {
    let path = dir.join(format!("CIK{:010}.json", of.cik));
    let kept = std::fs::read_to_string(&path).ok().and_then(|s| from_json(&s));
    let now = crate::provider_now_ms();
    if let Some(c) = &kept
        && (offline || now - c.fetched_at < DAY_MS)
    {
        return Ok(c.clone());
    }
    if offline {
        return Err(Error::Offline);
    }
    let url = format!("https://data.sec.gov/api/xbrl/companyfacts/CIK{:010}.json", of.cik);
    let got = crate::sec::get(&url, contact).and_then(|v| {
        parse(&v, &of.ticker).ok_or_else(|| Error::Bad(format!("The SEC has no accounts for {}.", of.ticker)))
    });
    match got {
        Ok(mut c) => {
            c.fetched_at = now;
            write(&path, &to_json(&c));
            Ok(c)
        }
        Err(e) => kept.ok_or(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(start: &str, end: &str, val: f64, form: &str, filed: &str) -> Value {
        let mut v = json!({ "end": end, "val": val, "form": form, "filed": filed, "fy": 2099, "fp": "FY" });
        if !start.is_empty() {
            v["start"] = json!(start);
        }
        v
    }

    fn sample() -> Value {
        let k = "10-K";
        let q = "10-Q";
        json!({ "cik": 1, "entityName": "Example Inc.", "facts": { "us-gaap": {
            // An old tag, then a new one from 2024 on.
            "SalesRevenueNet": { "units": { "USD": [
                fact("2022-10-01", "2023-09-30", 80.0, k, "2023-11-01"),
            ]}},
            "Revenues": { "units": { "USD": [
                fact("2023-10-01", "2023-12-31", 30.0, q, "2024-02-01"),
                fact("2024-01-01", "2024-03-31", 20.0, q, "2024-05-01"),
                fact("2024-04-01", "2024-06-30", 22.0, q, "2024-08-01"),
                fact("2023-10-01", "2024-09-30", 100.0, k, "2024-11-01"),
                // Restated a year later.
                fact("2023-10-01", "2024-09-30", 98.0, k, "2025-11-01"),
                fact("2024-10-01", "2025-09-30", 120.0, k, "2025-11-01"),
                // A proxy statement isn't an account.
                fact("2024-10-01", "2025-09-30", 999.0, "DEF 14A", "2025-12-01"),
            ]}},
            "NetIncomeLoss": { "units": { "USD": [
                fact("2022-10-01", "2023-09-30", 8.0, k, "2023-11-01"),
                fact("2023-10-01", "2023-12-31", 3.0, q, "2024-02-01"),
                fact("2024-01-01", "2024-03-31", 2.0, q, "2024-05-01"),
                fact("2024-04-01", "2024-06-30", 2.0, q, "2024-08-01"),
                fact("2023-10-01", "2024-09-30", 10.0, k, "2024-11-01"),
                fact("2024-10-01", "2025-09-30", 24.0, k, "2025-11-01"),
            ]}},
            // Running totals, as cash flows are filed.
            "NetCashProvidedByUsedInOperatingActivities": { "units": { "USD": [
                fact("2023-10-01", "2023-12-31", 5.0, q, "2024-02-01"),
                fact("2023-10-01", "2024-03-31", 9.0, q, "2024-05-01"),
                fact("2023-10-01", "2024-06-30", 15.0, q, "2024-08-01"),
                fact("2023-10-01", "2024-09-30", 21.0, k, "2024-11-01"),
            ]}},
            "PaymentsToAcquirePropertyPlantAndEquipment": { "units": { "USD": [
                fact("2023-10-01", "2024-09-30", 6.0, k, "2024-11-01"),
            ]}},
            "EarningsPerShareDiluted": { "units": { "USD/shares": [
                fact("2023-10-01", "2023-12-31", 0.3, q, "2024-02-01"),
                fact("2024-01-01", "2024-03-31", 0.2, q, "2024-05-01"),
                fact("2024-04-01", "2024-06-30", 0.2, q, "2024-08-01"),
                fact("2023-10-01", "2024-09-30", 1.0, k, "2024-11-01"),
            ]}},
            "Assets": { "units": { "USD": [
                fact("", "2024-09-30", 300.0, k, "2024-11-01"),
                fact("", "2025-09-30", 330.0, k, "2025-11-01"),
            ]}},
            "StockholdersEquity": { "units": { "USD": [
                fact("", "2025-09-30", 96.0, k, "2025-11-01"),
            ]}}
        }}})
    }

    #[test]
    fn years_come_from_their_own_dates_and_the_latest_filing() {
        let c = parse(&sample(), "EXM").unwrap();
        assert_eq!((c.name.as_str(), c.currency.as_str()), ("Example Inc.", "USD"));
        let years: Vec<_> = c.years.iter().map(|y| (y.end.as_str(), y.get(Item::Revenue))).collect();
        assert_eq!(
            years,
            [
                ("2023-09-30", Some(80.0)),
                ("2024-09-30", Some(98.0)),
                ("2025-09-30", Some(120.0)),
            ]
        );
        let y = &c.years[2];
        assert_eq!(y.net_margin(), Some(0.2));
        assert_eq!(y.return_on_equity(), Some(0.25));
        assert_eq!(y.free_cash(), None, "no cash flow filed for it");
        assert_eq!(c.years[1].free_cash(), Some(15.0));
        assert_eq!(c.years[1].get(Item::Assets), Some(300.0));
    }

    #[test]
    fn the_fourth_quarter_is_the_year_less_the_other_three() {
        let c = parse(&sample(), "EXM").unwrap();
        let of = |i: Item| c.quarters.iter().map(|q| q.get(i)).collect::<Vec<_>>();
        let ends: Vec<_> = c.quarters.iter().map(|q| q.end.as_str()).collect();
        assert_eq!(ends, ["2023-12-31", "2024-03-31", "2024-06-30", "2024-09-30"]);
        assert_eq!(of(Item::Revenue), [Some(30.0), Some(20.0), Some(22.0), Some(26.0)]);
        assert_eq!(of(Item::OperatingCash), [Some(5.0), Some(4.0), Some(6.0), Some(6.0)]);
        // Earnings per share don't add up: none for the fourth.
        assert_eq!(of(Item::Eps), [Some(0.3), Some(0.2), Some(0.2), None]);
        assert_eq!(c.trailing(Item::NetIncome), Some(10.0));
        assert_eq!(c.trailing(Item::Eps), None);
    }

    #[test]
    fn a_foreign_company_reads_in_its_own_currency() {
        let v = json!({ "cik": 2, "entityName": "Banco Ejemplo", "facts": { "ifrs-full": {
            "Revenue": { "units": {
                "EUR": [fact("2024-01-01", "2024-12-31", 50.0, "20-F", "2025-02-20"),
                        fact("2023-01-01", "2023-12-31", 45.0, "20-F", "2025-02-20")],
                "USD": [fact("2024-01-01", "2024-12-31", 54.0, "20-F", "2025-02-20")]
            }},
            "ProfitLossAttributableToOwnersOfParent": { "units": { "EUR": [
                fact("2024-01-01", "2024-12-31", 12.0, "20-F", "2025-02-20")
            ]}},
            "Assets": { "units": { "EUR": [fact("", "2024-12-31", 900.0, "20-F", "2025-02-20")] }}
        }}});
        let c = parse(&v, "BEJ").unwrap();
        assert_eq!(c.currency, "EUR");
        assert_eq!(c.years.len(), 2);
        assert_eq!(c.years[1].get(Item::NetIncome), Some(12.0));
        assert!(c.quarters.is_empty());
        assert!(parse(&json!({ "facts": {} }), "X").is_none());
    }

    #[test]
    fn accounts_survive_being_kept() {
        let c = parse(&sample(), "EXM").unwrap();
        assert_eq!(from_json(&to_json(&c)), Some(c));
        assert!(from_json("{}").is_none());
    }

    #[test]
    fn a_search_puts_the_ticker_first() {
        let l = parse_list(&json!({
            "fields": ["cik", "name", "ticker", "exchange"],
            "data": [
                [1, "Apple Inc.", "AAPL", "Nasdaq"],
                [2, "Banco Santander, S.A.", "SAN", "NYSE"],
                [3, "SANMINA CORP", "SANM", "Nasdaq"],
                [4, "No Market Co", "NOMK", null],
            ]
        }));
        assert_eq!(l[1].symbol().as_deref(), Some("NYSE:SAN"));
        assert_eq!(l[3].symbol(), None);
        let of = |q| find(&l, q, 5).iter().map(|c| c.ticker.as_str()).collect::<Vec<_>>();
        assert_eq!(of("san"), ["SAN", "SANM"]);
        assert_eq!(of("santander"), ["SAN"]);
        assert_eq!(of("apple"), ["AAPL"]);
        assert!(of(" ").is_empty());
    }
}
