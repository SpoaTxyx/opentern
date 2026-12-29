//! Mobile notifications: how a fired alert reaches the phone. The
//! channel is swappable — ntfy first, Telegram or a companion app can
//! join later without touching the alert engine — and the message is
//! kept minimal on purpose: a title, one short body, a priority and a
//! category tag. Never balances, addresses, keys or position size.
//!
//! ntfy (docs.ntfy.sh, checked 2026-12-22): publishing is a POST to
//! `https://ntfy.sh/<topic>` with `Title`/`Priority`/`Tags` headers.
//! Without an account the topic name is the only password — anyone who
//! knows it can read and publish — so ours is long and random, made on
//! this computer and kept in the OS keychain. The free public server
//! allows 250 messages a day per IP and caches each for 12 hours;
//! ntfy.sh sees the title and body, and with the Google Play app they
//! can also pass through Firebase Cloud Messaging. There is no
//! end-to-end encryption and no delivery guarantee, which is why the
//! message stays minimal and the desktop alert stays the record.

use crate::i18n::nt;
use opentern_engine::alerts::Priority;

/// The topic, in the OS keychain (it is a password, not a setting).
pub const NTFY_TOPIC: &str = "ntfy-topic";
/// Settings keys: mobile on/off, and the last delivery's outcome.
pub const MOBILE_ENABLED: &str = "mobile_notifications";
pub const MOBILE_LAST: &str = "mobile_last_delivery";

/// One notice for the phone, as the alert engine hands it over.
#[derive(Clone, Debug, PartialEq)]
pub struct MobileMessage {
    pub title: String,
    pub body: String,
    pub priority: Priority,
    /// The kind of data ("Macro", "Crypto", "Stocks"…), shown as a tag.
    pub category: String,
}

/// How a notice reaches the phone. One channel today; the alert engine
/// and the watcher-to-come only ever build a [`MobileMessage`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobileChannel {
    Ntfy,
}

/// Sends one notice through the configured channel. Errors are short
/// and never hold the topic.
pub fn send(channel: MobileChannel, m: &MobileMessage) -> Result<(), String> {
    let MobileChannel::Ntfy = channel;
    let topic = opentern_core::secrets::get(NTFY_TOPIC)
        .filter(|t| valid_topic(t))
        .ok_or_else(|| nt!("Not set up").to_string())?;
    send_ntfy(&topic, m)
}

/// Whether mobile notifications are switched on and set up.
pub fn ready(store: &opentern_core::Store) -> bool {
    enabled(store) && opentern_core::secrets::get(NTFY_TOPIC).is_some_and(|t| valid_topic(&t))
}

pub fn enabled(store: &opentern_core::Store) -> bool {
    store.value(MOBILE_ENABLED).as_deref() == Some("1")
}

/// A topic ntfy accepts: `[-_A-Za-z0-9]`, at most 64 characters. Ours
/// are far longer than a guessable name (see [`new_topic`]).
pub fn valid_topic(topic: &str) -> bool {
    !topic.is_empty() && topic.len() <= 64 && topic.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A fresh topic: 40 random characters from the operating system,
/// prefixed so it reads as this app's in the phone's subscription list.
/// Made here, shown once in Settings for subscribing, kept in the
/// keychain; regenerating it cuts the old one off.
pub fn new_topic() -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut bytes = [0u8; 40];
    // The OS random source; if it ever failed, the time still separates
    // topics, and Settings shows the result for the person to judge.
    if getrandom::fill(&mut bytes).is_err() {
        let seed = crate::alerts::now_ms() as u64;
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (seed >> (i % 8 * 8)) as u8 ^ (i as u8).wrapping_mul(167);
        }
    }
    let tail: String = bytes
        .iter()
        .map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char)
        .collect();
    format!("opendesk-{tail}")
}

/// ntfy's priority scale (1 min … 5 max). Low still shows in the shade;
/// urgent pops over other apps with a long vibration.
fn ntfy_priority(p: Priority) -> &'static str {
    match p {
        Priority::Low => "2",
        Priority::Normal => "3",
        Priority::High => "4",
        Priority::Urgent => "5",
    }
}

/// The tags line: an emoji short code by priority (ntfy draws it before
/// the title), then the category as a plain tag under the notice.
fn ntfy_tags(m: &MobileMessage) -> String {
    let icon = match m.priority {
        Priority::Urgent => "rotating_light",
        Priority::High => "warning",
        Priority::Normal => "chart_with_upwards_trend",
        Priority::Low => "information_source",
    };
    let category: String = m
        .category
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if category.is_empty() {
        icon.to_string()
    } else {
        format!("{icon},{category}")
    }
}

/// The title as ntfy takes it: one line, well under its 1 KB cap.
fn ntfy_title(m: &MobileMessage) -> String {
    let one_line: String = m.title.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    one_line.chars().take(120).collect()
}

/// The body as ntfy takes it: expandable on the phone, capped far
/// under the 4 KB message limit so it never turns into an attachment.
fn ntfy_body(m: &MobileMessage) -> String {
    m.body.chars().take(500).collect()
}

fn send_ntfy(topic: &str, m: &MobileMessage) -> Result<(), String> {
    let url = format!("https://ntfy.sh/{topic}");
    let r = opentern_core::net::agent()
        .post(&url)
        .header("Title", &ntfy_title(m))
        .header("Priority", ntfy_priority(m.priority))
        .header("Tags", &ntfy_tags(m))
        .send(&ntfy_body(m));
    match r {
        Ok(_) => Ok(()),
        Err(e) => {
            // Never log the URL: it holds the topic, which is the password.
            crate::diag::crumb(format!(
                "mobile notification failed: {}",
                e.to_string().replace(topic, "…")
            ));
            Err(crate::alerts::http_reason(&e))
        }
    }
}

/// The category a fired alert belongs to, for the phone's tag: by its
/// series' source, else by its symbol's exchange.
pub fn category(a: &opentern_engine::alerts::Alert) -> &'static str {
    if a.condition.on_event() {
        return "Macro";
    }
    if let Some(series) = a.condition.series_id() {
        return match series.split(':').next().unwrap_or("") {
            "FRED" | "ECB" | "ESTAT" => "Macro",
            "CM" | "BGEO" | "LLAMA" | "BW" => "Crypto",
            _ => "Series",
        };
    }
    match a.symbol.split(':').next().unwrap_or("") {
        "BINANCE" | "COINBASE" | "KRAKEN" | "BYBIT" | "OKX" | "BITFINEX" | "GEMINI" | "HYPERLIQUID" => "Crypto",
        _ => "Stocks",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(priority: Priority) -> MobileMessage {
        MobileMessage {
            title: "BTCUSDT — Price crossing up 100000".into(),
            body: "BTCUSDT crossed 100000 on Binance.".into(),
            priority,
            category: "Crypto".into(),
        }
    }

    #[test]
    fn topics_are_long_random_and_valid() {
        let a = new_topic();
        let b = new_topic();
        assert!(valid_topic(&a) && a.len() >= 40, "{a}");
        assert_ne!(a, b);
        assert!(!valid_topic(""));
        assert!(!valid_topic("has spaces"));
        assert!(!valid_topic(&"x".repeat(65)));
    }

    #[test]
    fn the_message_is_formatted_for_the_phone() {
        assert_eq!(ntfy_priority(Priority::Low), "2");
        assert_eq!(ntfy_priority(Priority::Normal), "3");
        assert_eq!(ntfy_priority(Priority::High), "4");
        assert_eq!(ntfy_priority(Priority::Urgent), "5");
        assert_eq!(ntfy_tags(&message(Priority::Urgent)), "rotating_light,Crypto");
        assert_eq!(ntfy_tags(&message(Priority::Normal)), "chart_with_upwards_trend,Crypto");
        let mut m = message(Priority::Normal);
        m.title = "line one\nline two".into();
        assert_eq!(ntfy_title(&m), "line one line two");
        m.body = "x".repeat(2000);
        assert_eq!(ntfy_body(&m).chars().count(), 500);
    }

    #[test]
    fn categories_follow_the_data() {
        use opentern_engine::alerts::{Alert, Condition, Coverage, Op};
        let mut a = Alert {
            symbol: "BINANCE:BTCUSDT".into(),
            ..Alert::default()
        };
        assert_eq!(category(&a), "Crypto");
        a.symbol = "NASDAQ:AAPL".into();
        assert_eq!(category(&a), "Stocks");
        a.condition = Condition::Series {
            series: "ECB:DFR".into(),
            label: "ECB deposit facility rate".into(),
            op: Op::Crossing,
            value: 2.0,
            coverage: Coverage::WatcherReady,
        };
        assert_eq!(category(&a), "Macro");
    }
}
