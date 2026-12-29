//! Private rounds in the US: the notices companies and funds file
//! with the SEC when they raise money without a public offering
//! (Form D). Source and format checked 2026-12-29 against the SEC's
//! "Form D data sets" page and its field guide; the SEC refuses
//! requests from the build machine, so the first download on the
//! user's computer is the live check, and a failure is recorded and
//! shown, never papered over.
//!
//! - One zip per quarter (about 3.5 MB), published after it ends.
//!   Their folder changes between quarters, so the addresses are
//!   read from the page and never built. The last eight are kept
//!   up to date; older ones stay once stored.
//! - Only new notices are stored. An amendment repeats the running
//!   total of an offering already counted.
//! - Figures are as the filer typed them on the day: later sales,
//!   and rounds nobody filed, are missing. There are no investors'
//!   names or valuations in a Form D, and the people it does name
//!   are left out here.
//!
//! Licence: SEC public filings, free to copy and store citing the
//! SEC. Fair access: an identified app, a few requests at a time.
//!
//! Privacy: the SEC receives the user's IP and, if they saved one, the
//! contact email it asks for (`sec.rs`). Nothing else leaves the
//! computer.

use crate::history::{History, add_days};
use crate::provider::{self, Error, Result};
use rusqlite::params;
use std::collections::HashMap;
use std::io::Read;

pub const PAGE: &str = "https://www.sec.gov/data-research/sec-markets-data/form-d-data-sets";
/// The source's id in the catalogue and the sync log.
pub const SOURCE: &str = "sec-form-d";
/// Quarters kept up to date.
const QUARTERS: usize = 8;

/// One notice, as filed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub accession: String,
    /// `YYYY-MM-DD`.
    pub filed: String,
    pub cik: u64,
    pub issuer: String,
    /// US state or country, in the SEC's words.
    pub place: String,
    pub industry: String,
    /// A pooled investment fund raising from its investors, rather
    /// than a company raising for itself.
    pub fund: bool,
    /// Sold so far, in dollars.
    pub sold: f64,
    /// The whole offering; `None` when it was filed as indefinite.
    pub offered: Option<f64>,
    pub investors: i64,
}

impl Notice {
    /// The filing on the SEC's site.
    pub fn url(&self) -> String {
        format!(
            "https://www.sec.gov/Archives/edgar/data/{}/{}/",
            self.cik,
            self.accession.replace('-', "")
        )
    }
}

/// The quarters the page links to, newest first: (`2026q3`, address).
pub fn parse_page(html: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = html
        .split(['"', '\''])
        .filter_map(|href| {
            let name = href.rsplit('/').next()?.to_ascii_lowercase();
            let quarter = name.strip_suffix("_d.zip")?;
            let (year, q) = quarter.split_once('q')?;
            let valid = year.len() == 4 && year.parse::<u16>().is_ok() && matches!(q, "1" | "2" | "3" | "4");
            // Only the SEC's own site, whatever the page links to.
            let url = match href.strip_prefix('/') {
                Some(path) if !path.starts_with('/') => format!("https://www.sec.gov/{path}"),
                _ if href.starts_with("https://www.sec.gov/") => href.to_string(),
                _ => return None,
            };
            valid.then(|| (quarter.to_string(), url))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// `30-SEP-2026`, `30-SEP-26` or `2026-09-30` as `2026-09-30`.
fn date(text: &str) -> Option<String> {
    let parts: Vec<&str> = text.split_whitespace().next()?.split('-').collect();
    let [a, b, c] = parts[..] else { return None };
    let (year, month, day) = if a.len() == 4 {
        (a.parse().ok()?, b.parse().ok()?, c.parse().ok()?)
    } else {
        let months = [
            "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
        ];
        let month = months.iter().position(|m| m.eq_ignore_ascii_case(b))? as i8 + 1;
        let year: i16 = c.parse().ok()?;
        (if year < 100 { year + 2000 } else { year }, month, a.parse().ok()?)
    };
    Some(jiff::civil::Date::new(year, month, day).ok()?.to_string())
}

/// A tab-separated table read by its header's names.
struct Table<'a> {
    columns: HashMap<String, usize>,
    rows: Vec<Vec<&'a str>>,
}

impl<'a> Table<'a> {
    fn read(text: &'a str) -> Table<'a> {
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        let columns = lines
            .next()
            .unwrap_or_default()
            .split('\t')
            .enumerate()
            .map(|(i, c)| (c.trim().to_ascii_uppercase(), i))
            .collect();
        let rows = lines.map(|l| l.split('\t').map(str::trim).collect()).collect();
        Table { columns, rows }
    }

    fn cell(&self, row: &[&'a str], column: &str) -> &'a str {
        self.columns
            .get(column)
            .and_then(|i| row.get(*i))
            .copied()
            .unwrap_or_default()
    }
}

fn yes(text: &str) -> bool {
    matches!(text.to_ascii_lowercase().as_str(), "true" | "yes" | "y" | "1")
}

/// The new notices in a quarter's three tables.
pub fn parse_tables(submissions: &str, issuers: &str, offerings: &str) -> Vec<Notice> {
    let submissions = Table::read(submissions);
    let filed: HashMap<&str, String> = submissions
        .rows
        .iter()
        .filter_map(|r| {
            Some((
                submissions.cell(r, "ACCESSIONNUMBER"),
                date(submissions.cell(r, "FILING_DATE"))?,
            ))
        })
        .collect();
    let issuers = Table::read(issuers);
    let primary: HashMap<&str, &Vec<&str>> = issuers
        .rows
        .iter()
        .filter(|r| yes(issuers.cell(r, "IS_PRIMARYISSUER_FLAG")))
        .map(|r| (issuers.cell(r, "ACCESSIONNUMBER"), r))
        .collect();
    let offerings = Table::read(offerings);
    offerings
        .rows
        .iter()
        .filter_map(|r| {
            let cell = |c| offerings.cell(r, c);
            let accession = cell("ACCESSIONNUMBER");
            let issuer = primary.get(accession)?;
            let of = |c| issuers.cell(issuer, c);
            // Without the column there is no telling notices from
            // amendments, so nothing is read.
            if !offerings.columns.contains_key("ISAMENDMENT") || yes(cell("ISAMENDMENT")) {
                return None;
            }
            let industry = cell("INDUSTRYGROUPTYPE");
            Some(Notice {
                accession: accession.to_string(),
                filed: filed.get(accession)?.clone(),
                cik: of("CIK").parse().ok()?,
                issuer: of("ENTITYNAME").to_string(),
                place: of("STATEORCOUNTRYDESCRIPTION").to_string(),
                industry: industry.to_string(),
                fund: industry.eq_ignore_ascii_case("Pooled Investment Fund")
                    || yes(cell("ISPOOLEDINVESTMENTFUNDTYPE")),
                sold: cell("TOTALAMOUNTSOLD").parse().ok().filter(|v: &f64| *v >= 0.0)?,
                // "Indefinite" is an answer, not an amount.
                offered: cell("TOTALOFFERINGAMOUNT").parse().ok(),
                investors: cell("TOTALNUMBERALREADYINVESTED").parse().unwrap_or(0),
            })
        })
        .collect()
}

/// The new notices in a quarter's zip, whatever folder they are in.
pub fn parse_zip(bytes: &[u8]) -> Result<Vec<Notice>> {
    let bad = |e: String| Error::Bad(format!("SEC Form D file: {e}"));
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| bad(e.to_string()))?;
    let mut table = |want: &str| -> Result<String> {
        let name = zip
            .file_names()
            .flatten()
            .find(|n| {
                n.rsplit('/')
                    .next()
                    .is_some_and(|f| f.eq_ignore_ascii_case(&format!("{want}.tsv")))
            })
            .map(|n| n.to_string())
            .ok_or_else(|| bad(format!("no {want} table")))?;
        let entry = zip.by_name(&name).map_err(|e| bad(e.to_string()))?;
        let mut raw = Vec::new();
        // A quarter's tables are a few MB: far more is not one of them.
        entry
            .take(256 * 1024 * 1024)
            .read_to_end(&mut raw)
            .map_err(|e| bad(e.to_string()))?;
        Ok(String::from_utf8_lossy(&raw).into_owned())
    };
    let notices = parse_tables(&table("FORMDSUBMISSION")?, &table("ISSUERS")?, &table("OFFERING")?);
    if notices.is_empty() {
        return Err(bad("no notices in it".into()));
    }
    Ok(notices)
}

fn get(url: &str) -> Result<Vec<u8>> {
    crate::sec::get_bytes(url)?.ok_or_else(|| Error::Bad("The SEC no longer has this file.".into()))
}

fn create(h: &History) -> Result<()> {
    h.conn()
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS form_d (
                accession TEXT PRIMARY KEY,
                quarter TEXT NOT NULL,
                filed TEXT NOT NULL,
                cik INTEGER NOT NULL,
                issuer TEXT NOT NULL,
                place TEXT NOT NULL,
                industry TEXT NOT NULL,
                fund INTEGER NOT NULL,
                sold REAL NOT NULL,
                offered REAL,
                investors INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS form_d_quarter ON form_d (quarter, fund, sold);",
        )
        .map_err(|e| Error::Bad(e.to_string()))
}

/// Stores a quarter's notices, all or none.
pub fn store(h: &mut History, quarter: &str, notices: &[Notice]) -> Result<()> {
    create(h)?;
    let db = |e: rusqlite::Error| Error::Bad(e.to_string());
    let tx = h.conn_mut().transaction().map_err(db)?;
    {
        let mut put = tx
            .prepare(
                "INSERT OR REPLACE INTO form_d (accession, quarter, filed, cik, issuer, place,
                     industry, fund, sold, offered, investors)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )
            .map_err(db)?;
        for n in notices {
            put.execute(params![
                n.accession,
                quarter,
                n.filed,
                n.cik as i64,
                n.issuer,
                n.place,
                n.industry,
                n.fund,
                n.sold,
                n.offered,
                n.investors
            ])
            .map_err(db)?;
        }
    }
    tx.commit().map_err(db)
}

/// Downloads the quarters the SEC has published and this computer
/// has not stored, newest first. Asks at most every three days. Runs
/// on the caller's thread.
pub fn update() -> Result<usize> {
    let mut h = History::open()?;
    create(&h)?;
    if provider::now_ms() - h.sync_status(SOURCE).0 < 72 * 3_600_000 {
        return Ok(0);
    }
    let result = download(&mut h);
    let error = result.as_ref().err().map(|e| e.to_string());
    h.record_sync(SOURCE, error.is_none(), error.as_deref());
    result
}

/// The newest quarter's notices, straight from the SEC.
pub(crate) fn latest() -> Result<Vec<Notice>> {
    let pages = parse_page(&String::from_utf8_lossy(&get(PAGE)?));
    match pages.iter().max() {
        Some((_, url)) => parse_zip(&get(url)?),
        None => Ok(Vec::new()),
    }
}

fn download(h: &mut History) -> Result<usize> {
    let quarters = parse_page(&String::from_utf8_lossy(&get(PAGE)?));
    if quarters.is_empty() {
        return Err(Error::Bad("The SEC's Form D page lists no files.".into()));
    }
    let have: Vec<String> = totals(h).into_iter().map(|q| q.quarter).collect();
    let mut done = 0;
    for (quarter, url) in quarters.iter().take(QUARTERS) {
        if !have.contains(quarter) {
            store(h, quarter, &parse_zip(&get(url)?)?)?;
            done += 1;
        }
    }
    Ok(done)
}

/// What companies (funds apart) raised in one quarter.
#[derive(Clone, Debug, PartialEq)]
pub struct Quarter {
    pub quarter: String,
    pub notices: i64,
    pub sold: f64,
}

/// Every stored quarter, oldest first, funds apart.
pub fn totals(h: &History) -> Vec<Quarter> {
    let Ok(mut q) = h.conn().prepare(
        "SELECT quarter, SUM(fund = 0), COALESCE(SUM(CASE WHEN fund = 0 THEN sold END), 0)
         FROM form_d GROUP BY quarter ORDER BY quarter",
    ) else {
        return Vec::new();
    };
    q.query_map([], |r| {
        Ok(Quarter {
            quarter: r.get(0)?,
            notices: r.get(1)?,
            sold: r.get(2)?,
        })
    })
    .map(|rows| rows.flatten().collect())
    .unwrap_or_default()
}

/// A quarter's notices, the largest sums first.
pub fn notices(h: &History, quarter: &str, fund: bool) -> Vec<Notice> {
    let Ok(mut q) = h.conn().prepare(
        "SELECT accession, filed, cik, issuer, place, industry, fund, sold, offered, investors
         FROM form_d WHERE quarter = ?1 AND fund = ?2 ORDER BY sold DESC, issuer",
    ) else {
        return Vec::new();
    };
    q.query_map(params![quarter, fund], |r| {
        Ok(Notice {
            accession: r.get(0)?,
            filed: r.get(1)?,
            cik: r.get::<_, i64>(2)? as u64,
            issuer: r.get(3)?,
            place: r.get(4)?,
            industry: r.get(5)?,
            fund: r.get(6)?,
            sold: r.get(7)?,
            offered: r.get(8)?,
            investors: r.get(9)?,
        })
    })
    .map(|rows| rows.flatten().collect())
    .unwrap_or_default()
}

/// One industry's quarter, and what it raised in the same quarter a
/// year earlier when that one is stored.
#[derive(Clone, Debug, PartialEq)]
pub struct Industry {
    pub name: String,
    pub notices: i64,
    pub sold: f64,
    pub year_ago: Option<f64>,
}

/// The same quarter a year earlier (`2026q3` → `2025q3`).
pub fn year_before(quarter: &str) -> Option<String> {
    let (year, q) = quarter.split_once('q')?;
    Some(format!("{}q{q}", year.parse::<u16>().ok()? - 1))
}

/// Companies' money by industry, the largest first.
pub fn industries(h: &History, quarter: &str) -> Vec<Industry> {
    let read = |quarter: &str| -> Vec<(String, i64, f64)> {
        let Ok(mut q) = h.conn().prepare(
            "SELECT industry, COUNT(*), SUM(sold) FROM form_d
             WHERE quarter = ?1 AND fund = 0 GROUP BY industry ORDER BY 3 DESC",
        ) else {
            return Vec::new();
        };
        q.query_map([quarter], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    };
    let before: HashMap<String, f64> = year_before(quarter)
        .map(|q| read(&q).into_iter().map(|(name, _, sold)| (name, sold)).collect())
        .unwrap_or_default();
    read(quarter)
        .into_iter()
        .map(|(name, notices, sold)| Industry {
            year_ago: before.get(&name).copied(),
            name,
            notices,
            sold,
        })
        .collect()
}

/// Made-up notices for the tests of this crate and the app; nothing in
/// the app itself calls it.
#[doc(hidden)]
pub fn sample(h: &mut History, quarters: &[&str]) -> Result<()> {
    let industries = [
        "Other Technology",
        "Biotechnology",
        "Commercial Real Estate",
        "Pooled Investment Fund",
    ];
    for (k, quarter) in quarters.iter().enumerate() {
        let list: Vec<Notice> = (0..40)
            .map(|i| Notice {
                accession: format!("0000000000-{k:02}-{i:06}"),
                filed: add_days("2026-07-01", i),
                cik: 1,
                issuer: format!("Sample Company {}", i + 1),
                place: ["CALIFORNIA", "NEW YORK", "TEXAS"][i as usize % 3].into(),
                industry: industries[i as usize % 4].into(),
                fund: i % 4 == 3,
                sold: ((40 - i) * (k as i64 + 4)) as f64 * 250_000.0,
                offered: (i % 5 != 0).then_some(((44 - i) * (k as i64 + 4)) as f64 * 250_000.0),
                investors: 1 + i % 17,
            })
            .collect();
        store(h, quarter, &list)?;
    }
    h.record_sync(SOURCE, true, None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_every_quarter_wherever_the_page_keeps_it() {
        let html = r#"<a href="/files/structureddata/data/form-d-data-sets/2026q1_d.zip">Q1</a>
            <a href="https://www.sec.gov/files/datastandardsinnovation/data/form-d-data-sets/2026q3_d.zip">Q3</a>
            <a href="/files/x/2026q3_d.zip">again</a><a href="/files/formd.pdf">guide</a>
            <a href="https://elsewhere.example/2026q2_d.zip">no</a><a href="//elsewhere.example/2025q4_d.zip">no</a>"#;
        let got = parse_page(html);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].0, "2026q3");
        assert!(got[0].1.contains("datastandardsinnovation"));
        assert_eq!(
            got[1].1,
            "https://www.sec.gov/files/structureddata/data/form-d-data-sets/2026q1_d.zip"
        );
    }

    #[test]
    fn dates_come_in_three_shapes() {
        for text in ["30-SEP-2026", "30-Sep-26", "2026-09-30", "2026-09-30 17:30:00"] {
            assert_eq!(date(text).as_deref(), Some("2026-09-30"), "{text}");
        }
        assert_eq!(date("31-FEB-2026"), None);
        assert_eq!(date(""), None);
    }

    const SUBMISSIONS: &str = "ACCESSIONNUMBER\tFILE_NUM\tFILING_DATE\tSUBMISSIONTYPE\n\
        a-26-1\t021-1\t30-SEP-2026\tD\na-26-2\t021-2\t01-JUL-2026\tD/A\na-26-3\t021-3\t02-JUL-2026\tD\n";
    const ISSUERS: &str = "ACCESSIONNUMBER\tIS_PRIMARYISSUER_FLAG\tCIK\tENTITYNAME\tSTATEORCOUNTRYDESCRIPTION\n\
        a-26-1\tYES\t0001234567\tAcme \"Labs\" Inc\tCALIFORNIA\na-26-1\tNO\t2\tAcme Two\tTEXAS\n\
        a-26-2\tYES\t3\tOld Round LLC\tTEXAS\na-26-3\tYES\t4\tSome Fund LP\tCAYMAN ISLANDS\n";
    const OFFERINGS: &str = "ACCESSIONNUMBER\tINDUSTRYGROUPTYPE\tISAMENDMENT\tISPOOLEDINVESTMENTFUNDTYPE\tTOTALOFFERINGAMOUNT\tTOTALAMOUNTSOLD\tTOTALNUMBERALREADYINVESTED\n\
        a-26-1\tBiotechnology\tfalse\t\t5000000\t1250000\t7\n\
        a-26-2\tOther\ttrue\t\t9\t9\t1\n\
        a-26-3\tPooled Investment Fund\tfalse\ttrue\tIndefinite\t800\t2\n";

    #[test]
    fn reads_new_notices_with_their_primary_issuer() {
        let got = parse_tables(SUBMISSIONS, ISSUERS, OFFERINGS);
        assert_eq!(got.len(), 2, "the amendment is not a new round");
        let acme = &got[0];
        assert_eq!((acme.issuer.as_str(), acme.cik), ("Acme \"Labs\" Inc", 1_234_567));
        assert_eq!((acme.sold, acme.offered, acme.investors), (1.25e6, Some(5e6), 7));
        assert_eq!((acme.filed.as_str(), acme.fund), ("2026-09-30", false));
        assert_eq!(acme.url(), "https://www.sec.gov/Archives/edgar/data/1234567/a261/");
        assert_eq!((got[1].fund, got[1].offered), (true, None));
        let unknown = OFFERINGS.replace("ISAMENDMENT", "SOMETHINGELSE");
        assert!(parse_tables(SUBMISSIONS, ISSUERS, &unknown).is_empty());
    }

    #[test]
    fn reads_the_tables_from_a_zip_in_any_folder() {
        use std::io::Write;
        let mut buf = Vec::new();
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        for (name, text) in [
            ("FORMDSUBMISSION", SUBMISSIONS),
            ("ISSUERS", ISSUERS),
            ("OFFERING", OFFERINGS),
        ] {
            w.start_file(format!("2026Q3_d/{name}.tsv"), zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(text.as_bytes()).unwrap();
        }
        w.finish().unwrap();
        assert_eq!(parse_zip(&buf).unwrap().len(), 2);
        assert!(parse_zip(b"<html>no</html>").is_err());
    }

    #[test]
    fn a_quarter_adds_up_by_industry_without_the_funds() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::open_at(&dir.path().join("history.db")).unwrap();
        assert!(totals(&h).is_empty(), "nothing stored yet");
        sample(&mut h, &["2025q3", "2026q3"]).unwrap();
        sample(&mut h, &["2025q3", "2026q3"]).unwrap();
        let all = totals(&h);
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].notices, 30, "storing again replaces");
        let by = industries(&h, "2026q3");
        assert_eq!(by.len(), 3);
        assert!((by.iter().map(|i| i.sold).sum::<f64>() - all[1].sold).abs() < 1.0);
        assert!(by.iter().all(|i| i.year_ago.is_some_and(|y| y < i.sold)));
        let funds = notices(&h, "2026q3", true);
        assert!(funds.len() == 10 && funds.windows(2).all(|w| w[0].sold >= w[1].sold));
    }

    /// Fills the database in `OPENTERN_DATA_DIR` for a screenshot.
    #[test]
    #[ignore = "writes to OPENTERN_DATA_DIR"]
    fn seed_a_still() {
        assert!(std::env::var_os("OPENTERN_DATA_DIR").is_some());
        let quarters = [
            "2024q4", "2025q1", "2025q2", "2025q3", "2025q4", "2026q1", "2026q2", "2026q3",
        ];
        sample(&mut History::open().unwrap(), &quarters).unwrap();
    }
}
