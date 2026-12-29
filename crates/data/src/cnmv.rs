//! Spanish companies' accounts, from the half-yearly reports every listed
//! company files with the CNMV (Spain's market regulator).
//!
//! The CNMV publishes each report as an XBRL file in its own taxonomy
//! (`ipp_ge` for companies in general, `ipp_en` for banks, `ipp_se` for
//! insurers): one code per line of the official form, the same for
//! everyone. Codes starting `I1` are the group's accounts and `I0` the
//! parent's alone (`I8` and `I7` when the cash flows are filed by the
//! direct method). Reports from the second half of 2016 on are read; the
//! ones before use another format.
//!
//! How the figures are read:
//!
//! - The group's accounts, or the parent's when it has no group.
//! - Each report carries the same figures a year before, so one of every
//!   two is enough. Where two overlap the later one counts, and a restated
//!   year shows as restated.
//! - The second half comes in the report itself, except its cash flows,
//!   which are the year less the first half.
//! - A bank's revenue is its gross income ("margen bruto"), added up from
//!   its lines because the form has no total; an insurer's is its earned
//!   premiums net of reinsurance.
//! - A zero is how the form leaves a line blank, so it reads as missing
//!   where a real zero makes no sense.
//!
//! Which companies: `cnmv_companies.csv`, made on 29 December 2026 from
//! the issuers that filed that year, each ticker looked up by its ISIN.
//! Terms: private use is free. Privacy: the CNMV receives the IP and which
//! company is asked for.

use crate::company::{self, Company, Item, Listed, Period};
use crate::provider::{self, Error, Result};
use crate::transform::{days, parse_date};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// The exchange its companies are listed under.
pub const EXCHANGE: &str = "BME";
const DAY_MS: i64 = 86_400_000;
/// The first year whose reports are in the format read here.
const FIRST_YEAR: i32 = 2016;
/// Reports of each half that are read: with one of every two, ten years.
const REPORTS: usize = 5;
/// Downloads at a time.
const WORKERS: usize = 4;

/// `(ticker, tax number, name)`.
fn table() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    include_str!("cnmv_companies.csv").lines().filter_map(|l| {
        let mut f = l.splitn(3, ';');
        Some((f.next()?, f.next()?, f.next()?))
    })
}

/// The companies there are accounts for, as the search lists them.
pub fn companies() -> Vec<Listed> {
    table()
        .map(|(ticker, nif, name)| Listed {
            cik: number(nif),
            ticker: ticker.to_string(),
            name: name.to_string(),
            exchange: EXCHANGE.to_string(),
        })
        .collect()
}

fn number(nif: &str) -> u64 {
    let digits: String = nif.chars().filter(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(0)
}

/// The form a report follows.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Form {
    General,
    Bank,
    Insurer,
}

impl Form {
    /// The codes that carry a line, best first; several together add up.
    fn codes(self, item: Item) -> &'static [&'static [u16]] {
        use Form::*;
        match (item, self) {
            (Item::Revenue, General) => &[&[205]],
            // Net interest income and everything down to the costs.
            (Item::Revenue, Bank) => &[&[
                505, 506, 507, 508, 509, 510, 511, 512, 513, 514, 515, 516, 517, 518, 519,
            ]],
            (Item::Revenue, Insurer) => &[&[201, 221]],
            (Item::OperatingIncome, General) => &[&[245]],
            (Item::OperatingIncome, Bank) => &[&[540]],
            (Item::NetIncome, Bank) => &[&[572], &[570]],
            (Item::NetIncome, _) => &[&[300], &[288], &[280]],
            (Item::Eps, Bank) => &[&[590], &[580]],
            (Item::Eps, _) => &[&[295], &[290]],
            (Item::OperatingCash, Bank) => &[&[800]],
            (Item::OperatingCash, _) => &[&[435]],
            (Item::Capex, General) => &[&[442]],
            (Item::Capex, Bank) => &[&[871, 872]],
            (Item::Capex, Insurer) => &[&[441]],
            (Item::Dividends, General) => &[&[485], &[430]],
            (Item::Dividends, Bank) => &[&[901]],
            (Item::Dividends, Insurer) => &[&[471]],
            (Item::Buybacks, General) => &[&[473]],
            (Item::Buybacks, Bank) => &[&[904]],
            (Item::Buybacks, Insurer) => &[&[477]],
            (Item::Assets, Bank) => &[&[150]],
            (Item::Assets, _) => &[&[100]],
            (Item::CurrentAssets, General) => &[&[85]],
            (Item::Cash, General) => &[&[72]],
            (Item::Cash, Bank) => &[&[40]],
            (Item::Cash, Insurer) => &[&[5]],
            (Item::Liabilities, General) => &[&[120, 130]],
            (Item::Liabilities, Bank) => &[&[260]],
            (Item::Liabilities, Insurer) => &[&[170]],
            (Item::CurrentLiabilities, General) => &[&[130]],
            (Item::LongDebt, General) => &[&[131]],
            // Own funds and other accumulated income: without minorities.
            (Item::Equity, Bank) => &[&[270, 380], &[450]],
            (Item::Equity, _) => &[&[189], &[195]],
            _ => &[],
        }
    }
}

/// What a report says of a line over some days (a balance is on one day).
#[derive(Clone, Debug, PartialEq)]
struct Fact {
    item: Item,
    start: i64,
    end: i64,
    value: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Report {
    number: u64,
    /// The group's accounts, not the parent's alone.
    group: bool,
    facts: Vec<Fact>,
}

fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = s.find(a)? + a.len();
    Some(&s[i..i + s[i..].find(b)?])
}

/// The contexts read: this period and the same a year before, since the
/// start of the year, for the second half alone, and the balance.
const CONTEXTS: [&str; 8] = [
    "Dcur_AcumuladoActualMiembro",
    "Dpre_AcumuladoAnteriorMiembro",
    "Dcur_PeriodoCorrienteActualMiembro",
    "Dpre_PeriodoCorrienteAnteriorMiembro",
    "Dcur_PeriodoActualMiembro",
    "Dpre_PeriodoAnteriorMiembro",
    "Icur_PeriodoActualBalanceMiembro",
    "Ipre_PeriodoCierreAnteriorBalanceMiembro",
];

/// Reads one report. `None` when it isn't one of the three forms.
fn parse(xml: &str, number: u64) -> Option<Report> {
    let head = between(xml, "schemaRef", ">")?;
    let form = [
        ("/ipp_ge_", Form::General),
        ("/ipp_en_", Form::Bank),
        ("/ipp_se_", Form::Insurer),
    ]
    .into_iter()
    .find(|(k, _)| head.contains(k))?
    .1;
    // Later reports name the context alone, the first ones also say the
    // figure is an amount (beside its percentage).
    let context = |id: &str| {
        let id = id.strip_suffix("_ImporteMiembro").unwrap_or(id);
        CONTEXTS.iter().position(|c| *c == id)
    };
    let mut spans: [Option<(i64, i64)>; 8] = [None; 8];
    for c in xml.split("<xbrli:context ").skip(1) {
        let Some(i) = between(c, "id=\"", "\"").and_then(context) else {
            continue;
        };
        let day = |tag: &str| {
            let text = between(c, &format!("<xbrli:{tag}>"), "<")?;
            parse_date(text.trim()).map(days)
        };
        spans[i] = match day("instant") {
            Some(d) => Some((d, d)),
            None => day("startDate").zip(day("endDate")),
        };
    }
    // The figures: code and context → value.
    let mut found: BTreeMap<(u16, usize), f64> = BTreeMap::new();
    for f in xml.split("<ipp_").skip(1) {
        let Some((tag, rest)) = f.split_once('>') else { continue };
        let code = tag.split_once(":I").and_then(|(_, c)| c.get(..4)?.parse::<u16>().ok());
        let (Some(code), Some(i)) = (code, between(tag, "contextRef=\"", "\"").and_then(context)) else {
            continue;
        };
        if let Some(v) = rest.split('<').next().and_then(|v| v.trim().parse::<f64>().ok()) {
            found.insert((code, i), v);
        }
    }
    let assets = Form::codes(form, Item::Assets)[0][0];
    let group = found.iter().any(|((c, _), v)| *c == 1000 + assets && *v != 0.0);
    let base = if group { 1000 } else { 0 };
    let mut facts = Vec::new();
    for item in Item::ALL {
        for (i, span) in spans.iter().enumerate() {
            let Some((start, end)) = *span else { continue };
            // Paid out: the form writes it negative.
            let paid = matches!(item, Item::Capex | Item::Dividends | Item::Buybacks);
            let nil = matches!(item, Item::Dividends | Item::Buybacks | Item::LongDebt);
            // Cash flows are filed one of two ways, each with its codes:
            // from the profit, or from what was collected and paid.
            let bases: &[u16] = match item {
                Item::OperatingCash | Item::Capex | Item::Dividends | Item::Buybacks => &[base, base + 7000],
                _ => &[base],
            };
            let sum = |base: u16, codes: &[u16]| {
                let v: Vec<f64> = codes
                    .iter()
                    .filter_map(|c| found.get(&(base + c, i)).copied())
                    .collect();
                (!v.is_empty()).then(|| v.iter().sum::<f64>())
            };
            let values = || {
                bases
                    .iter()
                    .flat_map(|b| form.codes(item).iter().filter_map(|c| sum(*b, c)))
                    .filter(|v| !paid || *v <= 0.0)
            };
            let value = values().find(|v| *v != 0.0).or_else(|| values().next().filter(|_| nil));
            if let Some(v) = value {
                facts.push(Fact {
                    item,
                    start,
                    end,
                    value: if paid { v.abs() } else { v },
                });
            }
        }
    }
    (!facts.is_empty()).then_some(Report { number, group, facts })
}

const YEAR: std::ops::RangeInclusive<i64> = 350..=380;
const HALF: std::ops::RangeInclusive<i64> = 170..=190;

/// Puts the reports together.
fn assemble(mut reports: Vec<Report>, of: &Listed) -> Option<Company> {
    reports.sort_by_key(|r| r.number);
    let group = reports.last()?.group;
    let mut lines: BTreeMap<Item, BTreeMap<(i64, i64), f64>> = BTreeMap::new();
    // The newest report last, so its figures stay.
    for f in reports.iter().filter(|r| r.group == group).flat_map(|r| &r.facts) {
        lines.entry(f.item).or_default().insert((f.start, f.end), f.value);
    }
    let mut years: BTreeMap<i64, Period> = BTreeMap::new();
    let mut halves: BTreeMap<i64, Period> = BTreeMap::new();
    for item in [Item::NetIncome, Item::Revenue] {
        for (a, b) in lines.get(&item).into_iter().flat_map(|l| l.keys()) {
            let to = match b - a {
                n if YEAR.contains(&n) => &mut years,
                n if HALF.contains(&n) => &mut halves,
                _ => continue,
            };
            to.entry(*b).or_insert_with(|| Period {
                end: company::date_text(*b),
                values: BTreeMap::new(),
            });
        }
    }
    for (item, l) in &lines {
        for ((a, b), v) in l {
            if a == b {
                for p in [&mut years, &mut halves] {
                    if let Some(p) = p.get_mut(b) {
                        p.values.insert(*item, *v);
                    }
                }
            } else if HALF.contains(&(b - a)) {
                if let Some(p) = halves.get_mut(b) {
                    p.values.insert(*item, *v);
                }
            } else if YEAR.contains(&(b - a)) {
                if let Some(p) = years.get_mut(b) {
                    p.values.insert(*item, *v);
                }
                // Per share figures don't add up.
                let first = l.range((*a, a + HALF.start())..=(*a, a + HALF.end())).next();
                if let (Some(p), Some((_, first))) = (halves.get_mut(b), first)
                    && *item != Item::Eps
                {
                    p.values.entry(*item).or_insert(v - first);
                }
            }
        }
    }
    if years.is_empty() && halves.is_empty() {
        return None;
    }
    Some(Company {
        cik: of.cik,
        ticker: of.ticker.clone(),
        name: of.name.clone(),
        currency: "EUR".into(),
        years: years.into_values().collect(),
        quarters: halves.into_values().collect(),
        halves: true,
        fetched_at: 0,
    })
}

/// The reports a company's page lists: `(number, second half, year)`,
/// newest first.
fn listed(html: &str) -> Vec<(u64, bool, i32)> {
    html.split("detalleifialdia.aspx?nreg=")
        .skip(1)
        .filter_map(|r| {
            let number = r.split('"').next()?.parse().ok()?;
            let row = r.split("</tr>").next()?;
            let text = between(row, "<td", "</td>")?.split_once('>')?.1;
            let text: Vec<&str> = text.split_whitespace().collect();
            let second = match *text.first()? {
                "I" => false,
                "II" => true,
                _ => return None,
            };
            if text.get(1) != Some(&"semestre") {
                return None;
            }
            // "2025", or "2025-2026" for a year that isn't the calendar's.
            let year = text.get(3)?.get(..4)?.parse().ok()?;
            (year >= FIRST_YEAR).then_some((number, second, year))
        })
        .collect()
}

/// The ones worth reading: of each half, one of every two years, since
/// each carries the year before too.
fn wanted(all: &[(u64, bool, i32)]) -> Vec<u64> {
    let mut out = Vec::new();
    for half in [true, false] {
        let mut covered = i32::MAX;
        let mut n = 0;
        let mut of_half: Vec<_> = all.iter().filter(|r| r.1 == half).collect();
        // An old year corrected late is listed above newer ones.
        of_half.sort_by_key(|r| std::cmp::Reverse(r.2));
        for r in of_half {
            // Skipped when the one read before covers it, or when it is an
            // earlier version of the same report.
            if r.2 >= covered - 1 || n == REPORTS {
                continue;
            }
            out.push((n, r.0));
            covered = r.2;
            n += 1;
        }
    }
    // The newest of each half first.
    out.sort_by_key(|(n, _)| *n);
    out.into_iter().map(|(_, r)| r).collect()
}

fn report_json(r: &Report) -> String {
    let facts: Vec<Value> = r
        .facts
        .iter()
        .map(|f| json!([f.item.key(), f.start, f.end, f.value]))
        .collect();
    json!({ "number": r.number, "group": r.group, "facts": facts }).to_string()
}

fn report_from(s: &str) -> Option<Report> {
    let v: Value = serde_json::from_str(s).ok()?;
    Some(Report {
        number: v["number"].as_u64()?,
        group: v["group"].as_bool()?,
        facts: v["facts"]
            .as_array()?
            .iter()
            .filter_map(|f| {
                Some(Fact {
                    item: Item::from_key(f[0].as_str()?)?,
                    start: f[1].as_i64()?,
                    end: f[2].as_i64()?,
                    value: f[3].as_f64()?,
                })
            })
            .collect(),
    })
}

/// Where a report's figures end: a first half's carries its whole PDF
/// behind them (30 MB for a bank).
const ATTACHED: &str = "SemestralContenido ";
const SITE: &str = "https://www.cnmv.es/Portal";

fn list_reports(nif: &str) -> Result<Vec<(u64, bool, i32)>> {
    let url = format!("{SITE}/consultas/ifi/listaifi.aspx?nif={nif}");
    provider::get_text(&provider::agent(), &url).map(|html| listed(&html))
}

fn download(number: u64) -> Result<Report> {
    let bad = || Error::Bad("The CNMV's report can't be read.".into());
    let agent = provider::agent();
    let page = provider::get_text(&agent, &format!("{SITE}/aldia/detalleifialdia.aspx?nreg={number}"))?;
    let id = between(&page, "descargaxbrlipp.ashx?t={", "}").ok_or_else(bad)?;
    if !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err(bad());
    }
    let xml = provider::get_text_until(
        &agent,
        &format!("{SITE}/consultas/wuc/descargaxbrlipp.ashx?t=%7B{id}%7D"),
        Some(ATTACHED),
    )?;
    parse(&xml, number).ok_or_else(bad)
}

/// How many reports a company has here: the source check.
pub fn check() -> Result<usize> {
    list_reports("A-15075062").map(|l| l.len())
}

/// A company's accounts: the kept copy when it's under a day old, else
/// with the reports that are new, else the kept one whatever its age.
/// Reports never change, so each is downloaded once. A first visit takes a
/// while: `early` gets what the newest reports say as soon as they are in.
pub fn load(data_dir: &Path, of: &Listed, offline: bool, early: impl Fn(Company)) -> Result<Company> {
    let dir = data_dir.join("cnmv");
    let path = dir.join(format!("{}.json", of.ticker));
    let kept = std::fs::read_to_string(&path).ok().and_then(|s| company::from_json(&s));
    let now = crate::provider_now_ms();
    if let Some(c) = &kept
        && (offline || now - c.fetched_at < DAY_MS)
    {
        return Ok(c.clone());
    }
    if offline {
        return Err(Error::Offline);
    }
    let run = || -> Result<Company> {
        let none = || Error::Bad(format!("The CNMV has no accounts for {}.", of.ticker));
        let nif = table().find(|r| r.0 == of.ticker).ok_or_else(none)?.1;
        let one = |number: u64| -> Result<Option<Report>> {
            let file = dir.join(format!("{number}.json"));
            let have = std::fs::read_to_string(&file).ok().and_then(|s| report_from(&s));
            if have.is_some() {
                return Ok(have);
            }
            match download(number) {
                Ok(r) => {
                    company::write(&file, &report_json(&r));
                    Ok(Some(r))
                }
                // One that can't be read leaves its years empty.
                Err(Error::Bad(_)) => Ok(None),
                Err(e) => Err(e),
            }
        };
        // The site takes seconds to answer: a few at a time.
        let numbers = wanted(&list_reports(nif)?);
        let read = |numbers: &[u64]| -> Result<Vec<Report>> {
            let got: Vec<Result<Option<Report>>> = std::thread::scope(|s| {
                let workers: Vec<_> = (0..WORKERS)
                    .map(|w| {
                        let mine = numbers.iter().skip(w).step_by(WORKERS);
                        let one = &one;
                        s.spawn(move || mine.map(|n| one(*n)).collect::<Vec<_>>())
                    })
                    .collect();
                workers
                    .into_iter()
                    .flat_map(|w| w.join().unwrap_or_else(|_| vec![Err(Error::Offline)]))
                    .collect()
            });
            got.into_iter().filter_map(Result::transpose).collect()
        };
        let (newest, older) = numbers.split_at(numbers.len().min(WORKERS));
        let mut reports = read(newest)?;
        if let Some(c) = assemble(reports.clone(), of) {
            early(c);
        }
        reports.extend(read(older)?);
        assemble(reports, of).ok_or_else(none)
    };
    match run() {
        Ok(mut c) => {
            c.fetched_at = now;
            company::write(&path, &company::to_json(&c));
            Ok(c)
        }
        Err(e) => kept.ok_or(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(id: &str, dates: &[&str]) -> String {
        let p = match dates {
            [d] => format!("<xbrli:instant>{d}</xbrli:instant>"),
            _ => format!(
                "<xbrli:startDate>{}</xbrli:startDate><xbrli:endDate>{}</xbrli:endDate>",
                dates[0], dates[1]
            ),
        };
        format!("<xbrli:context id=\"{id}\"><xbrli:period>{p}</xbrli:period></xbrli:context>")
    }

    /// A made-up report: `(code, context, value)`.
    fn report(form: &str, half: u8, year: i32, figures: &[(&str, &str, &str)]) -> String {
        let end = if half == 1 { "06-30" } else { "12-31" };
        let last = year - 1;
        let mut s = format!(
            "<x><link:schemaRef href=\"http://www.cnmv.es/xbrl/ipp/{form}/2019-01-01/ipp_{form}_2019-01-01.xsd\" />"
        );
        for (id, y) in [
            ("Dcur_AcumuladoActualMiembro", year),
            ("Dcur_PeriodoActualMiembro", year),
            ("Dpre_AcumuladoAnteriorMiembro", last),
            ("Dpre_PeriodoAnteriorMiembro", last),
        ] {
            s += &context(id, &[&format!("{y}-01-01"), &format!("{y}-{end}")]);
        }
        s += &context(
            "Dcur_PeriodoCorrienteActualMiembro",
            &[&format!("{year}-07-01"), &format!("{year}-12-31")],
        );
        s += &context("Icur_PeriodoActualBalanceMiembro", &[&format!("{year}-{end}")]);
        s += &context("Ipre_PeriodoCierreAnteriorBalanceMiembro", &[&format!("{last}-12-31")]);
        for (code, id, v) in figures {
            s += &format!(
                "<ipp_{form}:I{code} contextRef=\"{id}\" unitRef=\"euro\" decimals=\"0\">{v}</ipp_{form}:I{code}>"
            );
        }
        s + "</x>"
    }

    const YTD: &str = "Dcur_AcumuladoActualMiembro";
    const BEFORE: &str = "Dpre_AcumuladoAnteriorMiembro";
    const SECOND: &str = "Dcur_PeriodoCorrienteActualMiembro";
    const FLOW: &str = "Dcur_PeriodoActualMiembro";
    const NOW: &str = "Icur_PeriodoActualBalanceMiembro";

    fn of() -> Listed {
        companies().into_iter().find(|c| c.ticker == "ITX.MC").unwrap()
    }

    #[test]
    fn halves_and_years_come_from_the_reports() {
        let first = report(
            "ge",
            1,
            2025,
            &[
                ("1205", YTD, "400"),
                ("1205", BEFORE, "380"),
                ("1300", YTD, "40"),
                ("1300", BEFORE, "35"),
                ("1435", FLOW, "50"),
                ("1442", FLOW, "-20"),
                ("1295", YTD, "0.40"),
                ("1100", NOW, "900"),
            ],
        );
        let year = report(
            "ge",
            2,
            2025,
            &[
                // The parent's alone, a percentage and a line left at zero.
                ("0205", YTD, "7"),
                ("1205", "Dcur_AcumuladoActualMiembro_PorcentajeMiembro", "100"),
                ("1245", YTD, "0"),
                ("1205", "Dcur_AcumuladoActualMiembro_ImporteMiembro", "1000"),
                ("1205", BEFORE, "900"),
                ("1205", SECOND, "600"),
                ("1300", YTD, "100"),
                ("1300", SECOND, "60"),
                ("1295", YTD, "1.00"),
                ("1435", FLOW, "130"),
                ("1442", FLOW, "-50"),
                ("1473", FLOW, "0"),
                ("1100", NOW, "950"),
                ("1120", NOW, "200"),
                ("1130", NOW, "300"),
                ("1195", NOW, "450"),
            ],
        );
        let reports = vec![parse(&year, 2).unwrap(), parse(&first, 1).unwrap()];
        assert!(reports[0].group);
        assert_eq!(report_from(&report_json(&reports[0])).as_ref(), Some(&reports[0]));
        let c = assemble(reports, &of()).unwrap();
        assert!(c.halves);
        let ends = |p: &[Period]| p.iter().map(|p| p.end.clone()).collect::<Vec<_>>();
        assert_eq!(ends(&c.years), ["2024-12-31", "2025-12-31"]);
        assert_eq!(ends(&c.quarters), ["2024-06-30", "2025-06-30", "2025-12-31"]);
        let y = &c.years[1];
        assert_eq!(y.get(Item::Revenue), Some(1000.0));
        assert_eq!(y.get(Item::OperatingIncome), None, "a zero is a blank");
        assert_eq!(y.get(Item::Buybacks), Some(0.0), "none bought is a figure");
        assert_eq!(y.get(Item::Liabilities), Some(500.0));
        assert_eq!(y.get(Item::Equity), Some(450.0));
        assert_eq!(y.free_cash(), Some(80.0));
        let h = &c.quarters[2];
        assert_eq!(h.get(Item::Revenue), Some(600.0));
        assert_eq!(h.get(Item::OperatingCash), Some(80.0), "the year less the first half");
        assert_eq!(h.get(Item::Eps), None, "per share doesn't subtract");
        assert_eq!(h.get(Item::Assets), Some(950.0));
        assert_eq!(c.trailing(Item::NetIncome), Some(100.0));
        assert_eq!(company::from_json(&company::to_json(&c)), Some(c));
    }

    #[test]
    fn banks_and_insurers_have_their_own_lines() {
        let bank = report(
            "en",
            2,
            2025,
            &[
                ("1505", YTD, "500"),
                ("1508", YTD, "120"),
                ("1509", YTD, "-20"),
                ("1521", YTD, "-200"),
                ("1572", YTD, "150"),
                ("1150", NOW, "9000"),
                ("1270", NOW, "700"),
                ("1380", NOW, "-50"),
                ("1450", NOW, "660"),
            ],
        );
        let c = assemble(vec![parse(&bank, 1).unwrap()], &of()).unwrap();
        let y = &c.years[0];
        assert_eq!(y.get(Item::Revenue), Some(600.0));
        assert_eq!(y.get(Item::NetIncome), Some(150.0));
        assert_eq!(y.get(Item::Equity), Some(650.0));
        let insurer = report(
            "se",
            1,
            2026,
            &[
                ("0201", YTD, "80"),
                ("0221", YTD, "20"),
                ("0300", YTD, "9"),
                ("0100", NOW, "400"),
                // The cash flows by the direct method.
                ("0435", FLOW, "0"),
                ("7435", FLOW, "12"),
                ("7471", FLOW, "-4"),
            ],
        );
        // No group: its own accounts are read.
        let r = parse(&insurer, 1).unwrap();
        assert!(!r.group);
        let c = assemble(vec![r], &of()).unwrap();
        assert!(c.years.is_empty());
        let h = &c.quarters[0];
        assert_eq!(h.get(Item::Revenue), Some(100.0));
        assert_eq!(h.get(Item::OperatingCash), Some(12.0));
        assert_eq!(h.get(Item::Dividends), Some(4.0));
        assert_eq!(parse("<html>Error</html>", 1), None);
    }

    #[test]
    fn one_report_of_every_two_is_read() {
        let row = |n: u64, t: &str| {
            format!(
                "<tr><td><a href=\"../../aldia/detalleifialdia.aspx?nreg={n}\">09/09/2026</a></td><td class=\"x\"> {t} </td></tr>"
            )
        };
        let html = [
            row(9, "I semestre de 2026-2027 individual y consolidado"),
            row(8, "II semestre de 2025-2026 individual y consolidado"),
            row(7, "II semestre de 2025-2026 individual y consolidado"),
            row(6, "I semestre de 2025 individual y consolidado"),
            row(5, "III trimestre de 2024"),
            row(4, "II semestre de 2024 individual"),
            row(3, "I semestre de 2024 individual"),
            row(2, "II semestre de 2023 individual"),
            row(1, "II semestre de 2015 individual"),
        ]
        .concat();
        let all = listed(&html);
        assert_eq!(all.len(), 7, "{all:?}");
        assert_eq!(all[0], (9, false, 2026));
        assert_eq!(wanted(&all), [8, 9, 2, 3]);
        // The first of 2023, sent again after 2025's.
        assert_eq!(wanted(&[(3, true, 2023), (2, true, 2025), (1, true, 2023)]), [2, 3]);
    }

    #[test]
    fn the_table_is_whole() {
        let all = companies();
        assert_eq!(all.len(), 111);
        for c in &all {
            assert!(c.ticker.ends_with(".MC") && c.cik > 0 && !c.name.is_empty(), "{c:?}");
        }
        let mut ids: Vec<u64> = all.iter().map(|c| c.cik).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 111);
        for (typed, ticker) in [
            ("telefonica", "TEF.MC"),
            ("inditex", "ITX.MC"),
            ("iberia", "IAG.MC"),
            ("san", "SAN.MC"),
        ] {
            let hits = company::find(&all, typed, 3);
            assert_eq!(hits[0].ticker, ticker, "{typed}");
        }
        assert_eq!(of().symbol().as_deref(), Some("YAHOO:ITX.MC"));
    }
}
