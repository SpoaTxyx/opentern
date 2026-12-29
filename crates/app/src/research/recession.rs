//! US recessions behind the charts: the months the NBER dates as one,
//! read from the local history (`FRED:USREC`) once it's been synced.

use crate::app::App;
use egui::{Context, Id};
use opentern_data::board;
use opentern_data::fred::Observation;
use opentern_data::history::History;
use opentern_data::transform::{days, parse_date, shift_months};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the history is looked at for a new sync.
const CHECK: Duration = Duration::from_secs(120);

/// From the first recession month's start to the last one's end (ms UTC).
pub type Spans = Arc<Vec<(i64, i64)>>;

#[derive(Default)]
pub struct Recessions {
    checked: Option<Instant>,
    slot: Arc<Mutex<Option<Spans>>>,
}

fn id() -> Id {
    Id::new("us-recessions")
}

/// The recessions the charts shade; empty until the series is synced.
pub fn spans(ctx: &Context) -> Spans {
    ctx.data(|d| d.get_temp(id())).unwrap_or_default()
}

/// Months marked 1, joined into spans.
fn join(obs: &[Observation]) -> Vec<(i64, i64)> {
    const DAY: i64 = 86_400_000;
    let mut out: Vec<(i64, i64)> = Vec::new();
    for o in obs.iter().filter(|o| o.value >= 0.5) {
        let Some(d) = parse_date(&o.date) else { continue };
        let (a, b) = (days(d) * DAY, days(shift_months(d, 1)) * DAY);
        match out.last_mut() {
            Some(l) if l.1 == a => l.1 = b,
            _ => out.push((a, b)),
        }
    }
    out
}

impl App {
    /// Reads the recessions at launch, then again after a sync.
    pub(crate) fn poll_recessions(&mut self, ctx: &Context) {
        let r = &mut self.research.recessions;
        if let Some(s) = r.slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
            ctx.data_mut(|d| d.insert_temp(id(), s));
        }
        if r.checked.is_some_and(|at| at.elapsed() < CHECK) {
            return;
        }
        r.checked = Some(Instant::now());
        let (slot, have) = (r.slot.clone(), spans(ctx));
        let (path, ctx) = (self.history_path(), ctx.clone());
        let _ = std::thread::Builder::new().name("recessions".into()).spawn(move || {
            // Never makes the file just to find it empty.
            if !path.exists() {
                return;
            }
            let Ok(h) = History::open_at(&path) else { return };
            let now = join(&h.observations_since(board::key("FRED:USREC"), "1800-01-01"));
            if now != *have {
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(now));
                ctx.request_repaint();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_in_a_row_are_one_recession() {
        let o = |date: &str, value: f64| Observation {
            date: date.into(),
            value,
            published: None,
        };
        let day = |y: i64, m: i64| days((y, m, 1)) * 86_400_000;
        let got = join(&[
            o("2019-12-01", 0.0),
            o("2020-02-01", 1.0),
            o("2020-03-01", 1.0),
            o("2020-04-01", 1.0),
            o("2020-05-01", 0.0),
            o("2024-12-01", 1.0),
        ]);
        assert_eq!(got, [(day(2020, 2), day(2020, 5)), (day(2024, 12), day(2025, 1))]);
    }
}
