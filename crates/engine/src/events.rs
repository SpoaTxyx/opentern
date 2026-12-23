//! Scheduled macro events with an exact, officially published time:
//! central-bank decisions and the big US releases. The schedules are
//! facts published by the institutions themselves, embedded here with
//! their provenance instead of scraped at runtime — no account, no
//! key, no cost, and nothing leaves the computer to know when they
//! happen. Each date is kept as a local date and time in the
//! institution's own timezone and converted to UTC with the timezone
//! rules of that day, so daylight-saving changes (including the weeks
//! when New York and Europe are out of step) land right.
//!
//! Checked against the official calendars on 2026-12-23:
//! - Federal Reserve, FOMC meeting calendars (updated 2026-12-09) and
//!   the revised tentative 2027 schedule (2026-11-12): the policy
//!   statement is released at 2:00 p.m. Eastern Time on the second day
//!   of each regularly scheduled meeting, except the October 26–27
//!   2027 monetary-policy strategy meeting, which has no decision and
//!   is therefore not an occurrence here. Every date is tentative
//!   until confirmed at the meeting immediately preceding it.
//!   https://www.federalreserve.gov/monetarypolicy/fomccalendars.htm
//! - European Central Bank, schedules for the Governing Council
//!   meetings 2027–2028, and its standing publication time: monetary
//!   policy decisions are published at 14:15 CET (Frankfurt time) on
//!   the second day, press conference 14:45.
//!   https://www.ecb.europa.eu/press/calendars/mgcgc/html/index.en.html
//! - U.S. Bureau of Labor Statistics, schedules of releases for the
//!   Consumer Price Index and the Employment Situation, both 08:30
//!   Eastern Time. The BLS updates its calendar as needed, usually at
//!   least a week before a scheduled publication.
//!   https://www.bls.gov/schedule/news_release/cpi.htm
//!   https://www.bls.gov/schedule/news_release/empsit.htm
//!
//! Schedules can move. The interface shows the source and the date
//! the schedule was checked, and the catalogue's last occurrence, so
//! a stale catalogue is visible rather than silently wrong. The FRED
//! release calendar is the opposite shape — a date with no hour — and
//! is handled as date-only in the app, never given an invented time.

use crate::alerts::{Alert, Condition};

/// One scheduled kind of event (a decision, a release).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventKind {
    /// Stable identity (`FED:FOMC`, `ECB:DECISION`, …).
    pub id: &'static str,
    /// What people read, in English (translated where drawn).
    pub label: &'static str,
    /// The publishing institution, for provenance.
    pub source: &'static str,
    /// The institution's timezone, where its published time lives.
    pub tz: &'static str,
    /// The published local time, (hour, minute).
    pub time: (i8, i8),
    /// Decision/release dates, `YYYY-MM-DD`, oldest first.
    pub dates: &'static [&'static str],
    /// A caveat worth showing (tentative dates, no-decision meetings…).
    pub note: &'static str,
}

pub const CATALOG: &[EventKind] = &[
    EventKind {
        id: "FED:FOMC",
        label: "Fed rate decision (FOMC)",
        source: "Federal Reserve",
        tz: "America/New_York",
        time: (14, 0),
        // 2027 as revised 2026-11-12 (October is a strategy meeting
        // with no decision; the last decision is November 17), plus
        // the two-day meeting already scheduled for January 2028.
        dates: &[
            "2027-01-27",
            "2027-03-17",
            "2027-04-28",
            "2027-06-09",
            "2027-07-28",
            "2027-09-15",
            "2027-11-17",
            "2028-01-26",
        ],
        note: "Tentative until confirmed at the previous meeting. October 2027 is a strategy meeting with no decision.",
    },
    EventKind {
        id: "ECB:DECISION",
        label: "ECB rate decision",
        source: "European Central Bank",
        tz: "Europe/Berlin",
        time: (14, 15),
        dates: &[
            "2027-02-04",
            "2027-03-18",
            "2027-04-29",
            "2027-06-10",
            "2027-07-22",
            "2027-09-09",
            "2027-10-28",
            "2027-12-16",
            "2028-02-03",
            "2028-03-23",
            "2028-05-04",
            "2028-06-08",
            "2028-07-20",
            "2028-09-07",
            "2028-10-12",
            "2028-12-07",
        ],
        note: "Decision at 14:15 Frankfurt time, press conference at 14:45.",
    },
    EventKind {
        id: "BLS:CPI",
        label: "US inflation (CPI)",
        source: "U.S. Bureau of Labor Statistics",
        tz: "America/New_York",
        time: (8, 30),
        dates: &[
            "2027-01-13",
            "2027-02-11",
            "2027-03-10",
            "2027-04-13",
            "2027-05-12",
            "2027-06-10",
            "2027-07-14",
            "2027-08-11",
            "2027-09-14",
            "2027-10-14",
            "2027-11-10",
            "2027-12-10",
        ],
        note: "Released at 08:30 Eastern Time.",
    },
    EventKind {
        id: "BLS:EMPLOYMENT",
        label: "US jobs report (Employment Situation)",
        source: "U.S. Bureau of Labor Statistics",
        tz: "America/New_York",
        time: (8, 30),
        dates: &[
            "2027-01-08",
            "2027-02-05",
            "2027-03-05",
            "2027-04-02",
            "2027-05-07",
            "2027-06-04",
            "2027-07-02",
            "2027-08-06",
            "2027-09-03",
            "2027-10-08",
            "2027-11-05",
            "2027-12-03",
        ],
        note: "Released at 08:30 Eastern Time.",
    },
];

/// When the embedded schedules were last checked against the
/// official calendars, shown wherever an event is offered.
pub const CHECKED: &str = "2026-12-23";

pub fn kind(id: &str) -> Option<&'static EventKind> {
    CATALOG.iter().find(|k| k.id == id)
}

/// One occurrence of an event: when it happens, in UTC milliseconds.
/// `date_only` marks a source that publishes a date and no hour (the
/// FRED release calendar): `at_ms` is then the start of that date in
/// the user's timezone and must never be shown as an exact time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    /// Stable per occurrence (`FED:FOMC@2027-01-27`).
    pub id: String,
    pub at_ms: i64,
    pub date_only: bool,
}

/// A local date and time in `tz` as UTC milliseconds, with that day's
/// daylight-saving rules.
pub fn local_ms(date: &str, hour: i8, minute: i8, tz: &str) -> Option<i64> {
    let mut parts = date.split('-');
    let (y, m, d) = (
        parts.next()?.parse::<i16>().ok()?,
        parts.next()?.parse::<i8>().ok()?,
        parts.next()?.parse::<i8>().ok()?,
    );
    let zone = jiff::tz::TimeZone::get(tz).ok()?;
    let zoned = jiff::civil::datetime(y, m, d, hour, minute, 0, 0).to_zoned(zone).ok()?;
    Some(zoned.timestamp().as_millisecond())
}

/// Every occurrence of a catalogue kind, oldest first.
pub fn occurrences(kind: &EventKind) -> Vec<Occurrence> {
    kind.dates
        .iter()
        .filter_map(|date| {
            Some(Occurrence {
                id: format!("{}@{date}", kind.id),
                at_ms: local_ms(date, kind.time.0, kind.time.1, kind.tz)?,
                date_only: false,
            })
        })
        .collect()
}

/// How long after its due time a notice may still arrive. The
/// computer may have been off or asleep when it was due; within this
/// window it is sent late and says so, after it the occurrence is
/// skipped in silence rather than announced as if it were news.
pub const GRACE_MS: i64 = 12 * 3_600_000;

/// The occurrence whose notice is due now for this alert, if any.
/// Pure: the caller records `last_event` when it fires, which is
/// what stops the same occurrence being announced twice — here, by
/// the external watcher, or after a restart. An occurrence whose
/// notice was already due before the alert was created is skipped:
/// making an alert after the moment must not announce the past.
pub fn due_occurrence(a: &Alert, occurrences: &[Occurrence], now: i64) -> Option<Occurrence> {
    if !a.active || a.expired(now) || !matches!(a.condition, Condition::Event { .. }) {
        return None;
    }
    if a.cooldown_mins > 0 && a.last_fired.is_some_and(|t| now - t < a.cooldown_mins as i64 * 60_000) {
        return None;
    }
    occurrences
        .iter()
        .find(|o| {
            let due = crate::alerts::due_at(o.at_ms, a.offset_mins);
            due >= a.created && now >= due && now <= due + GRACE_MS && a.last_event.as_deref() != Some(o.id.as_str())
        })
        .cloned()
}

/// The next occurrence still ahead (its notice not yet due counts as
/// ahead until the event itself has passed), for showing what an
/// alert is waiting for.
pub fn next_occurrence(occurrences: &[Occurrence], now: i64) -> Option<&Occurrence> {
    occurrences.iter().find(|o| o.at_ms > now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::{Coverage, Freq};

    fn utc(date: &str, hour: i8, minute: i8) -> i64 {
        local_ms(date, hour, minute, "UTC").unwrap()
    }

    #[test]
    fn catalogue_times_convert_with_each_days_dst_rules() {
        let fed = occurrences(kind("FED:FOMC").unwrap());
        // January: New York on standard time, 14:00 EST = 19:00 UTC,
        // 20:00 in Madrid.
        assert_eq!(fed[0].at_ms, utc("2027-01-27", 19, 0));
        // March 17: the US has sprung forward (Mar 14), Europe has
        // not (Mar 28): 14:00 EDT = 18:00 UTC, still 19:00 in Madrid.
        assert_eq!(fed[1].at_ms, utc("2027-03-17", 18, 0));
        assert_eq!(local_ms("2027-03-17", 19, 0, "Europe/Madrid"), Some(fed[1].at_ms));
        // No October decision, and the year ends November 17.
        assert!(fed.iter().all(|o| !o.id.contains("2027-10")));
        assert_eq!(fed[6].id, "FED:FOMC@2027-11-17");

        let ecb = occurrences(kind("ECB:DECISION").unwrap());
        // February CET, April CEST: 14:15 Frankfurt is 13:15 then
        // 12:15 UTC, and always 14:15 in Madrid.
        assert_eq!(ecb[0].at_ms, utc("2027-02-04", 13, 15));
        assert_eq!(ecb[2].at_ms, utc("2027-04-29", 12, 15));
        assert_eq!(local_ms("2027-04-29", 14, 15, "Europe/Madrid"), Some(ecb[2].at_ms));
        // March 18 is the out-of-step week the other way.
        assert_eq!(ecb[1].at_ms, utc("2027-03-18", 13, 15));

        let cpi = occurrences(kind("BLS:CPI").unwrap());
        assert_eq!(cpi[0].at_ms, utc("2027-01-13", 13, 30), "08:30 EST");
        assert_eq!(cpi[3].at_ms, utc("2027-04-13", 12, 30), "08:30 EDT");
        // Every catalogue date converts and stays in order.
        for k in CATALOG {
            let occ = occurrences(k);
            assert_eq!(occ.len(), k.dates.len(), "{}", k.id);
            assert!(occ.windows(2).all(|w| w[0].at_ms < w[1].at_ms), "{}", k.id);
        }
    }

    fn event_alert(offset_mins: i32, created: i64) -> Alert {
        Alert {
            condition: Condition::Event {
                event: "FED:FOMC".into(),
                label: "Fed rate decision (FOMC)".into(),
                source: "Federal Reserve".into(),
                coverage: Coverage::WatcherReady,
            },
            freq: Freq::EveryTime,
            offset_mins,
            created,
            ..Alert::default()
        }
    }

    #[test]
    fn notices_are_due_before_at_and_after_the_event() {
        let occ = occurrences(kind("FED:FOMC").unwrap());
        let at = occ[0].at_ms;
        let created = at - 7 * 86_400_000;
        // 30 minutes before, the default at it, an hour after.
        let a = event_alert(-30, created);
        assert!(due_occurrence(&a, &occ, at - 31 * 60_000).is_none());
        assert_eq!(due_occurrence(&a, &occ, at - 30 * 60_000).unwrap().id, occ[0].id);
        let a = event_alert(0, created);
        assert!(due_occurrence(&a, &occ, at - 60_000).is_none());
        assert!(due_occurrence(&a, &occ, at).is_some());
        let a = event_alert(60, created);
        assert!(due_occurrence(&a, &occ, at + 59 * 60_000).is_none());
        assert!(due_occurrence(&a, &occ, at + 60 * 60_000).is_some());
    }

    #[test]
    fn missed_notices_arrive_late_within_grace_then_are_skipped() {
        let occ = occurrences(kind("BLS:CPI").unwrap());
        let at = occ[0].at_ms;
        let a = event_alert(-30, at - 86_400_000);
        // The computer was off at the due time and returns 3 hours
        // later: the notice still goes out (and says it is late).
        assert!(due_occurrence(&a, &occ, at + 3 * 3_600_000).is_some());
        // A day later it is history, not news.
        assert!(due_occurrence(&a, &occ, at + 86_400_000).is_none());
        // Created after the notice was due: that occurrence is
        // skipped and the next one is the alert's first.
        let late = event_alert(-30, at);
        assert!(due_occurrence(&late, &occ, at).is_none());
        let next = occ[1].at_ms;
        assert_eq!(due_occurrence(&late, &occ, next - 30 * 60_000).unwrap().id, occ[1].id);
    }

    #[test]
    fn an_announced_occurrence_never_repeats_but_the_next_one_does() {
        let occ = occurrences(kind("ECB:DECISION").unwrap());
        let mut a = event_alert(0, occ[0].at_ms - 86_400_000);
        a.last_event = Some(occ[0].id.clone());
        assert!(due_occurrence(&a, &occ, occ[0].at_ms).is_none());
        assert_eq!(due_occurrence(&a, &occ, occ[1].at_ms).unwrap().id, occ[1].id);
        // Paused, expired and cooling down all stay quiet.
        a.active = false;
        assert!(due_occurrence(&a, &occ, occ[1].at_ms).is_none());
        a.active = true;
        a.expires = Some(occ[1].at_ms);
        assert!(due_occurrence(&a, &occ, occ[1].at_ms).is_none());
        a.expires = None;
        a.cooldown_mins = 60;
        a.last_fired = Some(occ[1].at_ms - 30 * 60_000);
        assert!(due_occurrence(&a, &occ, occ[1].at_ms).is_none());
    }
}
