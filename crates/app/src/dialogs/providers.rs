//! Settings → Data providers: keys for the sources that need an account.
//! Secrets go to the OS keychain; the rest (account ids, URLs, flags) to
//! the workspace settings. Each section says where to get its key.

use super::{Done, frame};
use crate::app::App;
use crate::i18n::{msg, nt, tr, trf, trm};
use crate::theme::Theme;
use egui::Ui;
use opentern_core::secrets;
use opentern_data::Credentials;
use opentern_data::check::{Keyed, Problem};
use opentern_data::creds::keys;
use std::sync::{Arc, Mutex};

pub const ALPACA_SIP: &str = "alpaca_sip";
pub const OANDA_ACCOUNT: &str = "oanda_account";
pub const OANDA_LIVE: &str = "oanda_live";
pub const IBKR_URL: &str = "ibkr_url";
/// The non-secret provider settings.
pub const SETTINGS: [&str; 4] = [ALPACA_SIP, OANDA_ACCOUNT, OANDA_LIVE, IBKR_URL];

/// Each checked provider and what's wrong with it, if anything.
type Checked = Vec<(Keyed, Option<Problem>)>;

/// A live DexScreener search and what it found. Display only:
/// pairs are never stored (see `opentern_data::defi`).
/// An explicit Twelve Data US symbol search (1 credit, only when
/// the user asks; never per keystroke).
#[derive(Default)]
struct TdSearch {
    busy: bool,
    found: Vec<opentern_data::twelvedata::Found>,
    fetched_ms: i64,
    error: String,
}

/// An explicit EODHD European symbol search (1 call of the
/// free 20/day, only when the user asks; never per keystroke).
#[derive(Default)]
struct EodSearch {
    busy: bool,
    found: Vec<opentern_data::eodhd::Found>,
    fetched_ms: i64,
    error: String,
}

#[derive(Default)]
struct DexSearch {
    busy: bool,
    pairs: Vec<opentern_data::defi::DexPair>,
    /// When the pairs were fetched (ms), for provenance.
    fetched_ms: i64,
    error: String,
}

pub struct Providers {
    alpaca_key: String,
    alpaca_secret: String,
    alpaca_sip: bool,
    oanda_token: String,
    oanda_account: String,
    oanda_live: bool,
    upstox_token: String,
    fred_key: String,
    coingecko_key: String,
    twelvedata_key: String,
    bgeometrics_key: String,
    eodhd_key: String,
    eia_key: String,
    cryptoquant_key: String,
    /// Live DexScreener pair search (no key, nothing stored).
    dex_query: String,
    /// Editable Blockworks dashboard links (`Label | URL`).
    bw_links: String,
    /// Manual `BW:` CSV being pasted for import.
    bw_csv: String,
    /// Result of the last manual import / link save.
    bw_msg: String,
    dex: Arc<Mutex<DexSearch>>,
    td_query: String,
    td: Arc<Mutex<TdSearch>>,
    eod_query: String,
    eod: Arc<Mutex<EodSearch>>,
    /// A TD: symbol picked in the form, opened by show/page.
    pending_open: Option<opentern_core::Symbol>,
    /// Filter for the source catalogue at the top.
    search: String,
    /// Catalogue filters: category and cost class (None = all).
    cat_filter: Option<opentern_data::sources::Category>,
    cost_filter: Option<opentern_data::sources::CostClass>,
    /// Last sync per source id, read from the local history
    /// database when the form opens: (source, last ok ms, error).
    sync: Vec<(String, i64, Option<String>)>,
    ibkr_on: bool,
    ibkr_url: String,
    /// Which secrets are already saved (fields stay empty: paste to replace).
    have: [bool; 11],
    error: String,
    /// Saved from the Settings page (shows "Saved.").
    saved: bool,
    /// The settings to check the keys with, when a check is due: on
    /// opening and after Save (`opentern_data::check`).
    check_due: Option<Vec<(String, Option<String>)>>,
    /// What the last check found (filled by its thread).
    checks: Arc<Mutex<Checked>>,
    /// "Check every source", at the top of the catalogue.
    source_check: super::source_check::SourceCheck,
}

/// The credentials in the keychain and settings (call off the UI thread:
/// a locked keychain may ask to be unlocked).
pub fn load_credentials(settings: &[(String, Option<String>)]) -> Credentials {
    let get = |k: &str| settings.iter().find(|(n, _)| n == k).and_then(|(_, v)| v.clone());
    let alpaca = match (secrets::get(keys::ALPACA_KEY), secrets::get(keys::ALPACA_SECRET)) {
        (Some(k), Some(s)) => Some((k, s, get(ALPACA_SIP).as_deref() == Some("1"))),
        _ => None,
    };
    let oanda = match (secrets::get(keys::OANDA_TOKEN), get(OANDA_ACCOUNT)) {
        (Some(t), Some(a)) if !a.is_empty() => Some((t, a, get(OANDA_LIVE).as_deref() == Some("1"))),
        _ => None,
    };
    Credentials {
        alpaca,
        oanda,
        upstox: secrets::get(keys::UPSTOX_TOKEN),
        ibkr: get(IBKR_URL).filter(|u| !u.is_empty()),
        fred: secrets::get(keys::FRED_KEY),
        coingecko: secrets::get(keys::COINGECKO_KEY),
        twelvedata: secrets::get(keys::TWELVEDATA_KEY),
        bgeometrics: secrets::get(keys::BGEOMETRICS_KEY),
        eodhd: secrets::get(keys::EODHD_KEY),
        eia: secrets::get(keys::EIA_KEY),
        cryptoquant: secrets::get(keys::CRYPTOQUANT_KEY),
    }
}

impl App {
    /// The non-secret provider settings, to read with the keychain.
    pub(crate) fn provider_settings(&self) -> Vec<(String, Option<String>)> {
        SETTINGS.iter().map(|k| (k.to_string(), self.store.value(k))).collect()
    }

    /// Reads the keys (on a background thread) and hands them to the hub.
    pub(crate) fn send_credentials(&self) {
        let settings = self.provider_settings();
        let tx = self.hub.sender();
        let proxy = self.store.value(super::proxy::PROXY).filter(|p| p.contains('@'));
        let _ = std::thread::Builder::new().name("credentials".into()).spawn(move || {
            if std::env::var_os("OPENTERN_HEADLESS").is_some() {
                return;
            }
            if let Some(p) = proxy
                && let Some(pass) = secrets::get(keys::PROXY_PASSWORD)
            {
                opentern_core::net::set_typed(Some(&opentern_core::net::join_password(&p, &pass)));
            }
            let c = load_credentials(&settings);
            // Europe (ECB + Eurostat) needs no key: it updates itself
            // in the background too, into the same local database.
            let _ = std::thread::Builder::new().name("europe-update".into()).spawn(|| {
                let _ = opentern_data::history::update_europe();
            });
            // On-chain daily series: Coin Metrics Community
            // needs no key and updates itself like Europe;
            // BGeometrics runs only with the user's free key
            // (without one, nothing runs and the catalogue says
            // NoKey, not an error). Both land in history.db.
            let _ = std::thread::Builder::new().name("coinmetrics-update".into()).spawn(|| {
                let _ = opentern_data::history::update_coinmetrics();
            });
            // DeFi daily series (TVL, stablecoin market cap):
            // DeFiLlama's public API needs no key and updates
            // itself like Europe and Coin Metrics.
            let _ = std::thread::Builder::new().name("defillama-update".into()).spawn(|| {
                let _ = opentern_data::history::update_defillama();
            });
            // US Treasury bonds (par/real curves and bills)
            // need no key and update themselves the same way;
            // the first run backfills year by year. CME
            // FedWatch is never automated (scraping banned,
            // API paid): it stays a manual web tool.
            let _ = std::thread::Builder::new().name("treasury-update".into()).spawn(|| {
                let _ = opentern_data::history::update_treasury();
            });
            // Fiscal Data (federal debt, TGA cash, monthly
            // budget) needs no key either and updates itself
            // the same way into history.db.
            let _ = std::thread::Builder::new().name("fiscaldata-update".into()).spawn(|| {
                let _ = opentern_data::history::update_fiscaldata();
            });
            // IMF PCPS metals/agriculture (monthly averages)
            // needs no key and updates itself the same way
            // into history.db: one small request, at most
            // twice a day.
            let _ = std::thread::Builder::new().name("imf-update".into()).spawn(|| {
                let _ = opentern_data::history::update_imf();
            });
            // CFTC COT positioning, BIS global statistics and
            // Deribit DVOL need no key either and update
            // themselves the same way into history.db.
            let _ = std::thread::Builder::new().name("cot-update".into()).spawn(|| {
                let _ = opentern_data::history::update_cot();
            });
            let _ = std::thread::Builder::new().name("bis-update".into()).spawn(|| {
                let _ = opentern_data::history::update_bis();
            });
            // House prices and rents by place (INE, MIVAU, FHFA):
            // no key, five files at most every three days.
            let _ = std::thread::Builder::new().name("housing-update".into()).spawn(|| {
                let _ = opentern_data::history::update_housing();
            });
            // US private rounds (SEC Form D): no key, a file per
            // quarter, only the ones not stored yet.
            let _ = std::thread::Builder::new().name("form-d-update".into()).spawn(|| {
                let _ = opentern_data::form_d::update();
            });
            let _ = std::thread::Builder::new().name("deribit-update".into()).spawn(|| {
                let _ = opentern_data::history::update_deribit();
            });
            // Hedge funds and US short-term funding: no key, two requests.
            let _ = std::thread::Builder::new().name("ofr-update".into()).spawn(|| {
                let _ = opentern_data::history::update_ofr();
            });
            // World harvests: no key, five files a month old at most.
            let _ = std::thread::Builder::new().name("harvests-update".into()).spawn(|| {
                let _ = opentern_data::history::update_psd();
            });
            // Japan (its central bank and bonds): no key, small files.
            let _ = std::thread::Builder::new().name("japan-update".into()).spawn(|| {
                let _ = opentern_data::history::update_japan();
            });
            // Ethereum and its layer 2s (growthepie): no key, one file at
            // most twice a day; four the first time.
            let _ = std::thread::Builder::new().name("growthepie-update".into()).spawn(|| {
                let _ = opentern_data::history::update_growthepie();
            });
            // Stock-market factors: no key, four small files a week.
            let _ = std::thread::Builder::new().name("factors-update".into()).spawn(|| {
                let _ = opentern_data::history::update_factors();
            });
            // The crypto fear and greed index: no key, one small request.
            let _ = std::thread::Builder::new().name("fear-greed-update".into()).spawn(|| {
                let _ = opentern_data::history::update_fear_greed();
            });
            // The World Bank's yearly figures: no key, eight requests a month.
            let _ = std::thread::Builder::new().name("world-bank-update".into()).spawn(|| {
                let _ = opentern_data::history::update_world_bank();
            });
            // The OECD's cycle gauges: no key, one request every three days.
            let _ = std::thread::Builder::new().name("oecd-update".into()).spawn(|| {
                let _ = opentern_data::history::update_oecd();
            });
            // US jobs and prices (BLS): no key, one request at most
            // twice a day.
            let _ = std::thread::Builder::new().name("bls-update".into()).spawn(|| {
                let _ = opentern_data::history::update_bls();
            });
            // Bank of England and Bank of Canada: no key, three
            // requests each at most twice a day.
            let _ = std::thread::Builder::new()
                .name("central-banks-update".into())
                .spawn(|| {
                    let _ = opentern_data::history::update_central_banks();
                });
            // Stress and risk gauges (OFR, GPR, EPU): no key, five
            // files a few times a day at most.
            let _ = std::thread::Builder::new().name("risk-update".into()).spawn(|| {
                let _ = opentern_data::history::update_risk();
            });
            // Official headlines (Fed, ECB, CNMV): no key. They keep
            // being read while the app is open, because the CNMV's
            // company feeds only carry the current session.
            opentern_data::official_news::keep_updated();
            // EIA energy series run only with the user's free
            // key (without one, nothing runs and the catalogue
            // says NoKey, not an error). They land in history.db.
            if let Some(key) = c.eia.clone() {
                let _ = std::thread::Builder::new().name("eia-update".into()).spawn(move || {
                    let _ = opentern_data::history::update_eia(&key);
                });
            }
            // CryptoQuant Basic derivatives series run only
            // with the user's free key (without one, nothing
            // runs and the catalogue says NoKey, not an
            // error). They land in history.db.
            if let Some(key) = c.cryptoquant.clone() {
                let _ = std::thread::Builder::new()
                    .name("cryptoquant-update".into())
                    .spawn(move || {
                        let _ = opentern_data::history::update_cryptoquant(&key);
                    });
            }
            if let Some(key) = c.bgeometrics.clone() {
                let _ = std::thread::Builder::new()
                    .name("bgeometrics-update".into())
                    .spawn(move || {
                        let _ = opentern_data::history::update_bgeometrics(&key);
                    });
            }
            // BTC 15-minute history (Coinbase BTC-USD, Binance
            // BTCUSDT) backfills and stays current in the local
            // history database, window by window, resuming after
            // any interruption. Public data, no key.
            let _ = std::thread::Builder::new().name("crypto15-update".into()).spawn(|| {
                let _ = opentern_data::crypto15::update_crypto15_pilot();
            });
            // The historical/cycle database updates itself in the
            // background (at most twice a day, spaced requests); the
            // UI never waits for it. Without a FRED key, nothing runs.
            if let Some(key) = c.fred.clone() {
                let _ = std::thread::Builder::new()
                    .name("history-update".into())
                    .spawn(move || {
                        let _ = opentern_data::history::update_fred(&key);
                    });
            }
            let _ = tx.send(opentern_data::Request::Credentials(c));
        });
    }

    pub(crate) fn open_providers(&mut self) {
        self.modal = Some(super::Modal::Providers(Box::new(self.providers_form())));
    }

    /// The providers form, filled from the keychain and settings.
    pub(crate) fn providers_form(&self) -> Providers {
        let v = |k: &str| self.store.value(k).unwrap_or_default();
        let have = [
            secrets::get(keys::ALPACA_KEY).is_some(),
            secrets::get(keys::ALPACA_SECRET).is_some(),
            secrets::get(keys::OANDA_TOKEN).is_some(),
            secrets::get(keys::UPSTOX_TOKEN).is_some(),
            secrets::get(keys::FRED_KEY).is_some(),
            secrets::get(keys::COINGECKO_KEY).is_some(),
            secrets::get(keys::TWELVEDATA_KEY).is_some(),
            secrets::get(keys::BGEOMETRICS_KEY).is_some(),
            secrets::get(keys::EODHD_KEY).is_some(),
            secrets::get(keys::EIA_KEY).is_some(),
            secrets::get(keys::CRYPTOQUANT_KEY).is_some(),
        ];
        let sync = opentern_data::history::History::open()
            .map(|h| {
                [
                    "fred",
                    "fred-calendar",
                    "ecb",
                    "eurostat",
                    "ine",
                    "bde",
                    "coinbase",
                    "binance",
                    "coinmetrics",
                    "bgeometrics",
                    "defillama",
                    "dexscreener",
                    "twelvedata",
                    "eodhd",
                    "eia",
                    "us-treasury",
                    "fiscaldata",
                    "imf",
                    "cryptoquant",
                    "cftc-cot",
                    "bis",
                    "deribit",
                    "growthepie",
                    "fama-french",
                    "fear-greed",
                    "world-bank",
                    "oecd-cli",
                    "bls",
                    "boe",
                    "boc",
                    "boj",
                    "mof-japan",
                    "usda-psd",
                    "ofr-monitors",
                    "ofr",
                    "gpr",
                    "epu",
                    "fhfa",
                    "mivau",
                    "fed-news",
                    "ecb-news",
                    "cnmv",
                    "sec-form-d",
                ]
                .iter()
                .map(|id| {
                    let (ok, err) = h.sync_status(id);
                    (id.to_string(), ok, err)
                })
                .collect()
            })
            .unwrap_or_default();
        Providers {
            alpaca_key: String::new(),
            alpaca_secret: String::new(),
            alpaca_sip: v(ALPACA_SIP) == "1",
            oanda_token: String::new(),
            oanda_account: v(OANDA_ACCOUNT),
            oanda_live: v(OANDA_LIVE) == "1",
            upstox_token: String::new(),
            fred_key: String::new(),
            coingecko_key: String::new(),
            twelvedata_key: String::new(),
            bgeometrics_key: String::new(),
            eodhd_key: String::new(),
            eia_key: String::new(),
            cryptoquant_key: String::new(),
            dex_query: String::new(),
            bw_links: {
                let saved = v("blockworks_links");
                if saved.trim().is_empty() {
                    opentern_data::defi::BLOCKWORKS_LINKS
                        .iter()
                        .map(|(label, url)| format!("{label} | {url}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    saved
                }
            },
            bw_csv: String::new(),
            bw_msg: String::new(),
            dex: Default::default(),
            td_query: String::new(),
            td: Default::default(),
            eod_query: String::new(),
            eod: Default::default(),
            pending_open: None,
            search: String::new(),
            cat_filter: None,
            cost_filter: None,
            sync,
            ibkr_on: !v(IBKR_URL).is_empty(),
            ibkr_url: if v(IBKR_URL).is_empty() {
                "https://localhost:5000".into()
            } else {
                v(IBKR_URL)
            },
            have,
            error: String::new(),
            saved: false,
            check_due: self.key_checks().then(|| self.provider_settings()),
            checks: Default::default(),
            source_check: if std::env::var("OPENTERN_STILL").is_ok_and(|v| v.split(',').any(|p| p == "source-check")) {
                super::source_check::SourceCheck::sample()
            } else {
                Default::default()
            },
        }
    }

    /// Whether keys are checked against the services (not in demo mode,
    /// which fetches nothing, nor in headless runs).
    fn key_checks(&self) -> bool {
        !self.demo && std::env::var_os("OPENTERN_HEADLESS").is_none()
    }
}

fn secret_field(ui: &mut Ui, value: &mut String, saved: bool, hint: &str) {
    let hint = if saved {
        tr("Saved in your keychain (paste to replace)")
    } else {
        hint
    };
    ui.add(
        crate::widgets::field(value)
            .password(true)
            .hint_text(hint)
            .desired_width(ui.available_width().min(260.0)),
    );
}

fn note(ui: &mut Ui, t: &Theme, text: &str) {
    ui.label(egui::RichText::new(text).color(t.text3).size(11.5));
}

/// A dollar amount in compact form ($1.23B, $456K, $7.89).
fn fmt_usd(v: f64) -> String {
    let a = v.abs();
    if a >= 1e9 {
        format!("${:.2}B", v / 1e9)
    } else if a >= 1e6 {
        format!("${:.2}M", v / 1e6)
    } else if a >= 1e3 {
        format!("${:.1}K", v / 1e3)
    } else if a >= 1.0 {
        format!("${v:.2}")
    } else {
        format!("${v:.6}")
    }
}

impl Providers {
    pub fn show(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) -> Done {
        let mut done = Done::Keep;
        // Room for the title, the note above the fields, an error and the
        // buttons; the fields scroll on short windows.
        let error = if self.error.is_empty() { 0.0 } else { 26.0 };
        let max_h = (ui.ctx().content_rect().height() - 270.0 - error).max(200.0);
        let close = frame(ui, t, tr("Data providers"), 480.0, |ui| {
            note(
                ui,
                t,
                tr(
                    "Crypto (Binance, Bybit, OKX, Coinbase, Kraken), Yahoo and SEC EDGAR need nothing. Add a key \
                 to use a source that needs an account. Keys stay in your system keychain and are only sent \
                 to their own provider; each provider receives your IP and the symbols or series you ask for. \
                 Watchlists, layouts and alerts never leave this computer. No telemetry.",
                ),
            );
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .max_height(max_h)
                .show(ui, |ui| self.fields(ui, t, app));
            if !self.error.is_empty() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(trm(&self.error)).color(t.neg));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::primary(ui, tr("Save")).clicked() {
                        match self.save(app) {
                            Ok(()) => done = Done::Close,
                            Err(e) => self.error = e,
                        }
                    }
                    if crate::widgets::secondary(ui, tr("Cancel")).clicked() {
                        done = Done::Close;
                    }
                });
            });
        });
        if close {
            done = Done::Close;
        }
        if let Some(sym) = self.pending_open.take() {
            app.chart.tf = opentern_core::Timeframe::parse("1D").expect("valid");
            app.open_symbol(sym);
            done = Done::Close;
        }
        done
    }

    /// Starts a due key check on its own thread (reading the keychain
    /// there too); the form shows what it finds.
    fn start_check(&mut self, ctx: &egui::Context) {
        let Some(settings) = self.check_due.take() else { return };
        let (out, ctx) = (self.checks.clone(), ctx.clone());
        out.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let _ = std::thread::Builder::new().name("key-check".into()).spawn(move || {
            let found = opentern_data::check::check_all(&load_credentials(&settings));
            *out.lock().unwrap_or_else(|e| e.into_inner()) = found;
            ctx.request_repaint();
        });
    }

    /// What's wrong with a provider's key, under its section; nothing when
    /// it's fine or unchecked.
    fn problem(&self, ui: &mut Ui, t: &Theme, which: Keyed) {
        let found = self.checks.lock().unwrap_or_else(|e| e.into_inner());
        let Some((_, Some(p))) = found.iter().find(|(k, _)| *k == which) else {
            return;
        };
        let name = which.name();
        let text = match (p, which) {
            (Problem::Refused, Keyed::CoinGecko) => {
                tr("CoinGecko refused the key. Check it is a Demo key and save again.").to_string()
            }
            (Problem::Refused, Keyed::TwelveData) => {
                tr("Twelve Data refused the key. Check it and save again.").to_string()
            }
            (Problem::Refused, Keyed::Upstox) => {
                tr("Upstox refused the token. It lasts until the next morning: paste a new one.").to_string()
            }
            (Problem::Refused, _) => trf!("{name} refused the key. Check it and save again."),
            (Problem::Unreachable, Keyed::Ibkr) => tr("Can't reach the IBKR gateway. Start it and log in.").to_string(),
            (Problem::Unreachable, _) => {
                trf!("Can't reach {name}. Check your connection or proxy (Settings → General).")
            }
            (Problem::NotLoggedIn, _) => {
                tr("The IBKR gateway isn't logged in. Log in to it in your browser.").to_string()
            }
            (Problem::Other(m), _) => trm(m).to_string(),
        };
        ui.label(egui::RichText::new(text).color(t.neg).size(11.5));
    }

    /// The form's sections (shared by the dialog and the Settings page).
    fn fields(&mut self, ui: &mut Ui, t: &Theme, app: &mut App) {
        self.start_check(ui.ctx());
        self.catalogue(ui, t, app);
        // Labels take less room when the form is narrow (Settings beside
        // the widget panel in a small window).
        let lw = (ui.available_width() * 0.36).clamp(110.0, 170.0);
        let form_row = |ui: &mut Ui, t: &Theme, label: &str, control: &mut dyn FnMut(&mut Ui)| {
            super::form_row_w(ui, t, lw, label, |ui| control(ui))
        };
        super::section_beta(ui, t, tr("Alpaca · US stocks"));
        note(
            ui,
            t,
            tr("Free real-time prices (IEX). Keys: app.alpaca.markets → API keys."),
        );
        form_row(ui, t, tr("Key ID"), &mut |ui| {
            secret_field(ui, &mut self.alpaca_key, self.have[0], "PK…")
        });
        form_row(ui, t, tr("Secret key"), &mut |ui| {
            secret_field(ui, &mut self.alpaca_secret, self.have[1], "")
        });
        form_row(ui, t, tr("Feed"), &mut |ui| {
            crate::widgets::checkbox(ui, &mut self.alpaca_sip, tr("My plan includes SIP"))
                .on_hover_text(tr("SIP: prices from all US exchanges, not just IEX"));
        });
        self.problem(ui, t, Keyed::Alpaca);
        super::section_beta(ui, t, tr("OANDA · forex and CFDs"));
        note(
            ui,
            t,
            tr("Token: OANDA → My Services → Manage API Access. Use symbols like OANDA:EURUSD."),
        );
        form_row(ui, t, tr("API token"), &mut |ui| {
            secret_field(ui, &mut self.oanda_token, self.have[2], "")
        });
        form_row(ui, t, tr("Account ID"), &mut |ui| {
            ui.add(
                crate::widgets::field(&mut self.oanda_account)
                    .hint_text("101-…")
                    .desired_width(ui.available_width().min(260.0)),
            );
        });
        form_row(ui, t, tr("Account"), &mut |ui| {
            crate::widgets::radio(ui, &mut self.oanda_live, false, tr("Practice"));
            crate::widgets::radio(ui, &mut self.oanda_live, true, tr("Live"));
        });
        self.problem(ui, t, Keyed::Oanda);
        super::section_beta(ui, t, tr("Upstox · NSE and BSE"));
        note(
            ui,
            t,
            tr(
                "Real-time Indian prices with an Upstox account. Make an app at upstox.com/developer and paste \
                 its access token (it lasts until the next morning).",
            ),
        );
        form_row(ui, t, tr("Access token"), &mut |ui| {
            secret_field(ui, &mut self.upstox_token, self.have[3], "")
        });
        self.problem(ui, t, Keyed::Upstox);
        super::section_beta(ui, t, tr("FRED · US macro and cycle data"));
        note(
            ui,
            t,
            tr(
                "Free key: fredaccount.stlouisfed.org → API Keys. With it, the app keeps a local \
                 historical database of 99 US cycle series (recession, jobs, inflation, rates, \
                 credit, housing, liquidity), updated by itself on this computer only: the data \
                 and your key never leave it, and nothing is shared or republished. Without it, \
                 everything else works as before.",
            ),
        );
        note(ui, t, opentern_data::fred::NOTICE);
        form_row(ui, t, tr("API key"), &mut |ui| {
            secret_field(ui, &mut self.fred_key, self.have[4], "")
        });
        super::section_beta(ui, t, tr("CoinGecko · crypto breadth (optional)"));
        note(
            ui,
            t,
            tr(
                "Free Demo key: coingecko.com → API. For market cap, dominance and rankings                  across coins (100 calls/minute, 10,000/month, attribution required). The                  adapter is not wired yet: saving the key only validates and keeps it in your                  keychain, ready for when it lands; nothing is fetched meanwhile.",
            ),
        );
        form_row(ui, t, tr("API key"), &mut |ui| {
            secret_field(ui, &mut self.coingecko_key, self.have[5], "")
        });
        self.problem(ui, t, Keyed::CoinGecko);
        super::section_beta(ui, t, tr("Twelve Data · US stocks and ETFs, daily (optional)"));
        note(
            ui,
            t,
            tr(
                "Free Basic key: twelvedata.com. Daily bars for US stocks and ETFs as TD: symbols (for example TD:AAPL), split-adjusted, with weekly and monthly derived on this computer. SPY, QQQ, DIA and IWM are ETFs tracking the S&P 500, Nasdaq-100, Dow Jones and Russell 2000, not the official indices. Basic is internal/personal use: bars are stored only in this computer's local database, never exported or redistributed, and it is not a consolidated real-time feed. Limits: 8 credits/minute and 800/day (UTC); one search or one symbol costs 1 credit, and the app counts them. Twelve Data receives your key, IP and the symbols you ask for; the key itself stays in your keychain. A saved key is not a connection: the first search or chart is the real sync.",
            ),
        );
        form_row(ui, t, tr("API key"), &mut |ui| {
            secret_field(ui, &mut self.twelvedata_key, self.have[6], "")
        });
        self.problem(ui, t, Keyed::TwelveData);
        self.td_section(ui, t);
        super::section_beta(ui, t, tr("EODHD · Europe and IBEX, daily (optional)"));
        note(
            ui,
            t,
            tr(
                "Free key: eodhd.com. End-of-day bars for European stocks and ETFs as EOD: symbols (for example EOD:SAN.MC for Santander in Madrid, EOD:SAP.XETRA), adjusted for splits and dividends, with weekly and monthly derived on this computer. The IBEX 35 itself has no clean free feed, so its shortcuts are ETFs tracking it (AMIBX.MC, BBVAI.MC, LYXIB.MC), not the official index. Personal non-commercial use: bars are stored only in this computer's local database, never exported or redistributed. Free limits: 20 calls/day (resets at midnight GMT) and 1 year of history; one search or one symbol costs 1 call, the app counts them, and the key is never checked on its own so no call is wasted. EODHD receives your key, IP and the symbols you ask for; the key itself stays in your keychain. A saved key is not a connection: the first search or chart is the real sync.",
            ),
        );
        form_row(ui, t, tr("API key"), &mut |ui| {
            secret_field(ui, &mut self.eodhd_key, self.have[8], "")
        });
        self.eod_section(ui, t);
        super::section_beta(ui, t, tr("BGeometrics · Bitcoin on-chain cycle (optional)"));
        note(
            ui,
            t,
            tr(
                "Free key: register at portal.bgeometrics.com (no card). With it, the app keeps 12 Bitcoin cycle indicators (MVRV, SOPR, NUPL, realized price, STH/LTH splits) in the local historical database, at most 12 requests a day of the free 15, last 4 years, most series without the recent 7 days. The key is not checked on its own, so no quota is wasted: the first sync proves it. Without it, everything else works, and Coin Metrics on-chain data needs no key at all.",
            ),
        );
        form_row(ui, t, tr("API key"), &mut |ui| {
            secret_field(ui, &mut self.bgeometrics_key, self.have[7], "")
        });
        super::section_beta(ui, t, tr("EIA · energy spot and inventories (optional)"));
        note(
            ui,
            t,
            tr(
                "Free key: register at eia.gov/opendata; the key arrives by email. With it, the app keeps daily spot prices (WTI, Brent and Henry Hub as EIA:RWTC, EIA:RBRTE and EIA:RNGWHHD — spot, not futures and not real time) and weekly US petroleum inventories (crude excluding SPR, gasoline and distillates, published Wednesdays 10:30 ET) in the local historical database, at most twice a day. EIA data is US government public domain, reused with attribution. The key is not checked on its own: the first sync proves it, and a saved key alone does not mark it connected. Metals and agriculture have no clean free official daily source yet and stay on the labelled Yahoo symbols. Without the key, everything else works.",
            ),
        );
        form_row(ui, t, tr("API key"), &mut |ui| {
            secret_field(ui, &mut self.eia_key, self.have[9], "")
        });
        super::section_beta(ui, t, tr("CryptoQuant Basic · crypto derivatives, daily (optional)"));
        note(
            ui,
            t,
            tr(
                "Free Basic key: register at cryptoquant.com and create an API key. With it, the app keeps daily BTC/ETH derivatives series in the local historical database as CQ: symbols (CQ:BTC_FUNDING, CQ:BTC_OI, CQ:BTC_LIQ_LONG, CQ:ETH_FUNDING and eleven more: funding, open interest, long/short liquidations, taker buy/sell ratio, Coinbase premium and BTC fund holdings with its daily change derived here). Basic is market/derivatives only: on-chain data needs the paid Professional plan and is not asked for. Limits: 10,000 credits/month, 10 requests/minute, daily data and about 30 days of lookback, so history starts there and grows on this computer; a longer gap cannot be recovered on Basic. The sync asks 10 grouped calls at most once a day, spaced out; credits charged per call are not published, so after the first sync check the credit balance in your CryptoQuant account (Settings, API) against the calls counted below. Terms: internal non-commercial use under CC BY-NC 4.0 with attribution; the series stay in this computer's local database, never exported or redistributed. CryptoQuant receives your key, IP, the time and the endpoints asked for; the key itself stays in your keychain and no balances or addresses ever leave this computer. The key is not checked on its own: the first sync proves it, and a saved key alone does not mark it connected. Without the key, everything else works.",
            ),
        );
        note(
            ui,
            t,
            &trf!(
                "Calls counted on this computer this month: {calls} (credits per call are not published; compare with your CryptoQuant account).",
                calls = opentern_data::cryptoquant::calls_this_month()
            ),
        );
        form_row(ui, t, tr("API key"), &mut |ui| {
            secret_field(ui, &mut self.cryptoquant_key, self.have[10], "")
        });
        self.dex_section(ui, t);
        self.blockworks_section(ui, t, app);
        super::section_beta(ui, t, tr("Interactive Brokers"));
        note(
            ui,
            t,
            tr(
                "Run IBKR's Client Portal gateway and log in; then use symbols like IBKR:AAPL. Needs IBKR \
                 market-data subscriptions.",
            ),
        );
        form_row(ui, t, tr("Use the gateway"), &mut |ui| {
            crate::widgets::checkbox(ui, &mut self.ibkr_on, "");
        });
        if self.ibkr_on {
            form_row(ui, t, tr("Gateway URL"), &mut |ui| {
                ui.add(crate::widgets::field(&mut self.ibkr_url).desired_width(ui.available_width().min(260.0)));
            });
            self.problem(ui, t, Keyed::Ibkr);
        }
    }

    /// The Settings page's version: no frame, Save in line.
    pub fn page(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) {
        note(
            ui,
            t,
            tr(
                "Crypto (Binance, Bybit, OKX, Coinbase, Kraken), Yahoo and SEC EDGAR need nothing. Add a key \
             to use a source that needs an account. Keys stay in your system keychain and are only sent \
             to their own provider; each provider receives your IP and the symbols or series you ask for. \
             Watchlists, layouts and alerts never leave this computer. No telemetry.",
            ),
        );
        let before = (
            self.alpaca_key.clone(),
            self.alpaca_secret.clone(),
            self.oanda_token.clone(),
            self.upstox_token.clone(),
            self.fred_key.clone(),
            self.coingecko_key.clone(),
            self.twelvedata_key.clone(),
            self.bgeometrics_key.clone(),
            self.eodhd_key.clone(),
            self.eia_key.clone(),
            self.cryptoquant_key.clone(),
        );
        self.fields(ui, t, app);
        if let Some(sym) = self.pending_open.take() {
            app.chart.tf = opentern_core::Timeframe::parse("1D").expect("valid");
            app.open_symbol(sym);
        }
        if before
            != (
                self.alpaca_key.clone(),
                self.alpaca_secret.clone(),
                self.oanda_token.clone(),
                self.upstox_token.clone(),
                self.fred_key.clone(),
                self.coingecko_key.clone(),
                self.twelvedata_key.clone(),
                self.bgeometrics_key.clone(),
                self.eodhd_key.clone(),
                self.eia_key.clone(),
                self.cryptoquant_key.clone(),
            )
        {
            self.saved = false;
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if crate::widgets::primary(ui, tr("Save")).clicked() {
                match self.save(app) {
                    Ok(()) => {
                        self.saved = true;
                        self.error.clear();
                    }
                    Err(e) => self.error = e,
                }
            }
            if !self.error.is_empty() {
                ui.label(egui::RichText::new(trm(&self.error)).color(t.neg));
            } else if self.saved {
                ui.label(egui::RichText::new(tr("Saved.")).color(t.text3));
            }
        });
    }

    /// Twelve Data: index-ETF shortcuts, credits used today and an
    /// explicit US symbol search with a minimal provenance card.
    fn td_section(&mut self, ui: &mut Ui, t: &Theme) {
        let used = opentern_data::twelvedata::credits_used_today();
        note(
            ui,
            t,
            &trf!(
                "Credits used today: {used} of 800 (Basic, resets at midnight UTC). Index ETFs, daily:",
                used = used
            ),
        );
        ui.horizontal_wrapped(|ui| {
            for (ticker, _, index) in opentern_data::twelvedata::INDEX_ETFS {
                let label = format!("TD:{ticker} · ETF · {index}");
                if crate::widgets::secondary(ui, &label).clicked() {
                    self.pending_open = Some(opentern_data::twelvedata::etf_symbol(ticker));
                }
            }
        });
        let (busy, found, fetched_ms, error) = {
            let d = self.td.lock().unwrap_or_else(|e| e.into_inner());
            (d.busy, d.found.clone(), d.fetched_ms, d.error.clone())
        };
        if fetched_ms > 0 || !error.is_empty() {
            match self.sync.iter_mut().find(|(id, _, _)| id == "twelvedata") {
                Some((_, ok, err)) => {
                    if fetched_ms > 0 {
                        *ok = fetched_ms;
                    }
                    *err = (!error.is_empty()).then(|| error.clone());
                }
                None => self.sync.push((
                    "twelvedata".to_string(),
                    fetched_ms,
                    (!error.is_empty()).then(|| error.clone()),
                )),
            }
        }
        ui.horizontal(|ui| {
            ui.add(
                crate::widgets::field(&mut self.td_query)
                    .hint_text(tr("Ticker or company (US only)…"))
                    .desired_width(ui.available_width().min(260.0)),
            );
            if crate::widgets::secondary(ui, tr("Search (1 credit)")).clicked()
                && !busy
                && !self.td_query.trim().is_empty()
            {
                let (out, ctx, query) = (self.td.clone(), ui.ctx().clone(), self.td_query.trim().to_string());
                {
                    let mut d = out.lock().unwrap_or_else(|e| e.into_inner());
                    d.busy = true;
                    d.error.clear();
                }
                let _ = std::thread::Builder::new()
                    .name("twelvedata-search".into())
                    .spawn(move || {
                        let result = match secrets::get(keys::TWELVEDATA_KEY) {
                            Some(key) => opentern_data::twelvedata::search_us(&key, &query),
                            None => Err("Save your free Twelve Data key above first, then search.".to_string()),
                        };
                        let mut d = out.lock().unwrap_or_else(|e| e.into_inner());
                        d.busy = false;
                        match result {
                            Ok(found) => {
                                d.found = found;
                                d.fetched_ms = opentern_data::provider_now_ms();
                                d.error.clear();
                            }
                            Err(e) => {
                                d.found.clear();
                                d.error = e;
                            }
                        }
                        ctx.request_repaint();
                    });
            }
        });
        if busy {
            note(ui, t, tr("Searching Twelve Data…"));
        } else if !error.is_empty() {
            ui.label(egui::RichText::new(trm(&error)).color(t.neg).size(11.5));
        } else if fetched_ms > 0 {
            let time = format!(
                "{:02}:{:02} UTC",
                (fetched_ms / 3_600_000).rem_euclid(24),
                (fetched_ms / 60_000).rem_euclid(60)
            );
            note(
                ui,
                t,
                &trf!(
                    "Source: Twelve Data Basic · US stocks/ETFs only · internal/personal use · fetched at {time} · daily bars, not a consolidated real-time feed",
                    time = time
                ),
            );
            if found.is_empty() {
                note(ui, t, tr("No US stock or ETF found for that search."));
            }
            for f in &found {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!("TD:{}", f.ticker))
                            .font(crate::theme::medium(11.5))
                            .color(t.text),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {} · {} · {} · {}",
                            f.name,
                            if f.is_etf() { "ETF" } else { &f.kind },
                            f.exchange,
                            f.mic,
                            f.currency
                        ))
                        .color(t.text3)
                        .size(11.5),
                    );
                    if crate::widgets::secondary(ui, tr("Open daily chart")).clicked() {
                        self.pending_open = Some(f.symbol());
                    }
                });
            }
        }
    }

    /// EODHD: IBEX-ETF/Madrid shortcuts, calls used today and an
    /// explicit European symbol search with a provenance card.
    fn eod_section(&mut self, ui: &mut Ui, t: &Theme) {
        let used = opentern_data::eodhd::calls_used_today();
        note(
            ui,
            t,
            &trf!(
                "Calls used today: {used} of 20 (Free, resets at midnight GMT). IBEX 35 ETFs and Madrid names, daily:",
                used = used
            ),
        );
        ui.horizontal_wrapped(|ui| {
            for (ticker, _) in opentern_data::eodhd::SHORTCUTS {
                let label = format!("EOD:{ticker}");
                if crate::widgets::secondary(ui, &label).clicked() {
                    self.pending_open = Some(opentern_data::eodhd::shortcut_symbol(ticker));
                }
            }
        });
        let (busy, found, fetched_ms, error) = {
            let d = self.eod.lock().unwrap_or_else(|e| e.into_inner());
            (d.busy, d.found.clone(), d.fetched_ms, d.error.clone())
        };
        if fetched_ms > 0 || !error.is_empty() {
            match self.sync.iter_mut().find(|(id, _, _)| id == "eodhd") {
                Some((_, ok, err)) => {
                    if fetched_ms > 0 {
                        *ok = fetched_ms;
                    }
                    *err = (!error.is_empty()).then(|| error.clone());
                }
                None => self.sync.push((
                    "eodhd".to_string(),
                    fetched_ms,
                    (!error.is_empty()).then(|| error.clone()),
                )),
            }
        }
        ui.horizontal(|ui| {
            ui.add(
                crate::widgets::field(&mut self.eod_query)
                    .hint_text(tr("Ticker or company (Europe only)…"))
                    .desired_width(ui.available_width().min(260.0)),
            );
            if crate::widgets::secondary(ui, tr("Search (1 call)")).clicked()
                && !busy
                && !self.eod_query.trim().is_empty()
            {
                let (out, ctx, query) = (self.eod.clone(), ui.ctx().clone(), self.eod_query.trim().to_string());
                {
                    let mut d = out.lock().unwrap_or_else(|e| e.into_inner());
                    d.busy = true;
                    d.error.clear();
                }
                let _ = std::thread::Builder::new().name("eodhd-search".into()).spawn(move || {
                    let result = match secrets::get(keys::EODHD_KEY) {
                        Some(key) => opentern_data::eodhd::search_europe(&key, &query),
                        None => Err("Save your free EODHD key above first, then search.".to_string()),
                    };
                    let mut d = out.lock().unwrap_or_else(|e| e.into_inner());
                    d.busy = false;
                    match result {
                        Ok(found) => {
                            d.found = found;
                            d.fetched_ms = opentern_data::provider_now_ms();
                            d.error.clear();
                        }
                        Err(e) => {
                            d.found.clear();
                            d.error = e;
                        }
                    }
                    ctx.request_repaint();
                });
            }
        });
        if busy {
            note(ui, t, tr("Searching EODHD…"));
        } else if !error.is_empty() {
            ui.label(egui::RichText::new(trm(&error)).color(t.neg).size(11.5));
        } else if fetched_ms > 0 {
            let time = format!(
                "{:02}:{:02} UTC",
                (fetched_ms / 3_600_000).rem_euclid(24),
                (fetched_ms / 60_000).rem_euclid(60)
            );
            note(
                ui,
                t,
                &trf!(
                    "Source: EODHD Free · European stocks/ETFs only · personal use · fetched at {time} · end-of-day bars, IBEX 35 via ETFs, not the official index",
                    time = time
                ),
            );
            if found.is_empty() {
                note(ui, t, tr("No European stock or ETF found for that search."));
            }
            for f in &found {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!("EOD:{}", f.ticker))
                            .font(crate::theme::medium(11.5))
                            .color(t.text),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {} · {} · {}",
                            f.name,
                            if f.is_etf() { "ETF" } else { &f.kind },
                            f.country,
                            f.currency
                        ))
                        .color(t.text3)
                        .size(11.5),
                    );
                    if crate::widgets::secondary(ui, tr("Open daily chart")).clicked() {
                        self.pending_open = Some(f.symbol());
                    }
                });
            }
        }
    }

    /// DexScreener live pair search: no key, one request per
    /// search, pairs shown as they are now and never stored
    /// (its terms grant no archiving, and it sends no candles,
    /// so these pairs do not chart here). The catalogue state
    /// above derives from the same sync log this records.
    fn dex_section(&mut self, ui: &mut Ui, t: &Theme) {
        super::section_beta(ui, t, tr("DexScreener · live DEX pairs (no key)"));
        note(
            ui,
            t,
            tr(
                "Live only, nothing is stored: search a token, pair or address and the app asks DexScreener (300 requests/minute, no key) and shows price, liquidity and 24 h volume as they are now, in US dollars. DexScreener sends no candles or trade history, so these pairs do not chart here. Your query and IP go to DexScreener; nothing else leaves this computer.",
            ),
        );
        let (busy, pairs, fetched_ms, error) = {
            let d = self.dex.lock().unwrap_or_else(|e| e.into_inner());
            (d.busy, d.pairs.clone(), d.fetched_ms, d.error.clone())
        };
        // Keep the catalogue's state honest within this form too.
        if fetched_ms > 0 || !error.is_empty() {
            let entry = (fetched_ms, (!error.is_empty()).then(|| error.clone()));
            match self.sync.iter_mut().find(|(id, _, _)| id == "dexscreener") {
                Some((_, ok, err)) => {
                    if fetched_ms > 0 {
                        *ok = fetched_ms;
                    }
                    *err = entry.1;
                }
                None => self.sync.push(("dexscreener".to_string(), entry.0, entry.1)),
            }
        }
        ui.horizontal(|ui| {
            ui.add(
                crate::widgets::field(&mut self.dex_query)
                    .hint_text(tr("Token, pair or address…"))
                    .desired_width(ui.available_width().min(260.0)),
            );
            if crate::widgets::secondary(ui, tr("Search")).clicked() && !busy && !self.dex_query.trim().is_empty() {
                let (out, ctx, query) = (self.dex.clone(), ui.ctx().clone(), self.dex_query.trim().to_string());
                {
                    let mut d = out.lock().unwrap_or_else(|e| e.into_inner());
                    d.busy = true;
                    d.error.clear();
                }
                let _ = std::thread::Builder::new()
                    .name("dexscreener-search".into())
                    .spawn(move || {
                        let found = opentern_data::defi::search_dex_pairs(&query);
                        if let Ok(mut h) = opentern_data::history::History::open() {
                            match &found {
                                Ok(_) => h.record_sync("dexscreener", true, None),
                                Err(e) => h.record_sync("dexscreener", false, Some(&e.to_string())),
                            }
                        }
                        let mut d = out.lock().unwrap_or_else(|e| e.into_inner());
                        d.busy = false;
                        match found {
                            Ok((pairs, at)) => {
                                d.pairs = pairs;
                                d.fetched_ms = at;
                                d.error.clear();
                            }
                            Err(e) => {
                                d.pairs.clear();
                                d.error = e.to_string();
                            }
                        }
                        ctx.request_repaint();
                    });
            }
        });
        if busy {
            note(ui, t, tr("Searching DexScreener…"));
        } else if !error.is_empty() {
            ui.label(egui::RichText::new(trm(&error)).color(t.neg).size(11.5));
        } else if fetched_ms > 0 {
            let time = format!(
                "{:02}:{:02} UTC",
                (fetched_ms / 3_600_000).rem_euclid(24),
                (fetched_ms / 60_000).rem_euclid(60)
            );
            note(
                ui,
                t,
                &trf!(
                    "Source: DexScreener · live snapshot fetched at {time} · not stored",
                    time = time
                ),
            );
            if pairs.is_empty() {
                note(ui, t, tr("No pairs found for that search."));
            }
            for p in &pairs {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{}/{}", p.base_symbol, p.quote_symbol))
                            .font(crate::theme::medium(11.5))
                            .color(t.text),
                    );
                    ui.label(
                        egui::RichText::new(format!("{} · {}", p.chain_id, p.dex_id))
                            .color(t.text3)
                            .size(11.5),
                    );
                    if !p.url.is_empty() {
                        ui.hyperlink_to(tr("Open in DexScreener"), &p.url);
                    }
                });
                let mut parts: Vec<String> = Vec::new();
                if let Some(v) = p.price_usd {
                    parts.push(format!("{} {}", tr("Price"), fmt_usd(v)));
                }
                if let Some(v) = p.liquidity_usd {
                    parts.push(format!("{} {}", tr("Liquidity"), fmt_usd(v)));
                }
                if let Some(v) = p.volume_h24_usd {
                    parts.push(format!("{} 24 h {}", tr("Volume"), fmt_usd(v)));
                }
                if let Some(v) = p.price_change_h24_pct {
                    parts.push(format!("24 h {v:+.2}%"));
                }
                if let Some(v) = p.market_cap_usd {
                    parts.push(format!("{} {}", tr("Market cap"), fmt_usd(v)));
                }
                if !parts.is_empty() {
                    note(ui, t, &parts.join(" · "));
                }
            }
        }
    }

    /// Blockworks: links to its dashboards in the system
    /// browser (the owner's free account, read on its own
    /// site) and the manual `BW:` record. Nothing is scraped,
    /// downloaded or stored from Blockworks: its terms licence
    /// data for internal business use with deletion on
    /// termination, and the free account has no CSV or data
    /// API. Values the owner transcribes or imports from
    /// their own CSV stay local, personal only, never exported.
    fn blockworks_section(&mut self, ui: &mut Ui, t: &Theme, app: &mut App) {
        super::section_beta(ui, t, tr("Blockworks · dashboards and manual record"));
        note(
            ui,
            t,
            tr(
                "Blockworks Intel is read on its own site with your free account: these links open in your browser, and nothing is downloaded or stored from Blockworks (its terms allow internal business use only, with no free data API). The equivalent series here come from DeFiLlama (LLAMA:FEE_…, LLAMA:REV_…, LLAMA:STABLE_…). Values you transcribe yourself, or import from your own CSV, can be recorded as BW: series below: local only, never exported, and Blockworks values keep Source: Blockworks.",
            ),
        );
        ui.horizontal_wrapped(|ui| {
            for (label, url) in opentern_data::defi::parse_blockworks_links(&self.bw_links) {
                if crate::widgets::secondary(ui, &label).clicked() {
                    crate::app::open_url(&url);
                }
            }
        });
        note(
            ui,
            t,
            tr("Dashboard links, one per line as Label | URL (Blockworks URLs only):"),
        );
        ui.add(
            crate::widgets::area(&mut self.bw_links)
                .desired_rows(4)
                .desired_width(ui.available_width()),
        );
        if crate::widgets::secondary(ui, tr("Save links")).clicked() {
            match app.store.set_value("blockworks_links", self.bw_links.trim()) {
                Ok(()) => self.bw_msg = tr("Links saved.").to_string(),
                Err(e) => self.bw_msg = format!("{}: {e}", tr("Couldn't save")),
            }
        }
        note(
            ui,
            t,
            tr(
                "Manual record: paste CSV lines as BW:SERIES,YYYY-MM-DD,value,note and import. Duplicate series and date keep the last line.",
            ),
        );
        ui.add(
            crate::widgets::area(&mut self.bw_csv)
                .hint_text("BW:ETF_BTC_FLOW,2026-12-28,123456789,Source: Blockworks")
                .desired_rows(4)
                .desired_width(ui.available_width()),
        );
        let (rows, bad) = opentern_data::defi::parse_manual_csv(&self.bw_csv);
        if !self.bw_csv.trim().is_empty() {
            note(
                ui,
                t,
                &trf!("{rows} rows ready, {bad} bad lines", rows = rows.len(), bad = bad.len()),
            );
        }
        if crate::widgets::secondary(ui, tr("Import manual rows")).clicked() && !rows.is_empty() {
            let result = opentern_data::history::History::open().and_then(|mut h| h.store_manual(&rows));
            self.bw_msg = match result {
                Ok(n) => trf!("Imported {n} manual rows. Search BW: to chart them.", n = n),
                Err(e) => format!("{}: {e}", tr("Couldn't import")),
            };
        }
        if !self.bw_msg.is_empty() {
            note(ui, t, &self.bw_msg.clone());
        }
    }

    /// The source catalogue: every connectable source, grouped by
    /// block, with its state on this computer derived from saved
    /// keys, the last check and the last sync — never a manual mark.
    fn catalogue(&mut self, ui: &mut Ui, t: &Theme, app: &App) {
        use opentern_data::sources::{Block, Category, CostClass, State};
        super::section_beta(ui, t, tr("Data sources"));
        note(
            ui,
            t,
            tr(
                "Where the app's data comes from. Green means connected or ready to use; the date is its last download.",
            ),
        );
        self.source_check
            .show(ui, t, app.key_checks(), || app.provider_settings());
        ui.horizontal_wrapped(|ui| {
            crate::widgets::segmented(
                ui,
                t,
                &mut self.cat_filter,
                &[
                    (None, tr("All categories")),
                    (Some(Category::Macro), tr(Category::Macro.label())),
                    (Some(Category::TradFi), tr(Category::TradFi.label())),
                    (Some(Category::Crypto), tr(Category::Crypto.label())),
                ],
            );
            crate::widgets::segmented(
                ui,
                t,
                &mut self.cost_filter,
                &[
                    (None, tr("Any cost")),
                    (Some(CostClass::Free), tr(CostClass::Free.label())),
                    (Some(CostClass::PaidWithFree), tr(CostClass::PaidWithFree.label())),
                    (Some(CostClass::Paid), tr(CostClass::Paid.label())),
                ],
            );
        });
        ui.add(
            crate::widgets::field(&mut self.search)
                .hint_text(tr("Search sources…"))
                .desired_width(ui.available_width().min(260.0)),
        );
        let mut visible = opentern_data::sources::filtered(self.cat_filter, self.cost_filter, "");
        visible.retain(|s| {
            let shown = [s.gives, s.cost, s.limits, s.licence].map(tr).join(" ");
            s.matches_as(&self.search, &shown)
        });
        note(
            ui,
            t,
            &trf!(
                "{shown} of {total} sources",
                shown = visible.len(),
                total = opentern_data::sources::CATALOG.len()
            ),
        );
        if visible.is_empty() {
            note(ui, t, tr("No source matches those filters."));
        }
        let checks = self.checks.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let keyed_of = |id: &str| match id {
            "alpaca" => Some(Keyed::Alpaca),
            "oanda" => Some(Keyed::Oanda),
            "upstox" => Some(Keyed::Upstox),
            "ibkr" => Some(Keyed::Ibkr),
            "fred" | "fred-calendar" => Some(Keyed::Fred),
            "coingecko" => Some(Keyed::CoinGecko),
            "twelvedata" => Some(Keyed::TwelveData),
            _ => None,
        };
        let has_key = |id: &str| match id {
            "alpaca" => self.have[0] && self.have[1],
            "oanda" => self.have[2],
            "upstox" => self.have[3],
            "fred" | "fred-calendar" => self.have[4],
            "coingecko" => self.have[5],
            "twelvedata" => self.have[6],
            "bgeometrics" => self.have[7],
            "eodhd" => self.have[8],
            "eia" => self.have[9],
            "cryptoquant" => self.have[10],
            "ibkr" => self.ibkr_on,
            _ => false,
        };
        for block in [
            Block::Crypto,
            Block::StocksForex,
            Block::MacroUs,
            Block::Europe,
            Block::Fundamentals,
            Block::Calendar,
            Block::Breadth,
        ] {
            let rows: Vec<_> = visible.iter().copied().filter(|s| s.block == block).collect();
            if rows.is_empty() {
                continue;
            }
            ui.label(
                egui::RichText::new(tr(block.label()))
                    .font(crate::theme::medium(12.0))
                    .color(t.text2),
            );
            for s in rows {
                let check = keyed_of(s.id).and_then(|k| {
                    checks.iter().find(|(c, _)| *c == k).map(|(_, p)| match p {
                        None => Ok(()),
                        Some(_) => Err(String::new()),
                    })
                });
                let (ok_ms, sync_err) = self
                    .sync
                    .iter()
                    .find(|(id, _, _)| id == s.id)
                    .map(|(_, ok, err)| (*ok, err.clone()))
                    .unwrap_or((0, None));
                let state = opentern_data::sources::state(s, has_key(s.id), check, ok_ms, sync_err.as_deref());
                let (mark, colour) = match &state {
                    State::Connected { last_ok_ms } if *last_ok_ms > 0 => (
                        trf!(
                            "Connected · last sync {date}",
                            date = opentern_data::history::today_utc(*last_ok_ms)
                        ),
                        t.pos,
                    ),
                    State::Connected { .. } => (tr("Connected").to_string(), t.pos),
                    State::ReadyNoKey if ok_ms > 0 => (
                        trf!(
                            "Ready, no key · last sync {date}",
                            date = opentern_data::history::today_utc(ok_ms)
                        ),
                        t.pos,
                    ),
                    State::ReadyNoKey => (tr("Ready, no key needed").to_string(), t.pos),
                    State::NoKey => (tr("No key saved").to_string(), t.text3),
                    State::KeySaved => (tr("Key saved · first sync pending").to_string(), t.warn),
                    State::Error { .. } => (tr("Error at last check/sync").to_string(), t.neg),
                    State::NotImplemented { key_saved: true } => {
                        (tr("Key saved · not available yet").to_string(), t.warn)
                    }
                    State::NotImplemented { key_saved: false } => (tr("Not available yet").to_string(), t.text3),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(s.name)
                            .font(crate::theme::medium(11.5))
                            .color(t.text),
                    );
                    ui.label(egui::RichText::new(mark).color(colour).size(11.5));
                });
                ui.label(egui::RichText::new(tr(s.gives)).color(t.text2).size(12.5));
                note(
                    ui,
                    t,
                    &format!("{} · {} · {}", tr(s.cost), tr(s.timing.label()), tr(s.limits)),
                );
                note(ui, t, &format!("{}: {}", tr("Licence"), tr(s.licence)));
                ui.add_space(6.0);
            }
        }
        ui.add_space(6.0);
    }

    fn save(&mut self, app: &mut App) -> Result<(), String> {
        let put = |k: &str, v: &str| secrets::set(k, v.trim()).map_err(|e| msg!("Couldn't save to your keychain: {e}"));
        if !self.alpaca_key.trim().is_empty() {
            put(keys::ALPACA_KEY, &self.alpaca_key)?;
        }
        if !self.alpaca_secret.trim().is_empty() {
            put(keys::ALPACA_SECRET, &self.alpaca_secret)?;
        }
        if !self.oanda_token.trim().is_empty() {
            put(keys::OANDA_TOKEN, &self.oanda_token)?;
        }
        if !self.upstox_token.trim().is_empty() {
            put(keys::UPSTOX_TOKEN, &self.upstox_token)?;
        }
        if !self.fred_key.trim().is_empty() {
            put(keys::FRED_KEY, &self.fred_key)?;
        }
        if !self.coingecko_key.trim().is_empty() {
            put(keys::COINGECKO_KEY, &self.coingecko_key)?;
        }
        if !self.twelvedata_key.trim().is_empty() {
            put(keys::TWELVEDATA_KEY, &self.twelvedata_key)?;
        }
        if !self.bgeometrics_key.trim().is_empty() {
            put(keys::BGEOMETRICS_KEY, &self.bgeometrics_key)?;
        }
        if !self.eodhd_key.trim().is_empty() {
            put(keys::EODHD_KEY, &self.eodhd_key)?;
        }
        if !self.eia_key.trim().is_empty() {
            put(keys::EIA_KEY, &self.eia_key)?;
        }
        if !self.cryptoquant_key.trim().is_empty() {
            put(keys::CRYPTOQUANT_KEY, &self.cryptoquant_key)?;
        }
        let url = if self.ibkr_on { self.ibkr_url.trim() } else { "" };
        if self.ibkr_on && !url.starts_with("http") {
            return Err(nt!("The gateway URL should look like https://localhost:5000").into());
        }
        let flag = |b: bool| if b { "1" } else { "0" };
        for (k, v) in [
            (ALPACA_SIP, flag(self.alpaca_sip)),
            (OANDA_ACCOUNT, self.oanda_account.trim()),
            (OANDA_LIVE, flag(self.oanda_live)),
            (IBKR_URL, url),
        ] {
            app.store.set_value(k, v).map_err(|e| msg!("Couldn't save: {e}"))?;
        }
        // New keys take effect at once: hand them over and reopen the chart.
        app.send_credentials();
        let c = load_credentials(&app.provider_settings());
        app.hub.send(opentern_data::Request::Credentials(c));
        app.open_chart_data();
        if app.key_checks() {
            self.check_due = Some(app.provider_settings());
        }
        Ok(())
    }
}
