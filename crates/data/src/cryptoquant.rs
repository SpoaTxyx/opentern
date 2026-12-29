//! Daily crypto derivatives and market series from CryptoQuant
//! Basic (terms and API checked 2026-12-28 against
//! docs.cryptoquant.com and CryptoQuant's terms):
//!
//! - Free Basic plan with the user's own key: 10,000
//!   credits/month, 10 requests/minute, daily data, and an API
//!   lookback of about 30 days. Basic covers market and
//!   derivatives data only; on-chain data needs the paid
//!   Professional plan (about $99/month) and is not asked for
//!   here. The first sync therefore brings roughly the last
//!   30 days and the local history grows from there; a gap
//!   longer than the lookback cannot be recovered on Basic.
//! - Internal, non-commercial use under CC BY-NC 4.0: the API
//!   may feed the user's own internal, non-commercial
//!   application, with CryptoQuant attribution visible. Raw
//!   data is not distributed or resold, so these series are
//!   personal-only in `history.db`: no export, no
//!   redistribution.
//! - Credits charged per call are not published, so the sync
//!   is deliberately frugal: fields are grouped by endpoint
//!   (10 calls for the whole catalogue, at most once a day),
//!   spaced at least 6 seconds apart (the 10/minute bound),
//!   and every attempted call is counted in a local monthly
//!   ledger. The honest check after the first sync is the
//!   credit balance in the user's own CryptoQuant account
//!   (Settings → API there); nothing here guesses a cost.
//! - The key travels only in the `Authorization: Bearer`
//!   header to api.cryptoquant.com, never in the URL, and is
//!   never stored in the database, a log or an error message.
//!   It is not validated on its own: the first sync is the
//!   check and its result lands in the sync log. A refused
//!   key (401), spent credits (402), a metric outside the
//!   plan (403) or rate limiting (429) stops the run, so no
//!   more credits burn.
//!
//! Coverage is honest about what it is: daily aggregates
//! across exchanges (`all_exchange`) for BTC and ETH —
//! funding rates, open interest, long/short liquidations,
//! taker buy/sell ratio (BTC), the Coinbase premium index
//! and gap, and BTC digital-asset fund holdings with the
//! daily change derived locally and labelled as derived.
//! Daily, not real time, and not on-chain. Series land in
//! the same local `history.db` as FRED and Europe and chart
//! as `CQ:BTC_FUNDING`, `CQ:ETH_OI`, …
//!
//! Privacy: CryptoQuant receives the user's IP, the time,
//! their own key and the endpoints asked for. The key stays
//! in the OS keychain and the series in the local database;
//! no balances, addresses or positions exist here or leave
//! the computer.

use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};
use std::collections::BTreeMap;

/// One CryptoQuant catalogue series and where its values come
/// from. Several series share one endpoint call (long and
/// short liquidations, premium index and gap), so `field`
/// names the value inside that call's rows. An empty `field`
/// marks a series derived locally from a stored one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`CQ:BTC_FUNDING`).
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    pub adjusted: bool,
    pub licence: &'static str,
    pub note: &'static str,
    /// API asset segment (`btc` / `eth`).
    pub asset: &'static str,
    /// API path after `/v1/{asset}/`.
    pub path: &'static str,
    /// Extra query the endpoint requires (`exchange=all_exchange`,
    /// `symbol=all_symbol`), empty when it needs none.
    pub query: &'static str,
    /// Row fields carrying this series, first match wins. The
    /// documented names come first; a couple of aliases keep
    /// the parser tolerant where the docs name the metric but
    /// not every field spelling. Empty: derived locally.
    pub fields: &'static [&'static str],
}

const LICENCE: &str = "CryptoQuant Basic, CC BY-NC 4.0: internal non-commercial use with attribution; stored only in this local database, no export or redistribution of the raw data.";
const SOURCE: &str = "CryptoQuant";

#[allow(clippy::too_many_arguments)]
const fn make(
    id: &'static str,
    name: &'static str,
    category: &'static str,
    units: &'static str,
    note: &'static str,
    asset: &'static str,
    path: &'static str,
    query: &'static str,
    fields: &'static [&'static str],
) -> Series {
    Series {
        id,
        name,
        category,
        source: SOURCE,
        units,
        frequency: "daily",
        adjusted: false,
        licence: LICENCE,
        note,
        asset,
        path,
        query,
        fields,
    }
}

const BTC: &str = "Crypto derivatives · Bitcoin";
const ETH: &str = "Crypto derivatives · Ethereum";
const LOOKBACK: &str = "Basic plan: the API serves about the last 30 days, so history starts there and grows in this local database; a longer gap cannot be recovered on Basic.";

/// The Basic cut: BTC funding, open interest, liquidations,
/// taker ratio, Coinbase premium and fund holdings; ETH
/// funding, open interest, liquidations and Coinbase
/// premium. Fifteen series from ten endpoint calls a day at
/// most (fields grouped per call); the fund flow is the
/// daily change of the holdings, derived locally.
pub const CATALOG: &[Series] = &[
    make(
        "CQ:BTC_FUNDING",
        "Bitcoin perpetual funding rate, all exchanges, daily (CryptoQuant)",
        BTC,
        "percent",
        "Mean perpetual funding rate across exchanges (all_exchange), daily. Derivatives positioning, not a price and not real time.",
        "btc",
        "market-data/funding-rates",
        "exchange=all_exchange",
        &["funding_rates"],
    ),
    make(
        "CQ:BTC_OI",
        "Bitcoin open interest, all exchanges, daily (CryptoQuant)",
        BTC,
        "US dollars",
        "Open interest across exchanges (all_exchange), daily, in US dollars.",
        "btc",
        "market-data/open-interest",
        "exchange=all_exchange",
        &["open_interest"],
    ),
    make(
        "CQ:BTC_LIQ_LONG",
        "Bitcoin long liquidations, all symbols, daily (CryptoQuant)",
        BTC,
        "US dollars",
        "Long liquidations across exchanges and symbols (all_exchange, all_symbol), daily, in US dollars.",
        "btc",
        "market-data/liquidations",
        "exchange=all_exchange&symbol=all_symbol",
        &["long_liquidations_usd"],
    ),
    make(
        "CQ:BTC_LIQ_SHORT",
        "Bitcoin short liquidations, all symbols, daily (CryptoQuant)",
        BTC,
        "US dollars",
        "Short liquidations across exchanges and symbols (all_exchange, all_symbol), daily, in US dollars.",
        "btc",
        "market-data/liquidations",
        "exchange=all_exchange&symbol=all_symbol",
        &["short_liquidations_usd"],
    ),
    make(
        "CQ:BTC_TAKER_RATIO",
        "Bitcoin taker buy/sell ratio, all exchanges, daily (CryptoQuant)",
        BTC,
        "ratio",
        "Taker buy volume over taker sell volume across exchanges (all_exchange), daily; above 1 means takers bought more than they sold.",
        "btc",
        "market-data/taker-buy-sell-stats",
        "exchange=all_exchange",
        &["taker_buy_sell_ratio"],
    ),
    make(
        "CQ:BTC_CB_PREMIUM",
        "Bitcoin Coinbase premium index, daily (CryptoQuant)",
        BTC,
        "percent",
        "Coinbase premium index, daily, in percent: the Coinbase price against the wider market, a spot-demand gauge.",
        "btc",
        "market-data/coinbase-premium-index",
        "",
        &["coinbase_premium_index", "premium_index", "index"],
    ),
    make(
        "CQ:BTC_CB_GAP",
        "Bitcoin Coinbase premium gap, daily (CryptoQuant)",
        BTC,
        "US dollars",
        "Coinbase premium gap, daily, in US dollars: the same premium as a price difference.",
        "btc",
        "market-data/coinbase-premium-index",
        "",
        &["coinbase_premium_gap_usd", "premium_gap_usd", "gap_usd", "gap"],
    ),
    make(
        "CQ:BTC_FUND_HOLDINGS",
        "Bitcoin digital-asset fund holdings, daily (CryptoQuant)",
        BTC,
        "bitcoin",
        "Bitcoin held by digital-asset funds (all_symbol), daily, in bitcoin. Holdings, not flows; the daily change is CQ:BTC_FUND_FLOW.",
        "btc",
        "fund-data/digital-asset-holdings",
        "symbol=all_symbol",
        &["holdings", "total_holdings", "digital_asset_holdings"],
    ),
    make(
        "CQ:BTC_FUND_FLOW",
        "Bitcoin fund holdings daily change, derived (CryptoQuant)",
        BTC,
        "bitcoin per day",
        "Derived on this computer: today's CQ:BTC_FUND_HOLDINGS minus yesterday's, consecutive days only. Our own calculation from the stored holdings, not a CryptoQuant series; a missing day leaves a blank, never an invented flow.",
        "btc",
        "fund-data/digital-asset-holdings",
        "symbol=all_symbol",
        &[],
    ),
    make(
        "CQ:ETH_FUNDING",
        "Ethereum perpetual funding rate, all exchanges, daily (CryptoQuant)",
        ETH,
        "percent",
        "Mean perpetual funding rate across exchanges (all_exchange), daily. Derivatives positioning, not a price and not real time.",
        "eth",
        "market-data/funding-rates",
        "exchange=all_exchange",
        &["funding_rates"],
    ),
    make(
        "CQ:ETH_OI",
        "Ethereum open interest, all exchanges, daily (CryptoQuant)",
        ETH,
        "US dollars",
        "Open interest across exchanges (all_exchange), daily, in US dollars.",
        "eth",
        "market-data/open-interest",
        "exchange=all_exchange",
        &["open_interest"],
    ),
    make(
        "CQ:ETH_LIQ_LONG",
        "Ethereum long liquidations, all symbols, daily (CryptoQuant)",
        ETH,
        "US dollars",
        "Long liquidations across exchanges and symbols (all_exchange, all_symbol), daily, in US dollars.",
        "eth",
        "market-data/liquidations",
        "exchange=all_exchange&symbol=all_symbol",
        &["long_liquidations_usd"],
    ),
    make(
        "CQ:ETH_LIQ_SHORT",
        "Ethereum short liquidations, all symbols, daily (CryptoQuant)",
        ETH,
        "US dollars",
        "Short liquidations across exchanges and symbols (all_exchange, all_symbol), daily, in US dollars.",
        "eth",
        "market-data/liquidations",
        "exchange=all_exchange&symbol=all_symbol",
        &["short_liquidations_usd"],
    ),
    make(
        "CQ:ETH_CB_PREMIUM",
        "Ethereum Coinbase premium index, daily (CryptoQuant)",
        ETH,
        "percent",
        "Coinbase premium index, daily, in percent: the Coinbase price against the wider market, a spot-demand gauge.",
        "eth",
        "market-data/coinbase-premium-index",
        "",
        &["coinbase_premium_index", "premium_index", "index"],
    ),
    make(
        "CQ:ETH_CB_GAP",
        "Ethereum Coinbase premium gap, daily (CryptoQuant)",
        ETH,
        "US dollars",
        "Coinbase premium gap, daily, in US dollars: the same premium as a price difference.",
        "eth",
        "market-data/coinbase-premium-index",
        "",
        &["coinbase_premium_gap_usd", "premium_gap_usd", "gap_usd", "gap"],
    ),
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// One endpoint call and the series it carries. Grouping the
/// fields of one reply is what keeps the catalogue at ten
/// calls a day; the derived flow rides on the holdings call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub asset: &'static str,
    pub path: &'static str,
    pub query: &'static str,
    /// First fetched series of the group: its stored
    /// freshness gates the call.
    pub gate: &'static str,
}

/// The ten calls, in catalogue order, deduplicated by
/// (asset, path): liquidations and the premium each carry
/// two series in one reply.
pub fn endpoints() -> Vec<Endpoint> {
    let mut out: Vec<Endpoint> = Vec::new();
    for s in CATALOG.iter().filter(|s| !s.fields.is_empty()) {
        if !out.iter().any(|e| e.asset == s.asset && e.path == s.path) {
            out.push(Endpoint {
                asset: s.asset,
                path: s.path,
                query: s.query,
                gate: s.id,
            });
        }
    }
    out
}

/// Rows asked per call: the Basic lookback is about 30 days,
/// so 40 covers the first sync and any short overlap without
/// asking for history the plan will not serve.
pub const LIMIT: usize = 40;

/// The request URL for one endpoint call. The key is never in
/// it (it travels in the Authorization header), so this URL
/// is safe to build and show; `from`/`to` are `YYYYMMDD`.
pub fn url(e: &Endpoint, from: &str, to: &str) -> String {
    let mut url = format!(
        "https://api.cryptoquant.com/v1/{}/{}?window=day&from={from}&to={to}&limit={LIMIT}",
        e.asset, e.path
    );
    if !e.query.is_empty() {
        url.push('&');
        url.push_str(e.query);
    }
    url
}

/// The row's day as `YYYY-MM-DD`: rows carry `date` or
/// `datetime`, as `YYYYMMDD`, `YYYY-MM-DD` or a timestamp
/// whose first ten characters are the day. Anything else is
/// skipped, never guessed.
fn row_date(row: &serde_json::Value) -> Option<String> {
    let raw = row["date"].as_str().or_else(|| row["datetime"].as_str())?;
    let day = if raw.len() == 8 && raw.bytes().all(|b| b.is_ascii_digit()) {
        format!("{}-{}-{}", &raw[..4], &raw[4..6], &raw[6..8])
    } else if raw.len() >= 10
        && raw.as_bytes()[4] == b'-'
        && raw.as_bytes()[7] == b'-'
        && raw[..10].bytes().filter(|b| *b != b'-').all(|b| b.is_ascii_digit())
    {
        raw[..10].to_string()
    } else {
        return None;
    };
    let month: u32 = day[5..7].parse().ok()?;
    let dom: u32 = day[8..10].parse().ok()?;
    ((1..=12).contains(&month) && (1..=31).contains(&dom)).then_some(day)
}

/// Parses one endpoint reply into its series' observations.
/// The envelope is `{status:{code,message},result:{window,
/// data:[...]}}`, newest first; values arrive as numbers or
/// numeric strings. Nulls and missing fields are skipped,
/// never stored as zero, and a malformed reply is empty,
/// not invented data. A non-200 envelope code is an error
/// naming the code (401 key, 402 credits, 403 outside the
/// plan, 429 rate limit) without the key or the URL.
pub fn parse(v: &serde_json::Value, e: &Endpoint) -> Result<BTreeMap<&'static str, Vec<Observation>>> {
    if let Some(code) = provider::num(&v["status"]["code"])
        && code >= 400.0
    {
        return Err(Error::Bad(format!(
            "CryptoQuant answered with an error ({}). {}",
            code as i64,
            match code as i64 {
                401 => "CryptoQuant refused the key: check it in Settings → Data providers.",
                402 => "The Basic credits for this month look spent.",
                403 => "That data is outside the Basic plan (on-chain needs Professional).",
                429 => "Rate limited (10 requests/minute on Basic); the sync stops here.",
                _ => "The sync stops here.",
            }
        )));
    }
    let rows = v["result"]["data"].as_array().cloned().unwrap_or_default();
    let mut out: BTreeMap<&'static str, Vec<Observation>> = BTreeMap::new();
    for s in CATALOG
        .iter()
        .filter(|s| s.asset == e.asset && s.path == e.path && !s.fields.is_empty())
    {
        let mut obs: Vec<Observation> = rows
            .iter()
            .filter_map(|row| {
                let date = row_date(row)?;
                let value = s
                    .fields
                    .iter()
                    .find_map(|f| provider::num(&row[*f]))
                    .filter(|n| n.is_finite())?;
                Some(Observation {
                    date,
                    value,
                    published: None,
                })
            })
            .collect();
        obs.sort_by(|a, b| a.date.cmp(&b.date));
        obs.dedup_by(|a, b| a.date == b.date);
        if !obs.is_empty() {
            out.insert(s.id, obs);
        }
    }
    Ok(out)
}

/// Fetches one endpoint call with the user's key in the
/// Authorization header. Refusals read as plain errors
/// naming the cause — refused key, spent credits, outside
/// the plan, rate limit — without the key or the URL, and
/// the caller stops the run on any of them.
pub fn fetch(key: &str, e: &Endpoint, from: &str, to: &str) -> Result<BTreeMap<&'static str, Vec<Observation>>> {
    let auth = format!("Bearer {key}");
    let v = provider::get_json_with(&Shared, &url(e, from, to), &[("Authorization", &auth)]).map_err(|err| {
        let message = err.to_string();
        if message.contains("refused the key") {
            Error::Bad(
                "CryptoQuant refused the key (or the data is outside the Basic plan; \
                     on-chain needs Professional). Check the key in Settings → Data providers."
                    .into(),
            )
        } else if message.contains("(402)") {
            Error::Bad(
                "CryptoQuant answered 402: the Basic credits for this month look spent. \
                     The sync stops here; stored series stay available."
                    .into(),
            )
        } else {
            err
        }
    })?;
    parse(&v, e)
}

/// Whether an error means stop the whole run: refused key,
/// spent credits, outside the plan or rate limiting. Any
/// other failure is recorded and the rest still syncs.
pub fn stops_run(message: &str) -> bool {
    message.contains("refused the key")
        || message.contains("402")
        || message.contains("outside the Basic plan")
        || message.contains("limiting requests")
        || message.contains("Rate limited")
}

/// The daily change of a stored series, consecutive calendar
/// days only (the fund flow from the holdings): a missing
/// day leaves a blank rather than spreading a multi-day
/// change over one day.
pub fn daily_change(obs: &[Observation]) -> Vec<Observation> {
    let mut sorted: Vec<&Observation> = obs.iter().collect();
    sorted.sort_by(|a, b| a.date.cmp(&b.date));
    sorted
        .windows(2)
        .filter(|w| crate::history::add_days(&w[0].date, 1) == w[1].date)
        .map(|w| Observation {
            date: w[1].date.clone(),
            value: w[1].value - w[0].value,
            published: None,
        })
        .collect()
}

/// Local ledger of attempted calls this month (`history.db`
/// meta, `YYYY-MM:count`): credits per call are not
/// published, so the app counts its own calls honestly and
/// the user compares with the credit balance in their
/// CryptoQuant account after the first sync.
pub const CALLS_META_KEY: &str = "cryptoquant_calls";

/// Calls attempted this month (UTC) per the local ledger.
pub fn calls_this_month() -> u32 {
    let Ok(h) = crate::history::History::open() else {
        return 0;
    };
    calls_in(&h, provider::now_ms())
}

pub(crate) fn calls_in(h: &crate::history::History, now: i64) -> u32 {
    let Some(raw) = h.meta_get(CALLS_META_KEY) else {
        return 0;
    };
    let Some((month, n)) = raw.rsplit_once(':') else {
        return 0;
    };
    if month != &crate::history::today_utc(now)[..7] {
        return 0;
    }
    n.parse().unwrap_or(0)
}

/// Counts one attempted call in the ledger. Kept even if the
/// call then fails: the API may still have counted it.
pub(crate) fn count_call(h: &mut crate::history::History, now: i64) -> u32 {
    let next = calls_in(h, now) + 1;
    h.meta_set(
        CALLS_META_KEY,
        &format!("{}:{next}", &crate::history::today_utc(now)[..7]),
    );
    next
}

/// The lookback note every catalogue row shares, for the
/// provenance text and the tests.
pub fn lookback_note() -> &'static str {
    LOOKBACK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_complete_and_honest() {
        assert_eq!(CATALOG.len(), 15);
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 15);
        for s in CATALOG {
            assert!(s.id.starts_with("CQ:"), "{}", s.id);
            assert_eq!(s.frequency, "daily", "{}", s.id);
            assert!(s.licence.contains("CryptoQuant"), "{}", s.id);
            assert!(s.licence.contains("no export"), "{}", s.id);
            assert!(!s.units.is_empty() && !s.note.is_empty(), "{}", s.id);
        }
        // Ten grouped calls carry the fifteen series; only
        // the derived flow has no field of its own.
        let eps = endpoints();
        assert_eq!(eps.len(), 10);
        assert_eq!(CATALOG.iter().filter(|s| s.fields.is_empty()).count(), 1);
        assert!(
            series("CQ:BTC_FUND_FLOW")
                .unwrap()
                .note
                .contains("Derived on this computer")
        );
        assert!(series("CQ:BTC_FUNDING").unwrap().note.contains("not real time"));
        assert!(lookback_note().contains("30 days"));
        // URLs carry the window and the required filters,
        // never a key.
        let funding = eps.iter().find(|e| e.gate == "CQ:BTC_FUNDING").unwrap();
        let u = url(funding, "20261128", "20261228");
        assert_eq!(
            u,
            "https://api.cryptoquant.com/v1/btc/market-data/funding-rates\
             ?window=day&from=20261128&to=20261228&limit=40&exchange=all_exchange"
        );
        let liq = eps.iter().find(|e| e.gate == "CQ:ETH_LIQ_LONG").unwrap();
        assert!(url(liq, "20261201", "20261228").contains("symbol=all_symbol"));
        let premium = eps.iter().find(|e| e.gate == "CQ:BTC_CB_PREMIUM").unwrap();
        assert!(!url(premium, "20261201", "20261228").contains("exchange="));
        assert!(series("CQ:BTC_MVRV").is_none(), "no on-chain on Basic");
    }

    #[test]
    fn parses_grouped_replies_skipping_nulls() {
        // Liquidations: one call, two series, descending
        // rows, string and numeric values, a null skipped.
        let liq = endpoints().into_iter().find(|e| e.gate == "CQ:BTC_LIQ_LONG").unwrap();
        let v: serde_json::Value = serde_json::from_str(
            r#"{"status":{"code":200,"message":"success"},
                "result":{"window":"day","data":[
                {"date":"20261227","long_liquidations_usd":"1234567.5","short_liquidations_usd":234567},
                {"date":"20261226","long_liquidations_usd":null,"short_liquidations_usd":"345678"},
                {"datetime":"2026-12-25T00:00:00Z","long_liquidations_usd":456789,"short_liquidations_usd":null}
            ]}}"#,
        )
        .unwrap();
        let out = parse(&v, &liq).unwrap();
        let long = &out["CQ:BTC_LIQ_LONG"];
        assert_eq!(long.len(), 2);
        assert_eq!(long[0].date, "2026-12-25");
        assert_eq!(long[1].value, 1_234_567.5);
        let short = &out["CQ:BTC_LIQ_SHORT"];
        assert_eq!(short.len(), 2);
        assert_eq!(short[0].date, "2026-12-26");

        // Open interest as a string, funding as a number,
        // duplicate days deduplicated.
        let oi = endpoints().into_iter().find(|e| e.gate == "CQ:BTC_OI").unwrap();
        let v: serde_json::Value = serde_json::from_str(
            r#"{"status":{"code":200},"result":{"window":"day","data":[
                {"date":"2026-12-27","open_interest":"61234567890"},
                {"date":"2026-12-27","open_interest":"61234567890"},
                {"date":"not-a-date","open_interest":1}
            ]}}"#,
        )
        .unwrap();
        let out = parse(&v, &oi).unwrap();
        assert_eq!(out["CQ:BTC_OI"].len(), 1);
        assert_eq!(out["CQ:BTC_OI"][0].value, 61_234_567_890.0);

        // A malformed or empty reply is no observations, not
        // an invented zero.
        assert!(parse(&serde_json::json!({}), &oi).unwrap().is_empty());
        let v = serde_json::json!({"status":{"code":200},"result":{"window":"day","data":[]}});
        assert!(parse(&v, &oi).unwrap().is_empty());
    }

    #[test]
    fn envelope_errors_name_the_cause_and_stop_the_run() {
        let funding = endpoints().into_iter().find(|e| e.gate == "CQ:BTC_FUNDING").unwrap();
        for (code, want) in [
            (401, "refused the key"),
            (402, "credits"),
            (403, "outside the Basic plan"),
            (429, "Rate limited"),
        ] {
            let v = serde_json::json!({"status":{"code":code,"message":"no"},"result":{}});
            let err = parse(&v, &funding).unwrap_err().to_string();
            assert!(err.contains(want), "{code}: {err}");
            assert!(err.contains(&code.to_string()), "{code}: {err}");
            assert!(stops_run(&err), "{code}: {err}");
        }
        assert!(!stops_run("CryptoQuant returned no observations"));
    }

    #[test]
    fn fund_flow_is_the_consecutive_daily_change() {
        let obs = vec![
            Observation {
                date: "2026-12-24".into(),
                value: 100.0,
                published: None,
            },
            Observation {
                date: "2026-12-25".into(),
                value: 103.5,
                published: None,
            },
            // 26th missing: the 27th gets no flow, not a
            // two-day change dressed as one day.
            Observation {
                date: "2026-12-27".into(),
                value: 110.0,
                published: None,
            },
            Observation {
                date: "2026-12-28".into(),
                value: 109.0,
                published: None,
            },
        ];
        let flow = daily_change(&obs);
        assert_eq!(flow.len(), 2);
        assert_eq!((flow[0].date.as_str(), flow[0].value), ("2026-12-25", 3.5));
        assert_eq!((flow[1].date.as_str(), flow[1].value), ("2026-12-28", -1.0));
    }
}
