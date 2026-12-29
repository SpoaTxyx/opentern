//! Settings → Data providers → "Check every source": one light request to
//! each source this app can use, to see from this computer which answer,
//! how recent their data is and what goes wrong with the rest.
//!
//! A source added to `sources::CATALOG` needs a row in `how` (a test says
//! so). Sources with a small free quota aren't asked: their last real sync,
//! in the local history, is what's shown.
//!
//! Nothing here carries a price, a key, an address or a path: the results
//! are meant to be sent to whoever is helping (`scrub`).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use opentern_core::{Symbol, Timeframe, Unit};

use crate::central_banks::Bank;
use crate::check::{Keyed, Problem, problem};
use crate::creds::Credentials;
use crate::fred::Observation;
use crate::history::{History, add_days, today_utc};
use crate::official_news::{self, Outlet};
use crate::provider::{Error, Provider, Result, now_ms};
use crate::sources::{CATALOG, Source};

/// What a source sent back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Got {
    /// The newest date in it (`YYYY-MM-DD`), when it's dated.
    pub latest: Option<String>,
    pub rows: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It answered with data as recent as it should be.
    Fresh(Got),
    /// It answered, but its newest data is older than it should be.
    Old(Got),
    /// It answered with nothing in it.
    Empty,
    /// It needs a key and there's none on this computer.
    NoKey,
    /// Not asked, so its small free quota isn't spent: see `last_sync`.
    Quota,
    Failed(Problem),
}

#[derive(Clone, Debug)]
pub struct Probe {
    pub source: &'static Source,
    pub outcome: Outcome,
    pub took_ms: u64,
    /// Its last sync into the local history: when it last worked (0:
    /// never) and what went wrong since, if anything.
    pub last_sync: (i64, Option<String>),
}

/// What a source's answer means at a glance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Good,
    Warn,
    Bad,
    NoKey,
}

impl Probe {
    pub fn verdict(&self) -> Verdict {
        match &self.outcome {
            Outcome::Fresh(_) => Verdict::Good,
            Outcome::Old(_) => Verdict::Warn,
            Outcome::Empty | Outcome::Failed(_) => Verdict::Bad,
            Outcome::NoKey => Verdict::NoKey,
            Outcome::Quota if self.last_sync.1.is_some() => Verdict::Bad,
            Outcome::Quota if self.last_sync.0 == 0 => Verdict::Warn,
            Outcome::Quota => Verdict::Good,
        }
    }
}

type Ask = fn(&Credentials, &str) -> Result<Got>;

enum How {
    /// The newest daily bars of a symbol.
    Bars(&'static str),
    /// A request of its own, and how many days old its newest data can be
    /// (None: not dated).
    Ask(Ask, Option<i64>),
    /// Its free quota is too small to spend on a check.
    Quota,
    /// Computed here from other sources' data: nothing to ask.
    Local,
}

/// How old the newest data can be before it's worth a look, from how often
/// it's published: the period, the usual delay and a holiday.
const DAILY: i64 = 10;
const WEEKLY: i64 = 25;
const MONTHLY: i64 = 130;
const QUARTERLY: i64 = 290;
const ANNUAL: i64 = 930;
/// Press releases: August goes by with few.
const QUIET: i64 = 45;

fn how(id: &str) -> Option<How> {
    Some(match id {
        "binance" => How::Bars("BINANCE:BTCUSDT"),
        "bybit" => How::Bars("BYBIT:BTCUSDT"),
        "okx" => How::Bars("OKX:BTCUSDT"),
        "coinbase" => How::Bars("COINBASE:BTCUSD"),
        "kraken" => How::Bars("KRAKEN:BTCUSD"),
        "bitfinex" => How::Bars("BITFINEX:BTCUSD"),
        "gemini" => How::Bars("GEMINI:BTCUSD"),
        "hyperliquid" => How::Bars("HYPERLIQUID:BTCUSDC.P"),
        "yahoo" | "alpaca" => How::Bars("NASDAQ:AAPL"),
        "oanda" => How::Bars("OANDA:EURUSD"),
        "upstox" => How::Bars("NSE:RELIANCE"),
        "ibkr" => How::Bars("IBKR:AAPL"),
        "twelvedata" => How::Ask(
            |c, _| {
                // Not through its provider, which falls back on stored bars.
                let key = c.twelvedata.as_deref().unwrap_or_default();
                crate::twelvedata::fetch_daily(key, "SPY", 5, None)
                    .map(|b| bars(&b))
                    .map_err(Error::Bad)
            },
            Some(DAILY),
        ),
        "eodhd" | "bgeometrics" | "cryptoquant" => How::Quota,
        "breadth-local" => How::Local,
        "dexscreener" => How::Ask(
            |_, _| {
                crate::defi::search_dex_pairs("WETH USDC").map(|(p, _)| Got {
                    latest: None,
                    rows: p.len(),
                })
            },
            None,
        ),
        "defillama" => How::Ask(
            |_, _| first(crate::defi::LLAMA_CATALOG.iter().next(), crate::defi::fetch_defillama),
            Some(DAILY),
        ),
        "coinmetrics" => How::Ask(
            |_, today| {
                let (asset, prefix) = crate::onchain::CM_ASSETS[0];
                crate::onchain::fetch_coinmetrics(asset, prefix, &add_days(today, -10)).map(groups)
            },
            Some(DAILY),
        ),
        "bls" => How::Ask(
            |_, today| {
                let year = today[..4].parse().unwrap_or(crate::bls::FIRST_YEAR);
                crate::bls::fetch(year).map(|all| groups(all.into_iter().map(|(s, o)| (s.id, o))))
            },
            Some(MONTHLY),
        ),
        "ofr-monitors" => How::Ask(
            |_, _| {
                crate::ofr::fetch(crate::ofr::Monitor::Funding)
                    .map(|all| groups(all.into_iter().map(|(s, o)| (s.id, o))))
            },
            Some(DAILY),
        ),
        "usda-psd" => How::Ask(
            |_, _| {
                crate::psd::fetch(crate::psd::File::Cotton)
                    .map(|all| groups(all.into_iter().map(|(s, o)| (s.id.as_str(), o))))
            },
            // Dated on the first day of the running year.
            Some(ANNUAL),
        ),
        "boj" => How::Ask(
            |_, _| {
                crate::japan::fetch(crate::japan::TABLES[0]).map(|all| groups(all.into_iter().map(|(s, o)| (s.id, o))))
            },
            Some(DAILY),
        ),
        "mof-japan" => How::Ask(
            |_, _| crate::japan::fetch_bonds_month().map(|all| groups(all.into_iter().map(|(b, o)| (b.id, o)))),
            Some(DAILY),
        ),
        "growthepie" => How::Ask(
            |_, _| {
                crate::growthepie::fetch_recent().map(|all| groups(all.into_iter().map(|(s, o)| (s.id.as_str(), o))))
            },
            Some(DAILY),
        ),
        "fama-french" => How::Ask(
            |_, _| {
                crate::factors::fetch(crate::factors::File::Us)
                    .map(|all| groups(all.into_iter().map(|(s, o)| (s.id, o))))
            },
            Some(MONTHLY),
        ),
        "fear-greed" => How::Ask(
            |_, _| crate::fear_greed::fetch(7).map(|o| groups([(crate::fear_greed::ID, o)])),
            Some(DAILY),
        ),
        "world-bank" => How::Ask(
            |_, _| {
                let all = crate::world_bank::fetch(&crate::world_bank::INDICATORS[0]);
                all.map(|all| groups(all.into_iter().map(|(s, o)| (s.id.as_str(), o))))
            },
            Some(ANNUAL),
        ),
        "oecd-cli" => How::Ask(
            |_, today| {
                let from = crate::history::add_days(today, -200);
                crate::oecd::fetch(&from[..7]).map(|all| groups(all.into_iter().map(|(s, o)| (s.id, o))))
            },
            Some(MONTHLY),
        ),
        "boe" => How::Ask(|_, today| central_bank(Bank::England, today), Some(DAILY)),
        "boc" => How::Ask(|_, today| central_bank(Bank::Canada, today), Some(DAILY)),
        "ofr" => How::Ask(|_, _| gauges(crate::risk::File::Stress), Some(DAILY)),
        "gpr" => How::Ask(|_, _| gauges(crate::risk::File::GeoDaily), Some(DAILY)),
        "epu" => How::Ask(|_, _| gauges(crate::risk::File::PolicyMonthly), Some(MONTHLY)),
        "deribit" => How::Ask(
            |_, today| {
                first(crate::deribit::CATALOG.first(), |s| {
                    crate::deribit::fetch(s, &add_days(today, -10))
                })
            },
            Some(DAILY),
        ),
        "fred" => How::Ask(
            |c, today| {
                let key = c.fred.as_deref().unwrap_or_default();
                crate::fred::fetch(key, "DFF", &add_days(today, -30)).map(|o| dated(&o))
            },
            Some(DAILY),
        ),
        "fred-calendar" => How::Ask(
            |c, today| {
                let key = c.fred.as_deref().unwrap_or_default();
                crate::fred::fetch_releases(key, today, &add_days(today, 14)).map(|r| Got {
                    latest: None,
                    rows: r.len(),
                })
            },
            None,
        ),
        "nyfed" => How::Ask(
            |_, _| {
                crate::nyfed::days().map(|d| Got {
                    latest: d.iter().map(|d| d.time).max().map(today_utc),
                    rows: d.len(),
                })
            },
            Some(DAILY),
        ),
        "cftc-cot" => How::Ask(
            |_, today| crate::cot::fetch(crate::cot::DATASETS[0], &add_days(today, -40)).map(groups),
            Some(WEEKLY),
        ),
        "us-treasury" => How::Ask(
            |_, today| {
                let year: i64 = today[..4].parse().unwrap_or(0);
                let (dataset, _) = crate::treasury::DATASETS[0];
                let got = groups(crate::treasury::fetch_year(dataset, year)?);
                // The first days of January have no rates yet.
                if got.rows > 0 {
                    return Ok(got);
                }
                crate::treasury::fetch_year(dataset, year - 1).map(groups)
            },
            Some(DAILY),
        ),
        "fiscaldata" => How::Ask(
            |_, today| crate::fiscaldata::fetch(crate::fiscaldata::DATASETS[0], &add_days(today, -30)).map(groups),
            Some(DAILY),
        ),
        "eia" => How::Ask(
            |c, today| {
                let key = c.eia.as_deref().unwrap_or_default();
                first(crate::eia::CATALOG.first(), |s| {
                    crate::eia::fetch(key, s, &add_days(today, -40))
                })
            },
            Some(WEEKLY),
        ),
        "imf" => How::Ask(
            |_, today| crate::imf::fetch(today[..4].parse::<i64>().unwrap_or(0) - 1).map(groups),
            Some(MONTHLY),
        ),
        "bis" => How::Ask(
            |_, _| {
                first(
                    crate::bis::CATALOG.iter().find(|s| s.flow == "WS_CBPOL"),
                    crate::bis::fetch,
                )
            },
            Some(MONTHLY),
        ),
        // Not the deposit rate: it only has the days it changed.
        "ecb" => How::Ask(|_, _| europe("ECB:ESTR"), Some(DAILY)),
        "eurostat" => How::Ask(|_, _| europe("ESTAT:HICP_EA"), Some(MONTHLY)),
        "ine" => How::Ask(|_, _| europe("INE:CORE_CPI"), Some(MONTHLY)),
        "bde" => How::Ask(|_, _| europe("BDE:NPL"), Some(MONTHLY)),
        "mivau" => How::Ask(|_, _| housing(crate::housing::Feed::Appraised), Some(QUARTERLY)),
        "fhfa" => How::Ask(|_, _| housing(crate::housing::Feed::States), Some(QUARTERLY)),
        "fed-news" => How::Ask(|_, _| headlines(Outlet::Fed), Some(QUIET)),
        "ecb-news" => How::Ask(|_, _| headlines(Outlet::Ecb), Some(QUIET)),
        "cnmv" => How::Ask(|_, _| headlines(Outlet::Cnmv), Some(QUIET)),
        "cnmv-accounts" => How::Ask(|_, _| crate::cnmv::check().map(|rows| Got { latest: None, rows }), None),
        // Without the contact the company page asks for, the SEC may refuse.
        "sec" => How::Ask(
            |_, _| {
                crate::company::fetch_list(crate::sec::contact().as_deref()).map(|l| Got {
                    latest: None,
                    rows: l.len(),
                })
            },
            None,
        ),
        "sec-form-d" => How::Ask(
            |_, _| {
                crate::form_d::latest().map(|n| Got {
                    latest: n.iter().map(|n| n.filed.clone()).max(),
                    rows: n.len(),
                })
            },
            Some(QUARTERLY),
        ),
        _ => return None,
    })
}

fn europe(id: &str) -> Result<Got> {
    first(crate::europe::CATALOG.iter().find(|s| s.id == id), crate::europe::fetch)
}

fn housing(feed: crate::housing::Feed) -> Result<Got> {
    crate::housing::fetch(feed).map(|all| groups(all.into_iter().map(|(s, o)| (s.id.as_str(), o))))
}

fn central_bank(bank: Bank, today: &str) -> Result<Got> {
    let from = add_days(today, -30);
    crate::central_banks::fetch(bank, crate::central_banks::Every::Day, Some(&from))
        .map(|all| groups(all.into_iter().map(|(s, o)| (s.id, o))))
}

fn gauges(file: crate::risk::File) -> Result<Got> {
    crate::risk::fetch(file).map(|all| groups(all.into_iter().map(|(s, o)| (s.id, o))))
}

/// A publisher's press releases (the CNMV's company feeds are empty before
/// the first notice of the day).
fn headlines(outlet: Outlet) -> Result<Got> {
    let mut feeds = official_news::FEEDS.iter();
    let feed = feeds.find(|f| f.outlet == outlet && f.kind == official_news::Kind::Press);
    let Some(feed) = feed else {
        return Ok(Got::default());
    };
    official_news::fetch(feed).map(|v| Got {
        latest: v.iter().map(|i| i.time).max().map(today_utc),
        rows: v.len(),
    })
}

fn first<S>(s: Option<&'static S>, fetch: impl Fn(&'static S) -> Result<Vec<Observation>>) -> Result<Got> {
    s.map_or(Ok(Got::default()), |s| fetch(s).map(|o| dated(&o)))
}

fn dated(obs: &[Observation]) -> Got {
    Got {
        latest: obs.iter().map(|o| o.date.clone()).max(),
        rows: obs.len(),
    }
}

fn groups(all: impl IntoIterator<Item = (&'static str, Vec<Observation>)>) -> Got {
    all.into_iter().fold(Got::default(), |mut g, (_, obs)| {
        let one = dated(&obs);
        g.latest = g.latest.max(one.latest);
        g.rows += one.rows;
        g
    })
}

fn bars(b: &[opentern_core::Bar]) -> Got {
    Got {
        latest: b.iter().map(|b| b.time).max().map(today_utc),
        rows: b.len(),
    }
}

/// The provider for a source's bars: that one, whatever the user's keys
/// make the charts use (Alpaca for US stocks, say).
fn provider(id: &str, sym: &Symbol, c: &Credentials) -> Option<std::sync::Arc<dyn Provider>> {
    Some(match id {
        "yahoo" => std::sync::Arc::new(crate::yahoo::Yahoo::default()),
        "alpaca" => {
            let (k, s, sip) = c.alpaca.as_ref()?;
            std::sync::Arc::new(crate::alpaca::Alpaca::new(k, s, *sip))
        }
        "oanda" => {
            let (t, a, live) = c.oanda.as_ref()?;
            std::sync::Arc::new(crate::oanda::Oanda::new(t, a, *live))
        }
        "upstox" => std::sync::Arc::new(crate::upstox::Upstox::new(c.upstox.as_ref()?)),
        "ibkr" => std::sync::Arc::new(crate::ibkr::Ibkr::new(c.ibkr.as_ref()?)),
        _ => crate::hub::provider_for(sym, false),
    })
}

/// Whether a source that needs a key has one.
fn has_key(id: &str, c: &Credentials) -> bool {
    match id {
        "alpaca" => c.alpaca.is_some(),
        "oanda" => c.oanda.is_some(),
        "upstox" => c.upstox.is_some(),
        "ibkr" => c.ibkr.is_some(),
        "fred" | "fred-calendar" => c.fred.is_some(),
        "twelvedata" => c.twelvedata.is_some(),
        "bgeometrics" => c.bgeometrics.is_some(),
        "eodhd" => c.eodhd.is_some(),
        "eia" => c.eia.is_some(),
        "cryptoquant" => c.cryptoquant.is_some(),
        _ => false,
    }
}

/// Reads an answer: whether there's anything in it, and how old it is.
fn judge(got: Got, max_age: Option<i64>, today: &str) -> Outcome {
    if got.rows == 0 {
        return Outcome::Empty;
    }
    match (&got.latest, max_age) {
        (Some(d), Some(days)) if *d < add_days(today, -days) => Outcome::Old(got),
        _ => Outcome::Fresh(got),
    }
}

fn ask(s: &Source, c: &Credentials, today: &str) -> Outcome {
    if s.needs_key && !has_key(s.id, c) {
        return Outcome::NoKey;
    }
    let (got, age) = match how(s.id) {
        Some(How::Bars(sym)) => {
            // The gateway answers without being logged in.
            if s.id == "ibkr"
                && let Some(Some(p)) = Keyed::Ibkr.check(c)
            {
                return Outcome::Failed(p);
            }
            let sym = Symbol::bare(sym);
            let Some(p) = provider(s.id, &sym, c) else {
                return Outcome::NoKey;
            };
            (
                p.latest(&sym, Timeframe::new(1, Unit::Day), 5).map(|b| bars(&b)),
                Some(DAILY),
            )
        }
        Some(How::Ask(f, age)) => (f(c, today), age),
        Some(How::Quota | How::Local) | None => return Outcome::Quota,
    };
    match got {
        Ok(g) => judge(g, age, today),
        Err(e) => Outcome::Failed(match problem(e) {
            Problem::Other(m) => Problem::Other(scrub(&m, c)),
            // It has no key to refuse: the request itself was turned away.
            Problem::Refused if !s.needs_key => Problem::Other(TURNED_AWAY.into()),
            p => p,
        }),
    }
}

/// The sources a check covers: those the app can use that live elsewhere.
pub fn covered() -> Vec<&'static Source> {
    CATALOG
        .iter()
        .filter(|s| s.implemented && !matches!(how(s.id), Some(How::Local)))
        .collect()
}

/// Checks every source at once (each on its own thread), counting them in
/// `done` as they finish. Off the UI thread: it takes up to a minute.
pub fn run(c: &Credentials, done: &AtomicUsize) -> Vec<Probe> {
    let today = today_utc(now_ms());
    let mut probes: Vec<Probe> = std::thread::scope(|scope| {
        let runs: Vec<_> = covered()
            .into_iter()
            .map(|source| {
                let today = &today;
                let run = scope.spawn(move || {
                    let from = Instant::now();
                    // A source that breaks its own parser is one more result.
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ask(source, c, today)))
                        .unwrap_or_else(|_| Outcome::Failed(Problem::Other(BROKE.into())));
                    done.fetch_add(1, Ordering::Relaxed);
                    (outcome, from.elapsed().as_millis() as u64)
                });
                (source, run)
            })
            .collect();
        runs.into_iter()
            .filter_map(|(source, run)| {
                let (outcome, took_ms) = run.join().ok()?;
                Some(Probe {
                    source,
                    outcome,
                    took_ms,
                    last_sync: (0, None),
                })
            })
            .collect()
    });
    if let Ok(h) = History::open() {
        for p in &mut probes {
            let (ok, err) = h.sync_status(p.source.id);
            p.last_sync = (ok, err.map(|e| scrub(&e, c)));
        }
    }
    probes
}

/// A source without a key that says no (401 or 403).
pub const TURNED_AWAY: &str = "It turned the request away (error 403).";

/// A source's answer the app couldn't read at all.
pub const BROKE: &str = "Its answer couldn't be read.";

/// An error's text without anything of the user's: their keys and account
/// ids, addresses (web, email, IP) and paths on this computer.
fn scrub(text: &str, c: &Credentials) -> String {
    let mut own: Vec<&str> = [
        &c.upstox,
        &c.ibkr,
        &c.fred,
        &c.coingecko,
        &c.twelvedata,
        &c.bgeometrics,
        &c.eodhd,
        &c.eia,
        &c.cryptoquant,
    ]
    .into_iter()
    .flatten()
    .map(String::as_str)
    .collect();
    for (a, b, _) in [&c.alpaca, &c.oanda].into_iter().flatten() {
        own.extend([a.as_str(), b.as_str()]);
    }
    let mut out = text.to_string();
    for k in own.into_iter().filter(|k| !k.trim().is_empty()) {
        out = out.replace(k, "…");
    }
    out.split(' ')
        .map(|w| if private(w) { "…" } else { w })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A word that is an address or a path.
fn private(word: &str) -> bool {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '/' | '\\' | ':' | '~'));
    let host = w.rsplit_once(':').map_or(w, |(h, _)| h);
    w.contains("://")
        || w.contains('\\')
        || w.contains('@')
        || w.contains("key=")
        || w.contains("token=")
        || w.starts_with("~/")
        || (w.starts_with('/') && w.len() > 1)
        || w.parse::<std::net::IpAddr>().is_ok()
        || host.parse::<std::net::Ipv4Addr>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_the_app_uses_can_be_checked() {
        for s in CATALOG.iter().filter(|s| s.implemented) {
            assert!(how(s.id).is_some(), "{} needs a row in probe::how", s.id);
        }
        for s in covered().iter().filter(|s| s.needs_key) {
            assert_eq!(
                ask(s, &Credentials::default(), "2026-12-29"),
                Outcome::NoKey,
                "{}",
                s.id
            );
        }
    }

    /// The series asked for by name are in their catalogues, or their check
    /// would say "nothing" for ever.
    #[test]
    fn the_series_asked_for_exist() {
        for id in ["ECB:ESTR", "ESTAT:HICP_EA", "INE:CORE_CPI", "BDE:NPL"] {
            let s = crate::europe::CATALOG.iter().find(|s| s.id == id);
            assert!(s.is_some_and(|s| !s.url.is_empty()), "{id}");
        }
        assert!(crate::bis::CATALOG.iter().any(|s| s.flow == "WS_CBPOL"));
    }

    #[test]
    fn old_and_empty_answers_stand_out() {
        let got = |d: &str, rows| Got {
            latest: Some(d.into()),
            rows,
        };
        let today = "2026-12-29";
        assert!(matches!(
            judge(got("2026-12-28", 5), Some(DAILY), today),
            Outcome::Fresh(_)
        ));
        assert!(matches!(
            judge(got("2026-12-01", 5), Some(DAILY), today),
            Outcome::Old(_)
        ));
        assert!(matches!(
            judge(got("2026-12-28", 0), Some(DAILY), today),
            Outcome::Empty
        ));
        assert!(matches!(judge(got("2020-01-01", 5), None, today), Outcome::Fresh(_)));
    }

    #[test]
    fn a_source_with_a_quota_shows_its_last_sync() {
        let p = |last_sync| Probe {
            source: crate::sources::source("eodhd").unwrap(),
            outcome: Outcome::Quota,
            took_ms: 0,
            last_sync,
        };
        assert_eq!(p((1, None)).verdict(), Verdict::Good);
        assert_eq!(p((0, None)).verdict(), Verdict::Warn);
        assert_eq!(p((1, Some("x".into()))).verdict(), Verdict::Bad);
    }

    #[test]
    fn errors_carry_nothing_of_the_users() {
        let c = Credentials {
            fred: Some("made-up-fred".into()),
            oanda: Some(("made-up-token".into(), "001-004".into(), false)),
            ibkr: Some("https://10.0.0.7:5000".into()),
            ..Default::default()
        };
        let said = scrub(
            "Bad made-up-fred for (made-up-token) 001-004 at https://x.test/?api_key=abc from 192.168.1.5:80, \
             fe80::1 in C:\\Users\\me\\x and /srv/me/x, me@x.test: error 403.",
            &c,
        );
        for secret in [
            "made-up", "001-004", "x.test", "192.168", "fe80", "Users", "/srv", "abc",
        ] {
            assert!(!said.contains(secret), "{secret} in {said}");
        }
        assert!(said.ends_with("error 403."));
        assert_eq!(
            scrub("Yahoo isn't answering right now (error 502).", &c),
            "Yahoo isn't answering right now (error 502)."
        );
        assert_eq!(
            scrub("Limit reached (20/day on Free).", &c),
            "Limit reached (20/day on Free)."
        );
    }
}
