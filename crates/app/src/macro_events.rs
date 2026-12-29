//! Scheduled macro events in the app: where an event alert's
//! occurrences come from, and how its notice reads.
//!
//! Two shapes, kept honest. Decisions and the big US releases have
//! an exact, officially published time, embedded in
//! `opentern_engine::events` with provenance. The FRED release
//! calendar publishes a date and no hour, so its occurrences are
//! date-only: the notice says so and never invents a time. FRED
//! dates are read from the local database the app already keeps
//! (the key stays on this computer); if a release is rescheduled,
//! the new date is a new occurrence and the old one simply stops
//! being offered here — while the computer is off, the external
//! watcher can only use the dates last synced to it.

use crate::i18n::{date as fmt_date, tr, trf};
use opentern_engine::alerts::Condition;
use opentern_engine::events::{self, Occurrence};

/// The FRED calendar's event identity prefix (`FRED:<release name>`).
pub const FRED_PREFIX: &str = "FRED:";

pub fn is_fred(event: &str) -> bool {
    event.starts_with(FRED_PREFIX)
}

/// Occurrences for one event kind: the embedded official schedule,
/// or the FRED release calendar's dates for that release from the
/// local database. Empty when the kind is unknown or FRED has not
/// downloaded its calendar yet.
pub fn occurrences(event: &str) -> Vec<Occurrence> {
    if let Some(kind) = events::kind(event) {
        return events::occurrences(kind);
    }
    let Some(name) = event.strip_prefix(FRED_PREFIX) else {
        return Vec::new();
    };
    let Ok(history) = opentern_data::history::History::open() else {
        return Vec::new();
    };
    fred_occurrences(&history, name, crate::alerts::now_ms())
}

/// Date-only occurrences for one FRED release, from the stored
/// calendar. A little history is kept (yesterday on) so a notice
/// whose computer was off can still arrive late within its grace.
fn fred_occurrences(history: &opentern_data::history::History, name: &str, now: i64) -> Vec<Occurrence> {
    let from = opentern_data::history::today_utc(now - 2 * 86_400_000);
    let tz = system_tz_name();
    history
        .upcoming_releases(&from, 500)
        .into_iter()
        .filter(|r| r.name == name)
        .filter_map(|r| {
            Some(Occurrence {
                id: format!("{FRED_PREFIX}{name}@{}", r.date),
                at_ms: events::local_ms(&r.date, 0, 0, &tz)?,
                date_only: true,
            })
        })
        .collect()
}

/// The user's timezone name for showing and syncing (`Europe/Madrid`
/// for Dani), falling back to UTC when the system does not name one.
pub fn system_tz_name() -> String {
    jiff::tz::TimeZone::system().iana_name().unwrap_or("UTC").to_string()
}

/// An occurrence in the user's timezone, as people read it. A
/// date-only occurrence shows its date and says there is no hour.
pub fn when_text(o: &Occurrence) -> String {
    let Ok(ts) = jiff::Timestamp::from_millisecond(o.at_ms) else {
        return String::new();
    };
    let zoned = ts.to_zoned(jiff::tz::TimeZone::system());
    if o.date_only {
        trf!("{} · date only, no hour given", fmt_date(&zoned, "%a %-d %b %Y"))
    } else {
        trf!("{} {}", fmt_date(&zoned, "%a %-d %b %Y"), fmt_date(&zoned, "%H:%M"))
    }
}

/// The notice body for an occurrence firing now: how far away the
/// event is (or how long ago, when the computer was off and the
/// notice arrives late), when it is in the user's timezone, and its
/// source. Minimal on purpose, like every mobile message.
pub fn notice_body(label: &str, source: &str, o: &Occurrence, now: i64) -> String {
    if o.date_only {
        return format!("{label} · {} · {source}", when_text(o));
    }
    let mins = (o.at_ms - now).div_euclid(60_000);
    let rel = if mins > 0 {
        let m = mins;
        trf!("in {m} min")
    } else if mins >= -1 {
        tr("now").to_string()
    } else {
        let m = -mins;
        trf!("{m} min ago")
    };
    format!("{label} · {rel} · {} · {source}", when_text(o))
}

/// The canonical English line kept in the alert log, so the history
/// reads the same whatever language the notice went out in.
pub fn log_line(label: &str, source: &str, o: &Occurrence) -> String {
    let Ok(ts) = jiff::Timestamp::from_millisecond(o.at_ms) else {
        return format!("{label} — scheduled event");
    };
    let zoned = ts.to_zoned(jiff::tz::TimeZone::system());
    if o.date_only {
        format!("{label} — {} (date only, {source})", zoned.strftime("%Y-%m-%d"))
    } else {
        format!(
            "{label} — {} {} ({source})",
            zoned.strftime("%Y-%m-%d %H:%M"),
            system_tz_name()
        )
    }
}

/// A catalogue event's label in the interface's language. The
/// literals live here so the translation catalogues carry them; a
/// FRED release keeps its published English name.
pub fn label_text(event: &str, label: &str) -> String {
    match event {
        "FED:FOMC" => tr("Fed rate decision (FOMC)").to_string(),
        "ECB:DECISION" => tr("ECB rate decision").to_string(),
        "BLS:CPI" => tr("US inflation (CPI)").to_string(),
        "BLS:EMPLOYMENT" => tr("US jobs report (Employment Situation)").to_string(),
        _ => label.to_string(),
    }
}

/// A catalogue event's caveat in the interface's language.
pub fn note_text(event: &str) -> String {
    match event {
        "FED:FOMC" => tr(
            "Tentative until confirmed at the previous meeting. October 2027 is a strategy meeting with no decision.",
        )
        .to_string(),
        "ECB:DECISION" => tr("Decision at 14:15 Frankfurt time, press conference at 14:45.").to_string(),
        "BLS:CPI" | "BLS:EMPLOYMENT" => tr("Released at 08:30 Eastern Time.").to_string(),
        _ => String::new(),
    }
}

/// The event, label and source an event condition carries, for
/// messages. The label is stored in English; `label_text` puts it
/// in the interface's language where it is shown or sent.
pub fn label_source(c: &Condition) -> Option<(&str, &str, &str)> {
    match c {
        Condition::Event {
            event, label, source, ..
        } => Some((event, label, source)),
        _ => None,
    }
}

/// The next occurrences across the whole catalogue, soonest first,
/// for Research's scheduled-events list: (kind, occurrence).
pub fn upcoming(now: i64, limit: usize) -> Vec<(&'static events::EventKind, Occurrence)> {
    // Drawn every frame: skip past dates by their string before any
    // timezone conversion, and convert only the next one or two.
    let today = jiff::Timestamp::from_millisecond(now - 2 * 86_400_000)
        .map(|ts| ts.strftime("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let mut out: Vec<_> = events::CATALOG
        .iter()
        .filter_map(|k| {
            k.dates
                .iter()
                .filter(|d| **d >= today.as_str())
                .filter_map(|d| {
                    Some(Occurrence {
                        id: format!("{}@{d}", k.id),
                        at_ms: events::local_ms(d, k.time.0, k.time.1, k.tz)?,
                        date_only: false,
                    })
                })
                .find(|o| o.at_ms > now)
                .map(|o| (k, o))
        })
        .collect();
    out.sort_by_key(|(_, o)| o.at_ms);
    out.truncate(limit);
    out
}

/// Every date still to come on the official schedules.
pub fn schedule(now: i64) -> Vec<(&'static events::EventKind, Occurrence)> {
    events::CATALOG
        .iter()
        .flat_map(|k| events::occurrences(k).into_iter().map(move |o| (k, o)))
        .filter(|(_, o)| o.at_ms > now)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fred_events_are_date_only_and_catalogue_events_exact() {
        assert!(is_fred("FRED:Consumer Price Index"));
        assert!(!is_fred("FED:FOMC"));
        let fed = occurrences("FED:FOMC");
        assert!(!fed.is_empty() && fed.iter().all(|o| !o.date_only));
        assert!(occurrences("NOPE:NOTHING").is_empty());
        let up = upcoming(0, 4);
        assert_eq!(up.len(), 4);
        assert!(up.windows(2).all(|w| w[0].1.at_ms <= w[1].1.at_ms));
    }

    #[test]
    fn the_notice_says_how_far_and_from_where() {
        let occ = occurrences("ECB:DECISION");
        let o = &occ[0];
        let before = notice_body("ECB rate decision", "European Central Bank", o, o.at_ms - 30 * 60_000);
        assert!(before.contains("in 30 min"), "{before}");
        assert!(before.contains("European Central Bank"), "{before}");
        let late = notice_body("ECB rate decision", "European Central Bank", o, o.at_ms + 90 * 60_000);
        assert!(late.contains("90 min ago"), "{late}");
        let date_only = Occurrence {
            id: "FRED:X@2027-01-13".into(),
            at_ms: o.at_ms,
            date_only: true,
        };
        let body = notice_body("Consumer Price Index", "FRED calendar", &date_only, o.at_ms);
        assert!(body.contains("date only"), "{body}");
        assert!(!body.contains("in "), "{body}");
    }
}
