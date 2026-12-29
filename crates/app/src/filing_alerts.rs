//! Alerts on a US company's filings: the SEC's list is asked for in the
//! background while such an alert is on, and what wasn't there before
//! fires it, said in plain words. The app and the background process share
//! what's been seen (`Store`), so neither tells the same news twice.

use crate::i18n::{nt, tr, trf};
use crate::research::filings_page::{about, dollars, person, role};
use opentern_core::Store;
use opentern_data::filings::{self, Filings};
use opentern_engine::alerts::{Alert, Freq};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

/// How often each company is asked about.
const EVERY_MS: i64 = 10 * 60_000;
/// A notice read late counts if its trade is this close to when the alert
/// was made: they have two working days to file.
const LATE_DAYS: i64 = 7;
/// Kept per alert; a company's year has fewer.
const MOST: usize = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Both,
    Filings,
    Trades,
}

impl What {
    pub const ALL: [What; 3] = [What::Both, What::Filings, What::Trades];

    fn key(self) -> &'static str {
        match self {
            What::Both => "ALL",
            What::Filings => "FILINGS",
            What::Trades => "TRADES",
        }
    }

    pub fn label(self) -> &'static str {
        tr(match self {
            What::Both => nt!("Filings and executives' trades"),
            What::Filings => nt!("The company's filings"),
            What::Trades => nt!("Executives' purchases and sales"),
        })
    }
}

/// The identity these alerts watch: "SEC:320193:TRADES".
pub fn series(cik: u64, what: What) -> String {
    format!("SEC:{cik}:{}", what.key())
}

pub fn parse(series: &str) -> Option<(u64, What)> {
    let (cik, what) = series.strip_prefix("SEC:")?.split_once(':')?;
    let what = What::ALL.into_iter().find(|w| w.key() == what)?;
    Some((cik.parse().ok()?, what))
}

pub fn of(a: &Alert) -> Option<(u64, What)> {
    parse(a.condition.series_id()?)
}

/// What there is to tell: an identity, and the words.
fn news(f: &Filings, what: What, since: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if what != What::Trades {
        out.extend(
            f.latest
                .iter()
                .map(|x| (x.url.clone(), format!("{} ({})", about(x), x.form))),
        );
    }
    if what != What::Filings {
        for x in f.trades.iter().filter(|x| x.date.as_str() >= since) {
            let who = format!("{} ({})", person(&x.who), role(x));
            let sum = dollars(x.amount().abs());
            let text = match x.shares > 0.0 {
                true => trf!("{} bought {}", who, sum),
                false => trf!("{} sold {}", who, sum),
            };
            out.push((x.url.clone(), text));
        }
    }
    out
}

type Answer = (u64, Result<Filings, String>);

#[derive(Default)]
pub struct Watch {
    asked: HashMap<u64, i64>,
    busy: Option<mpsc::Receiver<Answer>>,
    errors: HashMap<u64, String>,
}

fn key(id: i64) -> String {
    format!("filings_seen:{id}")
}

impl Watch {
    /// Why an alert's company can't be watched now.
    pub fn error(&self, a: &Alert) -> Option<&str> {
        self.errors.get(&of(a)?.0).map(String::as_str)
    }

    /// Asks for the companies whose turn it is, one at a time, and gives
    /// the alerts with something new, and what.
    pub fn poll(&mut self, store: &mut Store, list: &[Alert], dir: &Path, demo: bool, now: i64) -> Vec<(i64, String)> {
        let mine: Vec<(&Alert, u64, What)> = list
            .iter()
            .filter(|a| a.active && !a.expired(now))
            .filter_map(|a| of(a).map(|(c, w)| (a, c, w)))
            .collect();
        let mut out = Vec::new();
        match self.busy.as_ref().map(|b| b.try_recv()) {
            Some(Err(mpsc::TryRecvError::Empty)) => return out,
            Some(Ok((cik, Ok(f)))) => {
                self.errors.remove(&cik);
                for (a, _, what) in mine.iter().filter(|x| x.1 == cik) {
                    out.extend(tell(store, a, *what, &f, now).map(|s| (a.id, s)));
                }
            }
            Some(Ok((cik, Err(e)))) => {
                self.errors.insert(cik, e);
            }
            _ => {}
        }
        self.busy = None;
        let due = |cik: &u64| self.asked.get(cik).is_none_or(|t| now - t >= EVERY_MS);
        let Some(cik) = mine.iter().map(|x| x.1).find(due) else {
            return out;
        };
        self.asked.insert(cik, now);
        let contact = store.value(crate::research::company_page::CONTACT);
        let dir: PathBuf = dir.to_path_buf();
        let (tx, rx) = mpsc::channel();
        let run = move || {
            let r = filings::load_within(&dir, cik, contact.as_deref(), demo, EVERY_MS / 2);
            let _ = tx.send((cik, r.map_err(|e| e.to_string())));
        };
        if std::thread::Builder::new().name("sec-alerts".into()).spawn(run).is_ok() {
            self.busy = Some(rx);
        }
        out
    }
}

/// What's new for an alert since it last looked, and marks it as seen. The
/// first look only takes note.
fn tell(store: &mut Store, a: &Alert, what: What, f: &Filings, now: i64) -> Option<String> {
    let quiet = i64::from(a.cooldown_mins) * 60_000;
    if a.last_fired.is_some_and(|t| now - t < quiet) {
        return None;
    }
    let made = opentern_data::history::today_utc(a.created);
    let since = opentern_data::history::add_days(&made, -LATE_DAYS);
    let all = news(f, what, &since);
    let kept: Option<Vec<String>> = store
        .value(&key(a.id))
        .and_then(|s| serde_json::from_str::<(String, Vec<String>)>(&s).ok())
        // Another company or another choice starts over.
        .filter(|k| Some(k.0.as_str()) == a.condition.series_id())
        .map(|k| k.1);
    let first = kept.is_none();
    let mut seen = kept.unwrap_or_default();
    let known: BTreeSet<String> = seen.iter().cloned().collect();
    let new: Vec<&(String, String)> = all.iter().filter(|x| !known.contains(&x.0)).collect();
    if new.is_empty() && !first {
        return None;
    }
    for (id, _) in &new {
        if !seen.contains(id) {
            seen.push(id.clone());
        }
    }
    let extra = seen.len().saturating_sub(MOST);
    seen.drain(..extra);
    let text = serde_json::to_string(&(a.condition.series_id()?, &seen)).ok()?;
    // Not noted, it would be told again and again.
    store.set_value(&key(a.id), &text).ok()?;
    if first {
        return None;
    }
    let mut lines: Vec<String> = Vec::new();
    for (_, s) in new {
        if !lines.contains(s) {
            lines.push(s.clone());
        }
    }
    let more = lines.len().saturating_sub(3);
    lines.truncate(3);
    let mut s = lines.join(" · ");
    if more > 0 {
        s = format!("{s} · +{more}");
    }
    let own = a.message.trim();
    if !own.is_empty() {
        s = format!("{own}: {s}");
    }
    Some(s)
}

/// Whether it stops after the first time, or tells each one.
pub fn freq_label(f: Freq) -> &'static str {
    match f {
        Freq::Once => tr(f.name()),
        _ => tr("Every time"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentern_data::filings::{Filing, Trade};
    use opentern_engine::alerts::{Condition, Coverage};

    fn filing(url: &str, items: &str) -> Filing {
        Filing {
            form: "8-K".into(),
            date: "2026-12-01".into(),
            items: items.into(),
            url: url.into(),
        }
    }

    #[test]
    fn only_what_is_new_is_told_and_once() {
        let dir = std::env::temp_dir().join(format!("filing-alerts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = Store::open(&dir).unwrap();
        let day = 86_400_000;
        let now = 20_000 * day;
        let mut a = Alert {
            id: 3,
            created: now,
            condition: Condition::NewValue {
                series: series(7, What::Both),
                label: "Example".into(),
                coverage: Coverage::PcOnly,
            },
            ..Alert::default()
        };
        assert_eq!(of(&a), Some((7, What::Both)));
        let mut f = Filings {
            latest: vec![filing("a", "2.02")],
            ..Default::default()
        };
        let mut look = |a: &Alert, f: &Filings, at: i64| tell(&mut store, a, of(a).unwrap().1, f, at);
        assert_eq!(look(&a, &f, now), None, "what there was isn't news");
        f.latest.insert(0, filing("b", "5.02"));
        let trade = |url: &str, days: i64| Trade {
            date: opentern_data::history::today_utc(now - days * day),
            who: "DOE JANE".into(),
            title: "CFO".into(),
            director: false,
            owner: false,
            shares: 100.0,
            price: Some(200.0),
            planned: false,
            url: url.into(),
        };
        f.trades = vec![trade("c", 2), trade("d", 90)];
        let told = "Changes in executives or directors (8-K) · Doe Jane (CFO) bought $20K";
        a.cooldown_mins = 60;
        a.last_fired = Some(now);
        assert_eq!(look(&a, &f, now + 1), None, "it waits its quiet time");
        assert_eq!(
            look(&a, &f, now + day).as_deref(),
            Some(told),
            "and the old one isn't news"
        );
        assert_eq!(look(&a, &f, now + 2 * day), None);
        a.message = "Sell half".into();
        f.latest.insert(0, filing("e", "2.02"));
        assert_eq!(look(&a, &f, now + 2 * day).as_deref(), Some("Sell half: Results (8-K)"));
        a.condition = Condition::NewValue {
            series: series(8, What::Trades),
            label: "Other".into(),
            coverage: Coverage::PcOnly,
        };
        assert_eq!(look(&a, &f, now + 3 * day), None, "another company starts over");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
