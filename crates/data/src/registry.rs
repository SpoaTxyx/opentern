//! The instrument registry: every symbol the terminal shows, resolved
//! to an `Instrument` with its provenance — which source actually
//! serves it (the same routing `hub::provider_for` uses), how far
//! behind it runs, its units/calendar and the attribution asked for.
//! Macro series from the FRED catalogue register alongside traded
//! assets, so Research and the chart legend read one truth.

use crate::bis;
use crate::bls;
use crate::central_banks;
use crate::cot;
use crate::cryptoquant;
use crate::defi;
use crate::deribit;
use crate::eia;
use crate::europe;
use crate::factors;
use crate::fear_greed;
use crate::fiscaldata;
use crate::fred;
use crate::growthepie;
use crate::housing;
use crate::hub::delayed_minutes;
use crate::imf;
use crate::japan;
use crate::nyfed;
use crate::oecd;
use crate::ofr;
use crate::onchain;
use crate::psd;
use crate::risk;
use crate::treasury;
use crate::world_bank;
use opentern_core::Symbol;
use opentern_core::instrument::{Delay, Instrument, InstrumentKind, Provenance};

/// Crypto exchanges whose public streams are the price itself: live,
/// but that exchange's price, not a consolidated feed.
const CRYPTO: &[(&str, &str)] = &[
    ("BINANCE", "Binance"),
    ("BYBIT", "Bybit"),
    ("OKX", "OKX"),
    ("COINBASE", "Coinbase"),
    ("KRAKEN", "Kraken"),
    ("BITFINEX", "Bitfinex"),
    ("GEMINI", "Gemini"),
    ("HYPERLIQUID", "Hyperliquid"),
];

fn provenance(
    provider: &str,
    endpoint: &str,
    delay: Delay,
    units: &str,
    calendar: &str,
    adjustments: &str,
    attribution: &str,
) -> Provenance {
    Provenance {
        provider: provider.into(),
        endpoint: endpoint.into(),
        delay,
        units: units.into(),
        calendar: calendar.into(),
        adjustments: adjustments.into(),
        attribution: attribution.into(),
        fetched_at: 0,
    }
}

/// The provenance of a traded symbol, following the hub's routing:
/// crypto from its exchange, US stocks from Alpaca when the user's
/// keys are set (else Yahoo, labelled unofficial), futures/commodities
/// delayed on free sources, macro from FRED.
pub fn provenance_for(sym: &Symbol) -> Provenance {
    provenance_depth(sym, 0)
}

fn provenance_depth(sym: &Symbol, depth: usize) -> Provenance {
    // A formula or custom index inherits its legs': the chip names the
    // components and their sources, and the delay is the worst leg's —
    // never a default label. Depth guards an index inside an index.
    let legs = crate::expr::legs_of(&sym.id);
    if !legs.is_empty() && depth < 4 {
        let custom = crate::expr::is_custom(&sym.id);
        let parts: Vec<(String, Provenance)> = legs
            .iter()
            .map(|id| {
                let leg = Symbol {
                    timezone: crate::expr::guess_tz(id),
                    ..Symbol::bare(id)
                };
                (id.clone(), provenance_depth(&leg, depth + 1))
            })
            .collect();
        let delay = parts.iter().map(|(_, p)| p.delay).fold(Delay::RealTime, worst_delay);
        let endpoint = parts
            .iter()
            .map(|(id, p)| format!("{id} ({})", p.provider))
            .collect::<Vec<_>>()
            .join(", ");
        return provenance(
            if custom { "Custom index" } else { "Formula" },
            &endpoint,
            delay,
            if custom { "index points" } else { "ratio" },
            "components' calendars",
            "as each component",
            "Built on this computer from the components above; \
             each keeps its own source and terms.",
        );
    }
    // A local transformation (`FRED:CPIAUCSL.YOY`) inherits its
    // origin series' provenance and terms, with the formula and
    // window stated: derived locally, never fetched or exported.
    if let Some((base, t)) = crate::transform::parse_symbol(&sym.id) {
        let origin = provenance_depth(&Symbol::bare(&base), depth + 1);
        return provenance(
            &format!("Derived locally · {}", origin.provider),
            &format!("{base} · {}", t.label()),
            origin.delay,
            t.units(),
            &origin.calendar,
            &origin.adjustments,
            &format!(
                "Derived locally on this computer from {base} ({}): {}. \
                 Nothing is fetched for the transformation and it is never \
                 stored or exported, so the origin series' terms apply \
                 unchanged. {}",
                t.label(),
                t.formula(),
                origin.attribution
            ),
        );
    }
    let ex = sym.exchange();
    if let Some((_, name)) = CRYPTO.iter().find(|(e, _)| *e == ex) {
        return provenance(
            name,
            "public market data, no key",
            Delay::RealTime,
            if sym.currency.is_empty() {
                "quote currency"
            } else {
                &sym.currency
            },
            "24/7",
            "unadjusted",
            &format!("Prices are {name}'s own, not a consolidated feed."),
        );
    }
    match ex {
        "FRED" => {
            let id = sym.ticker();
            match fred::series(id) {
                Some(s) => provenance(
                    "FRED",
                    &format!("FRED series {id} · {}", s.category),
                    Delay::Scheduled,
                    s.units,
                    s.frequency,
                    if s.adjusted {
                        "seasonally adjusted"
                    } else {
                        "not seasonally adjusted"
                    },
                    &format!(
                        "Source: {} via FRED, Federal Reserve Bank of St. Louis. {}{}",
                        s.source,
                        s.licence,
                        if s.note.is_empty() {
                            String::new()
                        } else {
                            format!(" {}", s.note)
                        }
                    ),
                ),
                None => provenance(
                    "FRED",
                    &format!("FRED series {id}"),
                    Delay::Scheduled,
                    "",
                    "",
                    "",
                    "Source: FRED, Federal Reserve Bank of St. Louis.",
                ),
            }
        }
        "INE" | "FHFA" | "MIVAU" if housing::series(&sym.id).is_some() => {
            let s = housing::series(&sym.id).expect("checked by the guard");
            provenance(
                ex,
                &format!("{} · {}", s.id, s.feed.category()),
                Delay::Scheduled,
                s.feed.units(),
                s.feed.frequency(),
                if s.feed.adjusted() {
                    "seasonally adjusted"
                } else {
                    "not seasonally adjusted"
                },
                &format!("{} {}", s.feed.licence(), s.note),
            )
        }
        "ECB" | "ESTAT" | "INE" | "BDE" => match europe::series(&sym.id) {
            Some(s) => provenance(
                match ex {
                    "ECB" => "ECB",
                    "ESTAT" => "Eurostat",
                    "INE" => "INE",
                    _ => "Banco de España",
                },
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                if s.adjusted {
                    "seasonally adjusted"
                } else {
                    "not seasonally adjusted"
                },
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            ),
            None => provenance(
                match ex {
                    "ECB" => "ECB",
                    "ESTAT" => "Eurostat",
                    "INE" => "INE",
                    _ => "Banco de España",
                },
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                match ex {
                    "ECB" => "Source: ECB statistics.",
                    "ESTAT" => "Source: Eurostat.",
                    "INE" => "Source: INE.",
                    _ => "Source: Banco de España.",
                },
            ),
        },
        "CM" | "BGEO" => match onchain::series(&sym.id) {
            Some(s) => provenance(
                if ex == "CM" {
                    "Coin Metrics Community"
                } else {
                    "BGeometrics"
                },
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            ),
            None => provenance(
                if ex == "CM" {
                    "Coin Metrics Community"
                } else {
                    "BGeometrics"
                },
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                if ex == "CM" {
                    "Coin Metrics Community data, CC BY-NC 4.0."
                } else {
                    "BGeometrics data, personal use."
                },
            ),
        },
        "EIA" => match eia::series(&sym.id) {
            Some(s) => provenance(
                "EIA",
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            ),
            None => provenance(
                "EIA",
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                "Source: U.S. Energy Information Administration.",
            ),
        },
        "UST" => match treasury::series(&sym.id) {
            Some(s) => provenance(
                "US Treasury",
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            ),
            None => provenance(
                "US Treasury",
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                "Source: U.S. Department of the Treasury.",
            ),
        },
        "FD" => match fiscaldata::series(&sym.id) {
            Some(s) => provenance(
                "Fiscal Data",
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            ),
            None => provenance(
                "Fiscal Data",
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                "Source: U.S. Department of the Treasury, Bureau of the Fiscal Service (Fiscal Data).",
            ),
        },
        "IMF" => match imf::series(&sym.id) {
            Some(s) => provenance(
                "IMF PCPS",
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            ),
            None => provenance(
                "IMF PCPS",
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                "Source: International Monetary Fund, Primary Commodity Price System (PCPS).",
            ),
        },
        "CQ" => match cryptoquant::series(&sym.id) {
            Some(s) => provenance(
                "CryptoQuant Basic",
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!(
                    "Source: {}. {} {} {}",
                    s.source,
                    s.licence,
                    s.note,
                    cryptoquant::lookback_note()
                ),
            ),
            None => provenance(
                "CryptoQuant Basic",
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                "CryptoQuant data, CC BY-NC 4.0, internal non-commercial use with attribution; no export or redistribution.",
            ),
        },
        "COT" => match cot::series(&sym.id) {
            Some(s) => provenance(
                "CFTC COT",
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            ),
            None => provenance(
                "CFTC COT",
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                "Source: U.S. Commodity Futures Trading Commission (CFTC), Commitments of Traders.",
            ),
        },
        "BIS" => match bis::series(&sym.id) {
            Some(s) => provenance(
                "BIS",
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            ),
            None => provenance(
                "BIS",
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                "Source: Bank for International Settlements (BIS) statistics.",
            ),
        },
        "BOJ" => match japan::series(&sym.id) {
            Some(s) => provenance(
                japan::BOJ_SOURCE,
                &format!("{} · {}", s.id, s.code),
                Delay::Scheduled,
                s.units,
                s.table.frequency,
                "not seasonally adjusted",
                japan::BOJ_LICENCE,
            ),
            None => provenance(
                japan::BOJ_SOURCE,
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                japan::BOJ_LICENCE,
            ),
        },
        "HFM" | "STFM" => match ofr::series(&sym.id) {
            Some(s) => provenance(
                ofr::SOURCE,
                &format!("{} · {}", s.id, s.code),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                s.monitor.licence(),
            ),
            None => provenance(ofr::SOURCE, &sym.id, Delay::Scheduled, "", "", "", ""),
        },
        "PSD" => provenance(
            psd::SOURCE,
            &sym.id,
            Delay::Scheduled,
            psd::series(&sym.id).map_or("", |s| s.units),
            psd::FREQUENCY,
            "not adjusted",
            &format!("{} {}", psd::LICENCE, psd::NOTE),
        ),
        "JGB" => provenance(
            japan::JGB_SOURCE,
            &sym.id,
            Delay::Scheduled,
            "percent",
            "daily",
            "not adjusted",
            japan::JGB_LICENCE,
        ),
        "GTP" => provenance(
            growthepie::SOURCE,
            &sym.id,
            Delay::Scheduled,
            growthepie::series(&sym.id).map_or("", |s| s.metric.units),
            growthepie::FREQUENCY,
            "not adjusted",
            growthepie::LICENCE,
        ),
        "FF" => provenance(
            factors::SOURCE,
            &sym.id,
            Delay::Scheduled,
            factors::UNITS,
            factors::FREQUENCY,
            "not adjusted",
            factors::LICENCE,
        ),
        "FNG" => provenance(
            fear_greed::SOURCE,
            &sym.id,
            Delay::Scheduled,
            fear_greed::UNITS,
            "daily",
            "not adjusted",
            fear_greed::LICENCE,
        ),
        "WB" => provenance(
            world_bank::SOURCE,
            &sym.id,
            Delay::Scheduled,
            world_bank::series(&sym.id).map_or("", |s| s.indicator.units),
            world_bank::FREQUENCY,
            "not adjusted",
            world_bank::LICENCE,
        ),
        "OECD" => provenance(
            oecd::SOURCE,
            &sym.id,
            Delay::Scheduled,
            oecd::UNITS,
            oecd::FREQUENCY,
            "seasonally adjusted",
            oecd::LICENCE,
        ),
        "BLS" => match bls::series(&sym.id) {
            Some(s) => provenance(
                bls::SOURCE,
                &format!("{} · {}", s.id, s.code),
                Delay::Scheduled,
                s.units,
                s.frequency,
                if s.adjusted {
                    "seasonally adjusted"
                } else {
                    "not seasonally adjusted"
                },
                bls::LICENCE,
            ),
            None => provenance(bls::SOURCE, &sym.id, Delay::Scheduled, "", "", "", bls::LICENCE),
        },
        "BOE" | "BOC" => match central_banks::series(&sym.id) {
            Some(s) => provenance(
                s.bank.source(),
                &format!("{} · {}", s.id, s.code),
                Delay::Scheduled,
                s.units,
                s.every.label(),
                if s.adjusted {
                    "seasonally adjusted"
                } else {
                    "not seasonally adjusted"
                },
                s.bank.licence(),
            ),
            None => provenance(sym.exchange(), &sym.id, Delay::Scheduled, "", "", "", ""),
        },
        "OFR" | "GPR" | "EPU" => match risk::series(&sym.id) {
            Some(s) => provenance(
                s.file.source(),
                &format!("{} · {}", s.id, s.file.category()),
                Delay::Scheduled,
                s.units(),
                s.file.frequency(),
                "not seasonally adjusted",
                &format!("{} {}", s.file.licence(), s.file.note()),
            ),
            None => provenance(sym.exchange(), &sym.id, Delay::Scheduled, "", "", "", ""),
        },
        "DERIBIT" => match deribit::series(&sym.id) {
            Some(s) => provenance(
                "Deribit DVOL",
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            ),
            None => provenance(
                "Deribit DVOL",
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                "Deribit market data, personal use only: stored locally, no export or redistribution.",
            ),
        },
        "BW" => provenance(
            "Manual record",
            &sym.id,
            Delay::Scheduled,
            "value",
            "daily (manual)",
            "not seasonally adjusted",
            "Values transcribed or imported by the owner from their own CSV, stored only on this computer, personal only, never exported. Blockworks values keep Source: Blockworks; nothing is downloaded from Blockworks.",
        ),
        "LLAMA" => match defi::llama_series(&sym.id) {
            Some(s) => provenance(
                "DeFiLlama",
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            ),
            None => provenance(
                "DeFiLlama",
                &sym.id,
                Delay::Scheduled,
                "",
                "",
                "",
                "DeFiLlama data, personal non-commercial use with attribution.",
            ),
        },
        "TD" => provenance(
            "Twelve Data Basic",
            "US stock/ETF daily bars (TD:), internal/personal use",
            Delay::Scheduled,
            "USD",
            "US market, daily; weekly/monthly derived locally",
            "split-adjusted",
            "Twelve Data Basic, internal/personal use only: stored locally, never exported or redistributed. Daily bars, not a consolidated real-time feed; SPY/QQQ/DIA/IWM are ETFs, not the official indices.",
        ),
        "EOD" => provenance(
            "EODHD Free",
            "European stock/ETF end-of-day bars (EOD:), personal use",
            Delay::Scheduled,
            &sym.currency,
            "European market, daily; weekly/monthly derived locally",
            "split- and dividend-adjusted",
            "EODHD, personal non-commercial use only: stored locally, never exported or redistributed. End-of-day bars (Free: 20 calls/day, 1 year); the IBEX 35 entries are ETFs tracking it, not the official index.",
        ),
        "NASDAQ" | "NYSE" | "AMEX" => {
            let c = crate::hub::credentials();
            if c.alpaca.is_some() {
                let sip = c.alpaca.map(|(_, _, sip)| sip).unwrap_or(false);
                provenance(
                    "Alpaca",
                    if sip { "SIP feed (all US exchanges)" } else { "IEX feed" },
                    Delay::RealTime,
                    "USD",
                    "US market",
                    "split-adjusted",
                    "Market data by Alpaca, with your own keys.",
                )
            } else {
                yahoo(sym)
            }
        }
        "OANDA" => provenance(
            "OANDA",
            "your OANDA account",
            Delay::RealTime,
            &sym.currency,
            "forex week",
            "unadjusted",
            "Prices are OANDA's, from your own account.",
        ),
        // The derived recession probability registers like the
        // other stored macro series; EFFR (the only other NYFED:
        // symbol) keeps its live provenance below.
        "NYFED" if nyfed::series(&sym.id).is_some() => {
            let s = nyfed::series(&sym.id).expect("checked");
            provenance(
                "NY Fed",
                &format!("{} · {}", s.id, s.category),
                Delay::Scheduled,
                s.units,
                s.frequency,
                "not seasonally adjusted",
                &format!("Source: {}. {} {}", s.source, s.licence, s.note),
            )
        }
        "NYFED" => provenance(
            "NY Fed",
            "SOFR publication",
            Delay::Scheduled,
            "percent",
            "daily",
            "not seasonally adjusted",
            "Source: Federal Reserve Bank of New York.",
        ),
        _ => yahoo(sym),
    }
}

/// The worse of two delays, for a composite: unknown beats a known
/// delay, a known delay beats a publication schedule, and any of those
/// beats real-time. A composite is only as fresh as its stalest leg.
fn worst_delay(a: Delay, b: Delay) -> Delay {
    fn rank(d: Delay) -> (u8, u32) {
        match d {
            Delay::RealTime => (0, 0),
            Delay::Scheduled => (1, 0),
            Delay::Minutes(m) => (2, m),
            Delay::Unknown => (3, 0),
        }
    }
    if rank(b) > rank(a) { b } else { a }
}

fn yahoo(sym: &Symbol) -> Provenance {
    let delay = delayed_minutes(sym).map_or(Delay::Unknown, Delay::Minutes);
    provenance(
        "Yahoo Finance",
        "unofficial public endpoints",
        delay,
        if sym.currency.is_empty() { "" } else { &sym.currency },
        "exchange calendar",
        "split-adjusted",
        "Yahoo Finance data is unofficial and may be delayed; \
         add Alpaca keys (free) for real-time US stocks.",
    )
}

/// The prefixes of series kept in the local history database.
/// The chart's provider (`hub::provider_for`) and the instrument's
/// kind both read this one list: when each had its own, INE: and
/// BDE: series fell through to Yahoo and never charted.
const LOCAL_SERIES: &[&str] = &[
    "FRED", "ECB", "ESTAT", "INE", "BDE", "CM", "BGEO", "LLAMA", "BW", "EIA", "UST", "FD", "IMF", "CQ", "COT", "BIS",
    "DERIBIT", "FHFA", "MIVAU", "OFR", "GPR", "EPU", "BOE", "BOC", "BLS", "OECD", "WB", "FNG", "FF", "GTP", "BOJ",
    "JGB", "PSD", "HFM", "STFM",
];

/// Whether a symbol's points come from the local history database.
/// `NYFED:REC_PROB` is derived and stored there; `NYFED:EFFR` is
/// live and is not.
pub fn is_local_series(sym: &Symbol) -> bool {
    let base = crate::transform::parse_symbol(&sym.id).map(|(base, _)| base);
    base.as_deref().unwrap_or(&sym.id) == nyfed::REC_PROB_ID || LOCAL_SERIES.contains(&sym.exchange())
}

/// A traded symbol as a registered instrument.
pub fn instrument_for(sym: &Symbol) -> Instrument {
    Instrument {
        id: sym.id.clone(),
        name: if sym.description.is_empty() {
            sym.ticker().to_string()
        } else {
            sym.description.clone()
        },
        kind: if crate::expr::is_custom(&sym.id) {
            InstrumentKind::CustomIndex
        } else if crate::expr::is_expr(&sym.id) {
            InstrumentKind::Formula
        } else if is_local_series(sym) {
            InstrumentKind::MacroSeries
        } else {
            InstrumentKind::Asset
        },
        provenance: provenance_for(sym),
    }
}

/// The macro catalogues as registered instruments: FRED
/// (`FRED:DGS10`, …) then Europe (`ECB:DFR`, `ESTAT:HICP_EA`, …).
pub fn macro_catalog() -> Vec<Instrument> {
    let fred = fred::CATALOG.iter().map(|s| {
        let sym = Symbol::bare(&format!("FRED:{}", s.id));
        Instrument {
            id: sym.id.clone(),
            name: s.name.to_string(),
            kind: InstrumentKind::MacroSeries,
            provenance: provenance_for(&sym),
        }
    });
    let europe = europe::CATALOG.iter().map(|s| {
        let sym = Symbol::bare(s.id);
        Instrument {
            id: sym.id.clone(),
            name: s.name.to_string(),
            kind: InstrumentKind::MacroSeries,
            provenance: provenance_for(&sym),
        }
    });
    fred.chain(europe).collect()
}

/// The on-chain catalogues as registered instruments
/// (`CM:BTC_MVRV`, `BGEO:BTC_SOPR`, …). Kept apart from
/// `macro_catalog`: Research's macro strip reads that one, and
/// on-chain belongs in search and charts, not in the macro
/// overview.
pub fn onchain_catalog() -> Vec<Instrument> {
    onchain::CM_CATALOG
        .iter()
        .chain(onchain::BGEO_CATALOG)
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The CryptoQuant Basic derivatives series as registered
/// instruments (`CQ:BTC_FUNDING`, `CQ:ETH_OI`, …), for
/// search, charts and ratio legs. Kept apart from
/// `macro_catalog` like on-chain: derivatives belong in
/// search and charts, not in the macro overview strip.
pub fn derivatives_catalog() -> Vec<Instrument> {
    cryptoquant::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The DeFiLlama daily series as registered instruments
/// (`LLAMA:TVL`, `LLAMA:STABLE_MCAP`, …), for search, charts
/// and ratio legs. DexScreener has no instruments: its pairs
/// are a live snapshot with no candles, shown in Settings →
/// Data providers and never stored.
pub fn defi_catalog() -> Vec<Instrument> {
    defi::LLAMA_CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The manually recorded series (`BW:…`) already in the
/// local database, as registered instruments for search,
/// charts and ratio legs. Empty until the owner records one.
pub fn manual_catalog() -> Vec<Instrument> {
    let Ok(h) = crate::history::History::open() else {
        return Vec::new();
    };
    h.manual_series()
        .into_iter()
        .map(|(id, name)| {
            let sym = Symbol::bare(&id);
            Instrument {
                id: sym.id.clone(),
                name,
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The EIA energy series as registered instruments
/// (`EIA:RWTC`, `EIA:WCESTUS1`, …), for search, charts and
/// ratio legs. Kept apart from `macro_catalog` like on-chain:
/// commodities belong in search and charts, not in the macro
/// overview strip.
pub fn energy_catalog() -> Vec<Instrument> {
    eia::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The Treasury bonds series as registered instruments
/// (`UST:10Y`, `UST:TIPS10Y`, `UST:BE10Y`, …) plus the
/// locally derived New York Fed recession probability
/// (`NYFED:REC_PROB`, from the Treasury spread), for search,
/// charts and ratio legs. Kept apart from `macro_catalog`
/// like energy: bonds belong in search and charts, not in
/// the macro overview strip (which keeps its FRED curve).
/// EFFR is not here: it is a live symbol, already searchable.
pub fn bonds_catalog() -> Vec<Instrument> {
    let ust = treasury::CATALOG.iter().map(|s| {
        let sym = Symbol::bare(s.id);
        Instrument {
            id: sym.id.clone(),
            name: s.name.to_string(),
            kind: InstrumentKind::MacroSeries,
            provenance: provenance_for(&sym),
        }
    });
    let rec = nyfed::CATALOG.iter().map(|s| {
        let sym = Symbol::bare(s.id);
        Instrument {
            id: sym.id.clone(),
            name: s.name.to_string(),
            kind: InstrumentKind::MacroSeries,
            provenance: provenance_for(&sym),
        }
    });
    ust.chain(rec).collect()
}

/// The Fiscal Data series as registered instruments
/// (`FD:DEBT_TOTAL`, `FD:TGA`, `FD:DEFICIT`, …), for search,
/// charts and ratio legs. Kept apart from `macro_catalog`
/// like bonds: debt/cash/budget belong in search and charts,
/// not in the macro overview strip.
pub fn fiscal_catalog() -> Vec<Instrument> {
    fiscaldata::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The IMF PCPS metals/agriculture series as registered
/// instruments (`IMF:PGOLD`, `IMF:PCOPP`, `IMF:PWHEAMT`,
/// …), for search, charts and ratio legs. Monthly averages,
/// kept apart from `macro_catalog` like bonds and energy.
pub fn commodities_catalog() -> Vec<Instrument> {
    imf::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The CFTC COT positioning series (`COT:ES_NETPCT`, …),
/// for search, charts and ratio legs.
pub fn cot_catalog() -> Vec<Instrument> {
    cot::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The BIS global series (`BIS:TC_ES`, `BIS:GAP_US`, …),
/// for search, charts and ratio legs.
pub fn bis_catalog() -> Vec<Instrument> {
    bis::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// House prices and rents by place (`INE:IPV_MADRID`,
/// `MIVAU:VT_MALAGA`, `FHFA:CA`), for search, charts and
/// ratio legs.
pub fn housing_catalog() -> Vec<Instrument> {
    housing::CATALOG
        .iter()
        .map(|s| Instrument {
            id: s.id.clone(),
            name: s.name.clone(),
            kind: InstrumentKind::MacroSeries,
            provenance: provenance_for(&Symbol::bare(&s.id)),
        })
        .collect()
}

/// The Deribit DVOL series (`DERIBIT:BTC_DVOL`,
/// `DERIBIT:ETH_DVOL`), for search, charts and ratio legs.
pub fn deribit_catalog() -> Vec<Instrument> {
    deribit::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The stress and risk gauges (`OFR:FSI`, `GPR:DAILY`, `EPU:ES`),
/// for search, charts and ratio legs.
pub fn risk_catalog() -> Vec<Instrument> {
    risk::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The Bank of England's and Bank of Canada's series (`BOE:RATE`),
/// for search, charts and ratio legs.
pub fn central_banks_catalog() -> Vec<Instrument> {
    central_banks::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The US jobs and prices series (`BLS:CPI`),
/// for search, charts and ratio legs.
pub fn bls_catalog() -> Vec<Instrument> {
    bls::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// Hedge funds (`HFM:NET_ASSETS`) and US short-term funding
/// (`STFM:DVP_RATE`), for search, charts and ratio legs.
pub fn ofr_catalog() -> Vec<Instrument> {
    ofr::CATALOG
        .iter()
        .map(|s| Instrument {
            id: s.id.into(),
            name: s.name.into(),
            kind: InstrumentKind::MacroSeries,
            provenance: provenance_for(&Symbol::bare(s.id)),
        })
        .collect()
}

/// The world's harvests (`PSD:WHEAT_STOCKS_USE`), for search, charts
/// and ratio legs.
pub fn psd_catalog() -> Vec<Instrument> {
    psd::CATALOG
        .iter()
        .map(|s| Instrument {
            id: s.id.clone(),
            name: s.name.clone(),
            kind: InstrumentKind::MacroSeries,
            provenance: provenance_for(&Symbol::bare(&s.id)),
        })
        .collect()
}

/// Japan's series (`BOJ:CALL`) and bond yields (`JGB:10Y`), for search,
/// charts and ratio legs.
pub fn japan_catalog() -> Vec<Instrument> {
    let boj = japan::CATALOG.iter().map(|s| (s.id, s.name));
    boj.chain(japan::BONDS.iter().map(|b| (b.id, b.name)))
        .map(|(id, name)| Instrument {
            id: id.into(),
            name: name.into(),
            kind: InstrumentKind::MacroSeries,
            provenance: provenance_for(&Symbol::bare(id)),
        })
        .collect()
}

/// The daily activity of Ethereum and its layer 2s (`GTP:BASE_TX`),
/// for search, charts and ratio legs.
pub fn growthepie_catalog() -> Vec<Instrument> {
    growthepie::CATALOG
        .iter()
        .map(|s| Instrument {
            id: s.id.clone(),
            name: s.name.clone(),
            kind: InstrumentKind::MacroSeries,
            provenance: provenance_for(&Symbol::bare(&s.id)),
        })
        .collect()
}

/// The stock-market factors (`FF:US_VALUE`), for search, charts and
/// ratio legs.
pub fn factors_catalog() -> Vec<Instrument> {
    factors::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The crypto fear and greed index (`FNG:CRYPTO`), for search,
/// charts and ratio legs.
pub fn fear_greed_catalog() -> Vec<Instrument> {
    let sym = Symbol::bare(fear_greed::ID);
    vec![Instrument {
        id: sym.id.clone(),
        name: fear_greed::NAME.to_string(),
        kind: InstrumentKind::MacroSeries,
        provenance: provenance_for(&sym),
    }]
}

/// The World Bank's yearly figures (`WB:ES_MARKET_CAP`), for search,
/// charts and ratio legs.
pub fn world_bank_catalog() -> Vec<Instrument> {
    world_bank::CATALOG
        .iter()
        .map(|s| Instrument {
            id: s.id.clone(),
            name: s.name.clone(),
            kind: InstrumentKind::MacroSeries,
            provenance: provenance_for(&Symbol::bare(&s.id)),
        })
        .collect()
}

/// The OECD's cycle gauges (`OECD:ES_CLI`),
/// for search, charts and ratio legs.
pub fn oecd_catalog() -> Vec<Instrument> {
    oecd::CATALOG
        .iter()
        .map(|s| {
            let sym = Symbol::bare(s.id);
            Instrument {
                id: sym.id.clone(),
                name: s.name.to_string(),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&sym),
            }
        })
        .collect()
}

/// The local-transformation variants of every stored catalogue
/// series (`FRED:CPIAUCSL.YOY`, `UST:2S10S.Z10Y`, …), for search,
/// charts and ratio legs. Which variants are listed follows the
/// series' frequency (`Transform::for_frequency`); the name is
/// deliberately short — ticker plus bilingual transform label —
/// so a description search still finds the origin series first
/// instead of four copies of it. The full origin name, formula
/// and window travel in the provenance.
pub fn transform_catalog() -> Vec<Instrument> {
    // CryptoQuant is left out: its free plan starts with 30 days.
    let bases = macro_catalog()
        .into_iter()
        .chain(onchain_catalog())
        .chain(defi_catalog())
        .chain(energy_catalog())
        .chain(bonds_catalog())
        .chain(fiscal_catalog())
        .chain(commodities_catalog())
        .chain(cot_catalog())
        .chain(bis_catalog())
        .chain(deribit_catalog())
        .chain(risk_catalog())
        .chain(central_banks_catalog())
        .chain(bls_catalog())
        .chain(oecd_catalog())
        .chain(world_bank_catalog())
        .chain(fear_greed_catalog())
        .chain(factors_catalog())
        .chain(growthepie_catalog())
        .chain(japan_catalog())
        .chain(psd_catalog())
        .chain(ofr_catalog())
        .chain(housing_catalog());
    let mut out = Vec::new();
    for base in bases {
        // A net position or a gap crosses zero: a percent change of
        // it means nothing, so only the window statistics are offered.
        let signed = base.id.starts_with("COT:")
            || base.id.starts_with("OECD:")
            || (base.id.starts_with("WB:") && base.provenance.units.starts_with("percent"))
            || base.id == fear_greed::ID
            || japan::signed(&base.id)
            // Japan's yields spent years below zero.
            || base.id.starts_with("JGB:")
            // What a network keeps can go below zero.
            || (base.id.starts_with("GTP:") && base.id.ends_with("_PROFIT"))
            || base.id.starts_with("OFR:")
            || (base.id.starts_with("HFM:") && base.id.ends_with("_RETURN"))
            || base.id.ends_with("_YOY")
            || base.id == "BLS:PRODUCTIVITY"
            || base.id.starts_with("BIS:GAP_");
        let offered =
            crate::transform::Transform::for_frequency(if signed { "daily" } else { &base.provenance.calendar });
        // Hundreds of places: the yearly change is the one that
        // reads for a house price, the rest would flood the search.
        let offered = if housing::series(&base.id).is_some() {
            &[crate::transform::Transform::Yoy][..]
        } else {
            offered
        };
        for t in offered {
            let id = format!("{}.{}", base.id, t.suffix());
            out.push(Instrument {
                name: format!("{} · {}", base.id, t.label()),
                kind: InstrumentKind::MacroSeries,
                provenance: provenance_for(&Symbol::bare(&id)),
                id,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binance_is_real_time_and_labelled_its_own() {
        let p = provenance_for(&Symbol::bare("BINANCE:BTCUSDT"));
        assert_eq!(p.label(), "Binance · real-time");
        assert!(p.detail().contains("not a consolidated feed"));
    }

    #[test]
    fn us_stock_without_keys_is_yahoo_and_says_so() {
        let p = provenance_for(&Symbol::bare("NASDAQ:AAPL"));
        assert_eq!(p.provider, "Yahoo Finance");
        assert!(p.detail().contains("unofficial"));
    }

    #[test]
    fn ratio_inherits_components_and_worst_delay() {
        // Crypto (real-time) over a US stock without keys (Yahoo,
        // delay unknown): the ratio must not claim real-time.
        let p = provenance_for(&Symbol::bare("BINANCE:BTCUSDT/NASDAQ:AAPL"));
        assert_eq!(p.provider, "Formula");
        assert_eq!(p.delay, Delay::Unknown);
        assert!(p.endpoint.contains("BINANCE:BTCUSDT (Binance)"));
        assert!(p.endpoint.contains("NASDAQ:AAPL (Yahoo Finance)"));
        assert_eq!(p.units, "ratio");
        // Both legs live: the ratio is live too.
        let p = provenance_for(&Symbol::bare("BINANCE:BTCUSDT/BINANCE:ETHUSDT"));
        assert_eq!(p.delay, Delay::RealTime);
        // A macro leg makes it a publication schedule, not live.
        let p = provenance_for(&Symbol::bare("BINANCE:BTCUSDT/FRED:DGS10"));
        assert_eq!(p.delay, Delay::Scheduled);
        assert!(p.endpoint.contains("FRED:DGS10 (FRED)"));
    }

    #[test]
    fn custom_index_registers_as_itself_not_yahoo() {
        crate::expr::set_customs([(
            "CUSTOM:TESTIDX".to_string(),
            vec![(i64::MIN, "0.5*BINANCE:BTCUSDT + 0.5*BINANCE:ETHUSDT".to_string())],
        )]);
        let i = instrument_for(&Symbol::bare("CUSTOM:TESTIDX"));
        assert_eq!(i.kind, InstrumentKind::CustomIndex);
        assert_eq!(i.provenance.provider, "Custom index");
        assert_eq!(i.provenance.delay, Delay::RealTime);
        assert_eq!(i.provenance.units, "index points");
        crate::expr::set_customs([]);
    }

    #[test]
    fn macro_catalog_registers_with_provenance() {
        let cat = macro_catalog();
        assert_eq!(cat.len(), fred::CATALOG.len() + europe::CATALOG.len());
        assert_eq!(cat.len(), 186);
        let dgs10 = cat.iter().find(|i| i.id == "FRED:DGS10").unwrap();
        assert_eq!(dgs10.kind, InstrumentKind::MacroSeries);
        assert_eq!(dgs10.provenance.label(), "FRED · official releases");
        assert_eq!(dgs10.provenance.units, "percent");
        // Original source, licence and the history warning travel with
        // the series into the chart legend.
        let hy = cat.iter().find(|i| i.id == "FRED:BAMLH0A0HYM2").unwrap();
        assert!(hy.provenance.detail().contains("ICE BofA"));
        assert!(hy.provenance.detail().contains("3 years"));
        assert!(hy.provenance.endpoint.contains("Credit and stress"));
        // Europe registers the same way, keyless and attributed.
        let dfr = cat.iter().find(|i| i.id == "ECB:DFR").unwrap();
        assert_eq!(dfr.kind, InstrumentKind::MacroSeries);
        assert_eq!(dfr.provenance.label(), "ECB · official releases");
        assert!(dfr.provenance.detail().contains("Source: ECB statistics"));
        let hicp = cat.iter().find(|i| i.id == "ESTAT:HICP_ES").unwrap();
        assert_eq!(hicp.provenance.provider, "Eurostat");
        assert!(hicp.provenance.detail().contains("prc_hicp_minr"));
        // Currencies register the same way; a derived cross says
        // so in its provenance, with its legs named.
        let gbp = cat.iter().find(|i| i.id == "ECB:GBPUSD").unwrap();
        assert_eq!(gbp.provenance.provider, "ECB");
        assert!(gbp.provenance.detail().contains("Derived on this computer"));
        assert!(gbp.provenance.detail().contains("ECB:EURUSD / ECB:EURGBP"));
        // On-chain is not macro: it never enters this catalogue.
        assert!(!cat.iter().any(|i| i.id.starts_with("CM:") || i.id.starts_with("BGEO:")));
    }

    #[test]
    fn onchain_catalog_registers_with_provenance() {
        let cat = onchain_catalog();
        assert_eq!(cat.len(), 33);
        let mvrv = cat.iter().find(|i| i.id == "CM:BTC_MVRV").unwrap();
        assert_eq!(mvrv.kind, InstrumentKind::MacroSeries);
        assert_eq!(mvrv.provenance.provider, "Coin Metrics Community");
        assert!(mvrv.provenance.detail().contains("CC BY-NC 4.0"));
        // Derived series say they are derived, in provenance.
        let rp = cat.iter().find(|i| i.id == "CM:BTC_REALIZED_PRICE").unwrap();
        assert!(rp.provenance.detail().contains("Derived on this computer"));
        let sopr = cat.iter().find(|i| i.id == "BGEO:BTC_SOPR").unwrap();
        assert_eq!(sopr.provenance.provider, "BGeometrics");
        assert!(sopr.provenance.detail().contains("personal"));
        assert_eq!(
            instrument_for(&Symbol::bare("BGEO:BTC_SOPR")).kind,
            InstrumentKind::MacroSeries
        );
    }

    #[test]
    fn energy_catalog_registers_with_provenance() {
        let cat = energy_catalog();
        assert_eq!(cat.len(), 6);
        let wti = cat.iter().find(|i| i.id == "EIA:RWTC").unwrap();
        assert_eq!(wti.kind, InstrumentKind::MacroSeries);
        assert_eq!(wti.provenance.provider, "EIA");
        assert_eq!(wti.provenance.units, "dollars per barrel");
        assert!(wti.provenance.detail().contains("public domain"));
        assert!(wti.provenance.detail().contains("not real time"));
        let stocks = cat.iter().find(|i| i.id == "EIA:WCESTUS1").unwrap();
        assert!(stocks.provenance.detail().contains("10:30 ET"));
        assert_eq!(
            instrument_for(&Symbol::bare("EIA:RNGWHHD")).kind,
            InstrumentKind::MacroSeries
        );
        // Energy is not macro: it never enters that catalogue.
        assert!(!macro_catalog().iter().any(|i| i.id.starts_with("EIA:")));
    }

    #[test]
    fn derivatives_catalog_registers_with_provenance() {
        let cat = derivatives_catalog();
        assert_eq!(cat.len(), 15);
        let funding = cat.iter().find(|i| i.id == "CQ:BTC_FUNDING").unwrap();
        assert_eq!(funding.kind, InstrumentKind::MacroSeries);
        assert_eq!(funding.provenance.provider, "CryptoQuant Basic");
        assert_eq!(funding.provenance.units, "percent");
        assert!(funding.provenance.detail().contains("CC BY-NC 4.0"));
        assert!(funding.provenance.detail().contains("no export"));
        assert!(funding.provenance.detail().contains("30 days"));
        // The derived flow says it is derived, in provenance.
        let flow = cat.iter().find(|i| i.id == "CQ:BTC_FUND_FLOW").unwrap();
        assert!(flow.provenance.detail().contains("Derived on this computer"));
        assert_eq!(
            instrument_for(&Symbol::bare("CQ:ETH_OI")).kind,
            InstrumentKind::MacroSeries
        );
        // Derivatives are not macro: never in that catalogue.
        assert!(!macro_catalog().iter().any(|i| i.id.starts_with("CQ:")));
    }

    #[test]
    fn defi_catalog_registers_with_provenance() {
        let cat = defi_catalog();
        assert_eq!(cat.len(), 73);
        let tvl = cat.iter().find(|i| i.id == "LLAMA:TVL").unwrap();
        assert_eq!(tvl.kind, InstrumentKind::MacroSeries);
        assert_eq!(tvl.provenance.provider, "DeFiLlama");
        assert_eq!(tvl.provenance.units, "US dollars");
        assert!(tvl.provenance.detail().contains("attribution"));
        assert!(tvl.provenance.detail().contains("no export"));
        assert!(cat.iter().all(|i| i.id.starts_with("LLAMA:")));
    }

    #[test]
    fn bonds_catalog_carries_the_derived_recession_probability() {
        let cat = bonds_catalog();
        assert_eq!(cat.len(), treasury::CATALOG.len() + nyfed::CATALOG.len());
        let rec = cat.iter().find(|i| i.id == "NYFED:REC_PROB").unwrap();
        assert_eq!(rec.kind, InstrumentKind::MacroSeries);
        assert_eq!(rec.provenance.provider, "NY Fed");
        assert_eq!(rec.provenance.units, "percent");
        assert_eq!(rec.provenance.calendar, "monthly");
        assert!(
            rec.provenance.detail().contains("derived locally"),
            "{}",
            rec.provenance.detail()
        );
        assert!(rec.provenance.detail().contains("not an official"));
        assert!(rec.provenance.detail().contains("t+12"));
        assert_eq!(
            instrument_for(&Symbol::bare("NYFED:REC_PROB")).kind,
            InstrumentKind::MacroSeries
        );
        // EFFR keeps its live provenance and is not a stored series.
        assert!(!cat.iter().any(|i| i.id == "NYFED:EFFR"));
        let effr = provenance_for(&Symbol::bare("NYFED:EFFR"));
        assert_eq!(effr.provider, "NY Fed");
        assert_eq!(effr.calendar, "daily");
        // A ratio leg inherits the derived series' provenance.
        let ratio = provenance_for(&Symbol::bare("NYFED:REC_PROB/UST:3M10Y"));
        assert_eq!(ratio.provider, "Formula");
        assert!(ratio.endpoint.contains("NYFED:REC_PROB (NY Fed)"));
        assert!(ratio.endpoint.contains("UST:3M10Y (US Treasury)"));
    }

    #[test]
    fn cot_bis_deribit_catalogs_register_with_provenance() {
        let cat = cot_catalog();
        assert_eq!(cat.len(), 12);
        let es = cat.iter().find(|i| i.id == "COT:ES_NETPCT").unwrap();
        assert_eq!(es.provenance.provider, "CFTC COT");
        assert!(es.provenance.detail().contains("Public domain"));
        assert!(es.provenance.detail().contains("Tuesday"));
        let cat = bis_catalog();
        assert_eq!(cat.len(), 19);
        let tc = cat.iter().find(|i| i.id == "BIS:TC_ES").unwrap();
        assert_eq!(tc.provenance.provider, "BIS");
        assert!(tc.provenance.detail().contains("citing the BIS"));
        let cat = deribit_catalog();
        assert_eq!(cat.len(), 2);
        let dvol = cat.iter().find(|i| i.id == "DERIBIT:BTC_DVOL").unwrap();
        assert_eq!(dvol.provenance.provider, "Deribit DVOL");
        assert_eq!(dvol.provenance.units, "percent");
        assert!(dvol.provenance.detail().contains("no export"));
        // Ratio legs keep their own provenance.
        let p = provenance_for(&Symbol::bare("COT:ES_NETPCT/BIS:TC_US"));
        assert_eq!(p.delay, Delay::Scheduled);
        assert!(p.endpoint.contains("COT:ES_NETPCT (CFTC COT)"));
        assert!(p.endpoint.contains("BIS:TC_US (BIS)"));
    }

    #[test]
    fn housing_registers_with_its_source_and_yearly_change() {
        let p = provenance_for(&Symbol::bare("MIVAU:VT_MALAGA"));
        assert_eq!(
            (p.provider.as_str(), p.units.as_str()),
            ("MIVAU", "euros per square metre")
        );
        assert!(p.detail().contains("not a sale price"));
        assert!(provenance_for(&Symbol::bare("FHFA:CA")).detail().contains("FHFA"));
        assert_eq!(provenance_for(&Symbol::bare("INE:RENT_MADRID")).calendar, "annual");
        // The national index stays with the Europe catalogue.
        assert!(
            provenance_for(&Symbol::bare("INE:HPI"))
                .endpoint
                .contains("Europe · housing")
        );
        let offered: Vec<String> = transform_catalog()
            .into_iter()
            .map(|i| i.id)
            .filter(|id| id.starts_with("INE:RENT_MADRID"))
            .collect();
        assert_eq!(offered, ["INE:RENT_MADRID.YOY"]);
    }

    #[test]
    fn every_catalogued_series_charts_from_the_local_database() {
        let all = macro_catalog()
            .into_iter()
            .chain(onchain_catalog())
            .chain(derivatives_catalog())
            .chain(defi_catalog())
            .chain(energy_catalog())
            .chain(bonds_catalog())
            .chain(fiscal_catalog())
            .chain(commodities_catalog())
            .chain(cot_catalog())
            .chain(bis_catalog())
            .chain(deribit_catalog())
            .chain(risk_catalog())
            .chain(central_banks_catalog())
            .chain(bls_catalog())
            .chain(oecd_catalog())
            .chain(world_bank_catalog())
            .chain(fear_greed_catalog())
            .chain(factors_catalog())
            .chain(growthepie_catalog())
            .chain(japan_catalog())
            .chain(psd_catalog())
            .chain(ofr_catalog())
            .chain(housing_catalog())
            .chain(transform_catalog());
        for i in all {
            let sym = Symbol::bare(&i.id);
            assert!(is_local_series(&sym), "{} would go to a price provider", i.id);
            assert_eq!(instrument_for(&sym).kind, InstrumentKind::MacroSeries, "{}", i.id);
        }
        assert!(is_local_series(&Symbol::bare("BW:ETF_FLOW")));
        assert!(!is_local_series(&Symbol::bare(nyfed::ID)));
        assert!(!is_local_series(&Symbol::bare("NASDAQ:AAPL")));
    }

    #[test]
    fn transform_variants_register_as_derived_locally() {
        let cat = transform_catalog();
        // Monthly CPI gets all four; the daily 2s10s spread gets
        // the window statistics, not a percent change.
        for suffix in ["YOY", "3MANN", "Z10Y", "PCTL10Y"] {
            assert!(
                cat.iter().any(|i| i.id == format!("FRED:CPIAUCSL.{suffix}")),
                "CPI {suffix} searchable"
            );
        }
        assert!(cat.iter().any(|i| i.id == "UST:2S10S.Z10Y"));
        assert!(!cat.iter().any(|i| i.id == "UST:2S10S.YOY"));
        // The newer catalogues have them too; a net position gets
        // no percent change.
        for id in [
            "IMF:PGOLD.YOY",
            "BIS:HOUSE_ES.YOY",
            "COT:ES_NETPCT.PCTL10Y",
            "DERIBIT:BTC_DVOL.Z10Y",
            "OFR:FSI.PCTL10Y",
            "EPU:ES.PCTL10Y",
        ] {
            assert!(cat.iter().any(|i| i.id == id), "{id}");
        }
        assert!(
            !cat.iter()
                .any(|i| i.id == "COT:ES_NETPCT.YOY" || i.id == "OFR:FSI.YOY" || i.id == "BIS:GAP_ES.YOY")
        );
        let yoy = cat.iter().find(|i| i.id == "FRED:CPIAUCSL.YOY").unwrap();
        assert_eq!(yoy.kind, InstrumentKind::MacroSeries);
        assert_eq!(yoy.provenance.provider, "Derived locally · FRED");
        assert_eq!(yoy.provenance.units, "percent");
        assert_eq!(yoy.provenance.calendar, "monthly");
        assert!(yoy.provenance.detail().contains("Derived locally"));
        assert!(yoy.provenance.detail().contains("12 months earlier"));
        assert!(yoy.provenance.detail().contains("never"));
        // The origin's licence travels with the transformation.
        assert!(yoy.provenance.detail().contains("FRED"));
        // A ratio leg keeps the transformation's provenance.
        let p = provenance_for(&Symbol::bare("FRED:CPIAUCSL.YOY/FRED:PCEPILFE.YOY"));
        assert_eq!(p.provider, "Formula");
        assert!(p.endpoint.contains("Derived locally · FRED"));
    }
}
