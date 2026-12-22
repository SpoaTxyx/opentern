//! Binance BTCUSDT 15-minute history: deep history from the
//! Binance Vision monthly archive (`data.binance.vision`, ZIP/CSV
//! with a SHA-256 checksum file) and the recent tail from the
//! public klines API on the market-data-only host
//! (`data-api.binance.vision`, 1,000 klines per request, weight 2
//! of 6,000/minute per IP). No key, no account, no trading.
//!
//! Quoted in USDT and labelled USDT everywhere — never USD, never
//! converted, never mixed with the Coinbase BTC-USD series.
//! Terms: Binance Vision Dataset Terms v1.1 (2026-12-21),
//! CC BY-NC-SA 4.0 plus express personal-trading permission;
//! downloading/caching for personal local use is permitted,
//! commercial use and redistribution are not. The series is
//! registered `personal_only`, `export_allowed = 0`, with
//! attribution to Binance Vision (see `crypto15`).

use crate::crypto15::{BAR_MS, Bar15, Fetched};
use crate::provider::{self, Error, Result};
use sha2::{Digest, Sha256};
use std::io::Read;

const ARCHIVE: &str = "https://data.binance.vision/data/spot/monthly/klines/BTCUSDT/15m";
const API: &str = "https://data-api.binance.vision/api/v3/klines";

/// Days from civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn month_start_ms(y: i64, m: i64) -> i64 {
    days_from_civil(y, m, 1) * 86_400_000
}

/// (year, month) of a timestamp, UTC.
fn year_month(ms: i64) -> (i64, i64) {
    let date = crate::history::today_utc(ms);
    let y: i64 = date[..4].parse().unwrap_or(1970);
    let m: i64 = date[5..7].parse().unwrap_or(1);
    (y, m)
}

fn next_month(y: i64, m: i64) -> (i64, i64) {
    if m == 12 { (y + 1, 1) } else { (y, m + 1) }
}

/// Archive timestamps: milliseconds before 2025, microseconds
/// from 2025-01-01. Normalise by magnitude, never assume.
fn norm_ts(raw: i64) -> Option<i64> {
    match raw {
        t if t >= 100_000_000_000_000 => Some(t / 1000), // microseconds
        t if t >= 100_000_000_000 => Some(t),            // milliseconds
        t if t >= 100_000_000 => Some(t * 1000),         // seconds
        _ => None,
    }
}

/// One archive CSV (no header; a header line is skipped if one
/// ever appears) → bars. Columns follow the klines API:
/// open time, open, high, low, close, volume, close time, quote
/// volume, trades, …
pub(crate) fn parse_csv(text: &str) -> Vec<Bar15> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(',').collect();
            if f.len() < 9 {
                return None;
            }
            Some(Bar15 {
                start_ms: norm_ts(f[0].trim().parse().ok()?)?,
                open: f[1].trim().parse().ok()?,
                high: f[2].trim().parse().ok()?,
                low: f[3].trim().parse().ok()?,
                close: f[4].trim().parse().ok()?,
                volume: f[5].trim().parse().ok()?,
                quote_volume: f[7].trim().parse().ok(),
                trades: f[8].trim().parse().ok(),
            })
        })
        .collect()
}

/// The CSV inside an archive ZIP (its single entry).
pub(crate) fn unzip_csv(bytes: &[u8]) -> Result<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| Error::Bad(format!("Binance Vision archive: {e}")))?;
    if zip.len() != 1 {
        return Err(Error::Bad(format!(
            "Binance Vision archive: {} entries, expected 1",
            zip.len()
        )));
    }
    let mut entry = zip
        .by_index(0)
        .map_err(|e| Error::Bad(format!("Binance Vision archive: {e}")))?;
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|e| Error::Bad(format!("Binance Vision archive: {e}")))?;
    Ok(text)
}

/// Whether `bytes` match the `.CHECKSUM` file's SHA-256.
pub(crate) fn checksum_ok(bytes: &[u8], checksum_file: &str) -> bool {
    let Some(expected) = checksum_file.split_whitespace().next() else {
        return false;
    };
    let digest = Sha256::digest(bytes);
    let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    actual.eq_ignore_ascii_case(expected)
}

/// Klines API rows → bars (same column order as the archive).
pub(crate) fn parse_klines(v: &serde_json::Value) -> Result<Vec<Bar15>> {
    let rows = v
        .as_array()
        .ok_or_else(|| Error::Bad(format!("Binance: {}", v["msg"].as_str().unwrap_or("unexpected reply"))))?;
    Ok(rows
        .iter()
        .filter_map(|r| {
            Some(Bar15 {
                start_ms: norm_ts(r.get(0)?.as_i64()?)?,
                open: provider::num(r.get(1)?)?,
                high: provider::num(r.get(2)?)?,
                low: provider::num(r.get(3)?)?,
                close: provider::num(r.get(4)?)?,
                volume: provider::num(r.get(5)?)?,
                quote_volume: r.get(7).and_then(provider::num),
                trades: r.get(8).and_then(|t| t.as_i64()),
            })
        })
        .collect())
}

/// The fetch closure for the sync engine: archive months for
/// ranges that end before the current month, API pages for the
/// recent tail. Requests are spaced to at most 2/second.
pub fn fetch() -> impl FnMut(i64, i64) -> Result<Fetched> {
    let agent = provider::Shared;
    let mut first = true;
    let mut pace = move || {
        if !first {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        first = false;
    };
    move |start: i64, end: i64| {
        let now = provider::now_ms();
        let (cy, cm) = year_month(now);
        if end <= month_start_ms(cy, cm) {
            // Archive: whole months overlapping [start, end). The
            // covered range starts at the first month's start, so
            // the checkpoint jumps a month at a time.
            let (mut y, mut m) = year_month(start);
            let covered_start = month_start_ms(y, m);
            let mut bars = Vec::new();
            while month_start_ms(y, m) < end {
                let name = format!("BTCUSDT-15m-{y:04}-{m:02}.zip");
                pace();
                let zip_bytes = provider::get_bytes(&agent, &format!("{ARCHIVE}/{name}"))?;
                if let Some(zip_bytes) = zip_bytes {
                    pace();
                    let checksum = provider::get_bytes(&agent, &format!("{ARCHIVE}/{name}.CHECKSUM"))?;
                    let checksum = checksum
                        .map(|b| String::from_utf8_lossy(&b).into_owned())
                        .unwrap_or_default();
                    if !checksum_ok(&zip_bytes, &checksum) {
                        return Err(Error::Bad(format!(
                            "Binance Vision archive {name}: checksum mismatch, not stored"
                        )));
                    }
                    bars.extend(parse_csv(&unzip_csv(&zip_bytes)?));
                }
                // A missing month file (404) is a month before the
                // listing or not yet published: no bars, and the
                // engine's empty-streak logic decides the start.
                (y, m) = next_month(y, m);
            }
            bars.retain(|b| b.start_ms < end);
            Ok(Fetched {
                bars,
                covered_start_ms: covered_start,
            })
        } else {
            // Recent tail by API, paging 1,000 klines at a time.
            let mut bars = Vec::new();
            let mut from = start;
            while from < end {
                pace();
                let url = format!(
                    "{API}?symbol=BTCUSDT&interval=15m&startTime={from}&endTime={}&limit=1000",
                    end - 1
                );
                let page = parse_klines(&provider::get_json(&agent, &url)?)?;
                let n = page.len();
                if let Some(last) = page.last() {
                    from = last.start_ms + BAR_MS;
                }
                bars.extend(page.into_iter().filter(|b| b.start_ms < end));
                if n < 1000 {
                    break;
                }
            }
            Ok(Fetched {
                bars,
                covered_start_ms: start,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_millis_and_micros_and_header() {
        let csv = "open_time,open,high,low,close,volume,close_time,quote_volume,count\n\
                   1735689600000,100,110,90,105,2.5,1735690499999,262.5,42\n\
                   1735689600000000,100,110,90,105,2.5,1735690499999999,262.5,42\n";
        let bars = parse_csv(csv);
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0].start_ms, 1_735_689_600_000);
        assert_eq!(bars[1].start_ms, bars[0].start_ms);
        assert_eq!(bars[0].quote_volume, Some(262.5));
        assert_eq!(bars[0].trades, Some(42));
    }

    #[test]
    fn zip_and_checksum_round_trip() {
        let mut buf = Vec::new();
        {
            let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            w.start_file(
                "BTCUSDT-15m-2025-01.csv",
                zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            use std::io::Write;
            w.write_all(b"1735689600000000,100,110,90,105,2.5,0,262.5,42\n")
                .unwrap();
            w.finish().unwrap();
        }
        let text = unzip_csv(&buf).unwrap();
        assert_eq!(parse_csv(&text).len(), 1);
        let digest = Sha256::digest(&buf);
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert!(checksum_ok(&buf, &format!("{hex}  BTCUSDT-15m-2025-01.zip")));
        assert!(!checksum_ok(&buf, "00  BTCUSDT-15m-2025-01.zip"));
    }

    #[test]
    fn klines_rows_and_month_bounds() {
        let v = serde_json::json!([[
            1735689600000i64,
            "100",
            "110",
            "90",
            "105",
            "2.5",
            1735690499999i64,
            "262.5",
            42,
            "1",
            "100",
            "0"
        ]]);
        let bars = parse_klines(&v).unwrap();
        assert_eq!(bars[0].close, 105.0);
        assert_eq!(bars[0].trades, Some(42));
        assert_eq!(month_start_ms(2025, 1), 1_735_689_600_000);
        assert_eq!(year_month(1_735_689_600_000), (2025, 1));
        assert_eq!(next_month(2025, 12), (2026, 1));
    }
}
