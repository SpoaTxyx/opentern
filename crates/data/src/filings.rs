//! What a US company has told the SEC lately, and what its executives,
//! directors and largest owners have bought and sold of its stock
//! (Form 4). The SEC refuses requests from the build machine, so the
//! formats here follow its published specifications (the submissions API
//! and the ownership XML, schema X0508) and the first download on the
//! user's computer is the live check.
//!
//! - One request lists the filings (`data.sec.gov/submissions`); each
//!   Form 4 is one more. Filings never change, so one that's been read is
//!   kept and not asked for again.
//! - Only purchases and sales in the market count (codes P and S): not
//!   shares given as pay, options exercised, taxes withheld or gifts.
//! - Amended notices (4/A) are left out: they repeat the first one.
//! - The lots of one person, day and side in a notice are added up at
//!   their average price.

use crate::company::write;
use crate::history::add_days;
use crate::official_news::unescape;
use crate::provider::{Error, Result};
use serde_json::{Value, json};
use std::path::Path;

/// How far back the trades go.
const BACK_DAYS: i64 = 365;
/// The most notices read, newest first: some companies file hundreds.
const MOST: usize = 80;
/// The kept copy is good for this long.
const FRESH_MS: i64 = 6 * 3_600_000;
/// The latest filings kept.
const LATEST: usize = 40;

/// A filing, by its form and date.
#[derive(Clone, Debug, PartialEq)]
pub struct Filing {
    pub form: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// What an 8-K is about ("2.02,9.01").
    pub items: String,
    pub url: String,
}

/// Someone's purchase or sale of a day.
#[derive(Clone, Debug, PartialEq)]
pub struct Trade {
    pub date: String,
    pub who: String,
    /// Their post as filed, or "" for a director or owner without one.
    pub title: String,
    pub director: bool,
    /// Owns over a tenth of the company.
    pub owner: bool,
    /// Shares bought, or sold below 0.
    pub shares: f64,
    /// `None` when the notice only gives it in a note.
    pub price: Option<f64>,
    /// Arranged in advance (Rule 10b5-1).
    pub planned: bool,
    pub url: String,
}

impl Trade {
    /// Dollars paid, or taken below 0.
    pub fn amount(&self) -> f64 {
        self.shares * self.price.unwrap_or(0.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filings {
    pub cik: u64,
    pub fetched_at: i64,
    /// The first day covered by the trades.
    pub since: String,
    /// Newest first.
    pub trades: Vec<Trade>,
    pub latest: Vec<Filing>,
    /// Notices that couldn't be read this time.
    pub unread: usize,
    /// Notices already read.
    pub read: Vec<String>,
}

/// One row of the SEC's list.
struct Row {
    accession: String,
    form: String,
    date: String,
    items: String,
    document: String,
}

impl Row {
    fn folder(&self, cik: u64) -> String {
        let plain = self.accession.replace('-', "");
        format!("https://www.sec.gov/Archives/edgar/data/{cik}/{plain}/")
    }
}

/// `filings.recent` is a table by columns, newest first.
fn rows(v: &Value) -> Vec<Row> {
    let r = &v["filings"]["recent"];
    let n = r["accessionNumber"].as_array().map_or(0, Vec::len);
    let at = |col: &str, i: usize| r[col][i].as_str().unwrap_or("").to_string();
    (0..n)
        .map(|i| Row {
            accession: at("accessionNumber", i),
            form: at("form", i),
            date: at("filingDate", i),
            items: at("items", i),
            document: at("primaryDocument", i),
        })
        .filter(|r| !r.accession.is_empty() && r.date.len() == 10)
        .collect()
}

/// The insides of each `<name>…</name>`.
fn blocks<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let (open, close) = (format!("<{name}"), format!("</{name}>"));
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        rest = &rest[i + open.len()..];
        // `<value>` isn't `<valueOwned>`.
        if !rest.starts_with(['>', ' ', '\n', '\r', '\t']) {
            continue;
        }
        let Some(a) = rest.find('>') else { break };
        if rest[..a].ends_with('/') {
            continue;
        }
        let Some(b) = rest.find(&close) else { break };
        if a >= b {
            break;
        }
        out.push(&rest[a + 1..b]);
        rest = &rest[b + close.len()..];
    }
    out
}

fn text(xml: &str, name: &str) -> String {
    blocks(xml, name)
        .first()
        .map(|s| unescape(s.trim()).split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

/// `<transactionShares><value>10</value></transactionShares>`.
fn value(xml: &str, name: &str) -> String {
    blocks(xml, name).first().map(|b| text(b, "value")).unwrap_or_default()
}

fn yes(s: &str) -> bool {
    s == "1" || s.eq_ignore_ascii_case("true")
}

/// The market purchases and sales in a Form 4. `None` when it isn't one.
pub fn parse_form4(xml: &str, url: &str) -> Option<Vec<Trade>> {
    let doc = *blocks(xml, "ownershipDocument").first()?;
    let owner = *blocks(doc, "reportingOwner").first()?;
    let is = |name: &str| yes(&text(owner, name));
    let mut out: Vec<Trade> = Vec::new();
    for t in blocks(doc, "nonDerivativeTransaction") {
        let code = text(t, "transactionCode");
        let side = match code.as_str() {
            "P" => 1.0,
            "S" => -1.0,
            _ => continue,
        };
        let shares = value(t, "transactionShares").parse::<f64>().unwrap_or(0.0);
        // Some add a time zone to the day.
        let date: String = value(t, "transactionDate").chars().take(10).collect();
        if shares <= 0.0 || date.len() != 10 {
            continue;
        }
        let price = value(t, "transactionPricePerShare")
            .parse::<f64>()
            .ok()
            .filter(|p| *p > 0.0);
        match out
            .iter_mut()
            .find(|o| o.date == date && (o.shares > 0.0) == (side > 0.0))
        {
            Some(o) => {
                let (a, b) = (o.shares.abs(), shares);
                o.price = o.price.zip(price).map(|(p, q)| (p * a + q * b) / (a + b));
                o.shares += side * shares;
            }
            None => out.push(Trade {
                date,
                who: text(owner, "rptOwnerName"),
                title: text(owner, "officerTitle"),
                director: is("isDirector"),
                owner: is("isTenPercentOwner"),
                shares: side * shares,
                price,
                planned: yes(&text(doc, "aff10b5One")),
                url: url.to_string(),
            }),
        }
    }
    Some(out)
}

/// The kept copy, in one JSON file per company.
pub fn to_json(f: &Filings) -> String {
    json!({
        "cik": f.cik, "at": f.fetched_at, "since": f.since, "unread": f.unread, "read": f.read,
        "trades": f.trades.iter().map(|t| json!({
            "date": t.date, "who": t.who, "title": t.title, "director": t.director, "owner": t.owner,
            "shares": t.shares, "price": t.price, "planned": t.planned, "url": t.url,
        })).collect::<Vec<_>>(),
        "latest": f.latest.iter().map(|x| json!({
            "form": x.form, "date": x.date, "items": x.items, "url": x.url,
        })).collect::<Vec<_>>(),
    })
    .to_string()
}

pub fn from_json(s: &str) -> Option<Filings> {
    let v: Value = serde_json::from_str(s).ok()?;
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let b = |v: &Value, k: &str| v[k].as_bool().unwrap_or(false);
    Some(Filings {
        cik: v["cik"].as_u64()?,
        fetched_at: v["at"].as_i64()?,
        since: s(&v, "since"),
        unread: v["unread"].as_u64().unwrap_or(0) as usize,
        read: v["read"]
            .as_array()?
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        trades: v["trades"]
            .as_array()?
            .iter()
            .map(|t| Trade {
                date: s(t, "date"),
                who: s(t, "who"),
                title: s(t, "title"),
                director: b(t, "director"),
                owner: b(t, "owner"),
                shares: t["shares"].as_f64().unwrap_or(0.0),
                price: t["price"].as_f64(),
                planned: b(t, "planned"),
                url: s(t, "url"),
            })
            .collect(),
        latest: v["latest"]
            .as_array()?
            .iter()
            .map(|x| Filing {
                form: s(x, "form"),
                date: s(x, "date"),
                items: s(x, "items"),
                url: s(x, "url"),
            })
            .collect(),
    })
}

/// Reads what's new since `kept`. `get` downloads one notice; `None` when
/// the SEC no longer has it.
fn refresh(
    v: &Value,
    cik: u64,
    kept: Option<Filings>,
    now: i64,
    mut get: impl FnMut(&str) -> Result<Option<String>>,
) -> Filings {
    let rows = rows(v);
    let from = add_days(&crate::history::today_utc(now), -BACK_DAYS);
    let mut f = kept.unwrap_or_default();
    f.cik = cik;
    f.fetched_at = now;
    f.unread = 0;
    let forms: Vec<&Row> = rows.iter().filter(|r| r.form == "4" && r.date >= from).collect();
    // The list goes back about a year or a thousand filings. Where either
    // limit cuts it short, the figures say since when they count.
    let listed = rows.last().filter(|_| rows.len() >= 1000).map(|r| r.date.clone());
    let cut = forms.get(MOST).map(|r| add_days(&r.date, 1));
    f.since = [Some(from.clone()), listed, cut]
        .into_iter()
        .flatten()
        .max()
        .unwrap_or(from);
    let wanted: Vec<&&Row> = forms.iter().filter(|r| r.date >= f.since).collect();
    f.read.retain(|a| wanted.iter().any(|r| &r.accession == a));
    let mut offline = false;
    for r in &wanted {
        if f.read.contains(&r.accession) {
            continue;
        }
        if offline {
            f.unread += 1;
            continue;
        }
        let folder = r.folder(cik);
        // The list names the version made for reading ("xslF345X05/…");
        // the data is the same file outside that folder.
        let file = r.document.rsplit('/').next().unwrap_or(&r.document);
        match get(&format!("{folder}{file}")) {
            Ok(x) => match x.and_then(|x| parse_form4(&x, &folder)) {
                Some(t) => {
                    f.trades.extend(t);
                    f.read.push(r.accession.clone());
                }
                None => f.unread += 1,
            },
            Err(_) => {
                // Refused or cut off: the rest would be too.
                offline = true;
                f.unread += 1;
            }
        }
    }
    let since = f.since.clone();
    f.trades.retain(|t| t.date >= since);
    f.trades.sort_by(|a, b| b.date.cmp(&a.date));
    f.latest = rows
        .iter()
        .filter(|r| followed(&r.form))
        .take(LATEST)
        .map(|r| Filing {
            form: r.form.clone(),
            date: r.date.clone(),
            items: r.items.clone(),
            url: format!("{}{}", r.folder(cik), r.document),
        })
        .collect();
    f
}

/// The filings that say something about the company, rather than about
/// who trades its stock.
fn followed(form: &str) -> bool {
    const FORMS: [&str; 14] = [
        "8-K",
        "10-K",
        "10-Q",
        "20-F",
        "40-F",
        "6-K",
        "DEF 14A",
        "S-1",
        "S-4",
        "SC 13D",
        "SCHEDULE 13D",
        "SC TO-T",
        "NT 10-K",
        "NT 10-Q",
    ];
    FORMS.contains(&form)
}

/// A company's filings: the kept copy while it's fresh, else that copy
/// brought up to date, else the kept one whatever its age.
pub fn load(dir: &Path, cik: u64, contact: Option<&str>, offline: bool) -> Result<Filings> {
    load_within(dir, cik, contact, offline, FRESH_MS)
}

/// `load`, with the kept copy good for only `fresh_ms`.
pub fn load_within(dir: &Path, cik: u64, contact: Option<&str>, offline: bool, fresh_ms: i64) -> Result<Filings> {
    let path = dir.join("filings").join(format!("CIK{cik:010}.json"));
    let kept = std::fs::read_to_string(&path).ok().and_then(|s| from_json(&s));
    let now = crate::provider_now_ms();
    if let Some(f) = &kept
        && (offline || (now - f.fetched_at < fresh_ms && f.unread == 0))
    {
        return Ok(f.clone());
    }
    if offline {
        return Err(Error::Offline);
    }
    let v = match crate::sec::get(&format!("https://data.sec.gov/submissions/CIK{cik:010}.json"), contact) {
        Ok(v) => v,
        Err(e) => return kept.ok_or(e),
    };
    let f = refresh(&v, cik, kept, now, |url| {
        Ok(crate::sec::get_bytes(url)?.map(|b| String::from_utf8_lossy(&b).into_owned()))
    });
    write(&path, &to_json(&f));
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORM: &str = r#"<?xml version="1.0"?>
<ownershipDocument>
  <schemaVersion>X0508</schemaVersion><documentType>4</documentType>
  <reportingOwner>
    <reportingOwnerId><rptOwnerCik>0001</rptOwnerCik><rptOwnerName>DOE  JANE</rptOwnerName></reportingOwnerId>
    <reportingOwnerRelationship><isDirector>0</isDirector><isOfficer>1</isOfficer>
      <officerTitle>SVP, Sales &amp; Service</officerTitle></reportingOwnerRelationship>
  </reportingOwner>
  <aff10b5One>1</aff10b5One>
  <nonDerivativeTable>
    <nonDerivativeTransaction>
      <securityTitle><value>Common Stock</value></securityTitle>
      <transactionDate><value>2026-12-01-05:00</value></transactionDate>
      <transactionCoding><transactionFormType>4</transactionFormType><transactionCode>S</transactionCode></transactionCoding>
      <transactionAmounts><transactionShares><value>100</value></transactionShares>
        <transactionPricePerShare><value>10</value><footnoteId id="F1"/></transactionPricePerShare></transactionAmounts>
    </nonDerivativeTransaction>
    <nonDerivativeTransaction>
      <transactionDate><value>2026-12-01</value></transactionDate>
      <transactionCoding><transactionCode>S</transactionCode></transactionCoding>
      <transactionAmounts><transactionShares><value>300</value></transactionShares>
        <transactionPricePerShare><value>14</value></transactionPricePerShare></transactionAmounts>
    </nonDerivativeTransaction>
    <nonDerivativeTransaction>
      <transactionDate><value>2026-12-01</value></transactionDate>
      <transactionCoding><transactionCode>M</transactionCode></transactionCoding>
      <transactionAmounts><transactionShares><value>5000</value></transactionShares></transactionAmounts>
    </nonDerivativeTransaction>
  </nonDerivativeTable>
</ownershipDocument>"#;

    #[test]
    fn a_notice_gives_its_market_trades() {
        let t = parse_form4(FORM, "u").unwrap();
        assert_eq!(t.len(), 1, "options exercised aren't a purchase");
        assert_eq!(
            (t[0].who.as_str(), t[0].title.as_str()),
            ("DOE JANE", "SVP, Sales & Service")
        );
        assert_eq!(
            (t[0].date.as_str(), t[0].shares, t[0].price),
            ("2026-12-01", -400.0, Some(13.0))
        );
        assert!(t[0].planned && !t[0].director && !t[0].owner);
        assert_eq!(t[0].amount(), -5200.0);
        assert!(parse_form4("<html>no</html>", "u").is_none());
    }

    fn list(rows: &[(&str, &str, &str)]) -> Value {
        let col = |f: fn(&(&str, &str, &str)) -> String| rows.iter().map(f).collect::<Vec<_>>();
        json!({"filings": {"recent": {
            "accessionNumber": col(|r| r.0.into()), "form": col(|r| r.1.into()), "filingDate": col(|r| r.2.into()),
            "items": col(|r| if r.1 == "8-K" { "2.02,9.01".into() } else { String::new() }),
            "primaryDocument": col(|r| if r.1 == "4" { "xslF345X05/doc.xml".into() } else { "doc.htm".into() }),
        }}})
    }

    #[test]
    fn only_new_notices_are_asked_for() {
        // 29 December 2026.
        let now = 1_798_540_000_000;
        let v = list(&[
            ("0-26-3", "4", "2026-12-03"),
            ("0-26-2", "8-K", "2026-11-02"),
            ("0-26-1", "4/A", "2026-10-02"),
            ("0-24-1", "4", "2024-10-02"),
        ]);
        let mut asked = Vec::new();
        let f = refresh(&v, 7, None, now, |u| {
            asked.push(u.to_string());
            Ok(Some(FORM.into()))
        });
        assert_eq!(asked, ["https://www.sec.gov/Archives/edgar/data/7/0263/doc.xml"]);
        assert_eq!((f.trades.len(), f.latest.len(), f.unread), (1, 1, 0));
        assert_eq!(
            (f.latest[0].items.as_str(), f.since.as_str()),
            ("2.02,9.01", "2025-12-29")
        );
        assert_eq!(from_json(&to_json(&f)).unwrap(), f);
        let g = refresh(&v, 7, Some(f.clone()), now, |_| panic!("already read"));
        assert_eq!(g, f);
        // Refused halfway: it says how many are missing, and asks again.
        let v = list(&[
            ("0-26-5", "4", "2026-12-05"),
            ("0-26-4", "4", "2026-12-04"),
            ("0-26-3", "4", "2026-12-03"),
        ]);
        let g = refresh(&v, 7, Some(f), now, |_| Err(Error::Offline));
        assert_eq!((g.unread, g.trades.len()), (2, 1));
    }

    #[test]
    fn a_long_list_says_since_when_it_counts() {
        let rows: Vec<(String, String)> = (0..100)
            .map(|i| (format!("0-26-{i}"), add_days("2026-12-20", -i)))
            .collect();
        let rows: Vec<(&str, &str, &str)> = rows.iter().map(|(a, d)| (a.as_str(), "4", d.as_str())).collect();
        let mut n = 0;
        let f = refresh(&list(&rows), 7, None, 1_798_540_000_000, |_| {
            n += 1;
            Ok(Some(FORM.into()))
        });
        assert_eq!((n, f.since.as_str()), (MOST, add_days("2026-12-20", -79).as_str()));
    }
}
