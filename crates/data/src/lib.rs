//! Market data for Opentern. The UI talks to a [`Hub`]; providers fetch
//! history and stream live bars; a local cache keeps what's been
//! downloaded; the resampler builds any interval from a shorter one.

pub mod alpaca;
pub mod binance;
pub mod binance_vision;
pub mod bis;
pub mod bitfinex;
pub mod board;
pub mod book;
pub mod builder;
pub mod bybit;
pub mod cache;
pub mod check;
pub mod coinbase;
pub mod company;
pub mod cot;
pub mod creds;
pub mod crypto15;
pub mod cryptoquant;
pub mod curves;
pub mod defi;
pub mod demo;
pub mod deribit;
pub mod derived15;
pub mod earnings;
pub mod eia;
pub mod eodhd;
pub mod europe;
pub mod expr;
pub mod feeds;
pub mod fiscaldata;
pub mod fred;
pub mod fundamentals;
#[cfg(test)]
mod fuzz;
pub mod gemini;
pub mod history;
pub mod hub;
pub mod hyperliquid;
pub mod ibkr;
pub mod imf;
pub mod kraken;
mod limits;
mod lists;
pub mod nyfed;
pub mod oanda;
pub mod official_news;
pub mod oi;
pub mod okx;
pub mod onchain;
pub mod overview;
mod pricefeed;
pub mod probe;
pub mod provider;
pub mod registry;
pub mod resample;
pub mod sec;
pub mod sources;
pub mod transform;
pub mod treasury;
pub mod twelvedata;
pub mod upstox;
pub mod yahoo;

pub use creds::Credentials;
pub use hub::{Event, Hub, Request, Status, Waker};
pub use provider::now_ms as provider_now_ms;
