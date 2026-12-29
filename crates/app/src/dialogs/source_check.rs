//! Settings → Data providers → "Check every source": asks each source once
//! (`opentern_data::probe`), lists what needs a look and makes a report to
//! copy or save. The report has no keys, addresses, paths or prices.

use super::providers::load_credentials;
use crate::i18n::{msg, tr, trf, trm};
use crate::theme::Theme;
use egui::Ui;
use opentern_data::check::Problem;
use opentern_data::history::today_utc;
use opentern_data::probe::{self, Got, Outcome, Probe, Verdict};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
enum Run {
    #[default]
    Idle,
    Asking,
    /// When it ended (ms) and what each source said.
    Done(i64, Vec<Probe>),
}

#[derive(Default)]
pub struct SourceCheck {
    run: Arc<Mutex<Run>>,
    /// Sources answered so far in this run.
    answered: Arc<AtomicUsize>,
    /// What saving the report said: nothing yet, saved, or what went wrong.
    saved: Arc<Mutex<Option<Result<(), String>>>>,
}

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

impl SourceCheck {
    /// The button, how it's going and what it found. `can` is false in demo
    /// mode, which asks no one.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        can: bool,
        settings: impl FnOnce() -> Vec<(String, Option<String>)>,
    ) {
        let asking = matches!(*self.lock(), Run::Asking);
        let mut report = None;
        if !asking && let Run::Done(at, probes) = &*self.lock() {
            report = Some((*at, probes.clone()));
        }
        let mut save = None;
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let label = if asking {
                trf!(
                    "Checking {done} of {total}",
                    done = self.answered.load(Ordering::Relaxed),
                    total = probe::covered().len()
                )
            } else {
                tr("Check every source").to_string()
            };
            let b = crate::widgets::button(ui, crate::widgets::Kind::Secondary, can && !asking, None, &label);
            if b.clicked() && can && !asking {
                self.start(ui.ctx(), settings());
            }
            if !can {
                b.on_hover_text(tr("Demo mode asks no one"));
            }
            if let Some((at, probes)) = &report {
                if crate::widgets::secondary(ui, tr("Copy report")).clicked() {
                    ui.ctx().copy_text(text(*at, probes));
                    *self.saved.lock().unwrap_or_else(|e| e.into_inner()) = None;
                }
                if crate::widgets::secondary(ui, tr("Save report")).clicked() {
                    save = Some(text(*at, probes));
                }
            }
            match &*self.saved.lock().unwrap_or_else(|e| e.into_inner()) {
                Some(Ok(())) => {
                    ui.label(egui::RichText::new(tr("Saved.")).color(t.text3));
                }
                Some(Err(e)) => {
                    ui.label(egui::RichText::new(trm(e)).color(t.neg));
                }
                None => {}
            }
        });
        if let Some((_, probes)) = &report {
            ui.scope(|ui| findings(ui, t, probes));
        }
        if let Some(text) = save {
            self.save(ui.ctx(), text);
        }
        if asking {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        ui.add_space(4.0);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Run> {
        self.run.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn start(&mut self, ctx: &egui::Context, settings: Vec<(String, Option<String>)>) {
        *self.lock() = Run::Asking;
        *self.saved.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.answered.store(0, Ordering::Relaxed);
        let (run, answered, ctx) = (self.run.clone(), self.answered.clone(), ctx.clone());
        let begun = std::thread::Builder::new().name("source-check".into()).spawn(move || {
            let probes = probe::run(&load_credentials(&settings), &answered);
            *run.lock().unwrap_or_else(|e| e.into_inner()) = Run::Done(now_ms(), probes);
            ctx.request_repaint();
        });
        if begun.is_err() {
            *self.lock() = Run::Idle;
        }
    }

    /// Asks where to put the report and writes it, off the UI thread.
    fn save(&self, ctx: &egui::Context, text: String) {
        // Made here (some platforms need the UI thread), awaited on another.
        let fut = rfd::AsyncFileDialog::new()
            .set_title(tr("Save report"))
            .set_file_name("opendesk-sources.txt")
            .save_file();
        let (saved, ctx) = (self.saved.clone(), ctx.clone());
        std::thread::spawn(move || {
            let Some(file) = pollster::block_on(fut) else { return };
            let r = std::fs::write(file.path(), text).map_err(|e| msg!("Couldn't save: {e}"));
            *saved.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
            ctx.request_repaint();
        });
    }

    /// Sample results for screenshots (`OPENTERN_STILL=source-check`).
    pub fn sample() -> SourceCheck {
        let got = |d: &str| Got {
            latest: Some(d.into()),
            rows: 5,
        };
        let probes = probe::covered()
            .into_iter()
            .map(|source| Probe {
                source,
                outcome: match source.id {
                    "bybit" => Outcome::Failed(Problem::Unreachable),
                    "bde" => Outcome::Old(got("2026-05-01")),
                    "oanda" | "upstox" | "ibkr" | "alpaca" => Outcome::NoKey,
                    "eia" => Outcome::Failed(Problem::Refused),
                    "eodhd" | "bgeometrics" | "cryptoquant" => Outcome::Quota,
                    _ => Outcome::Fresh(got("2026-12-28")),
                },
                took_ms: 640,
                last_sync: (
                    if source.id == "cryptoquant" {
                        0
                    } else {
                        1_798_416_000_000
                    },
                    None,
                ),
            })
            .collect();
        let s = SourceCheck::default();
        *s.lock() = Run::Done(1_798_500_000_000, probes);
        s
    }
}

/// How many sources answered, and one line for each that needs a look.
fn findings(ui: &mut Ui, t: &Theme, probes: &[Probe]) {
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(summary(probes))
            .font(crate::theme::medium(12.0))
            .color(t.text),
    );
    // Close lines: a list to read, not controls.
    ui.spacing_mut().interact_size.y = 0.0;
    for v in [Verdict::Bad, Verdict::Warn, Verdict::NoKey] {
        for p in probes.iter().filter(|p| p.verdict() == v) {
            let colour = match v {
                Verdict::Bad => t.neg,
                Verdict::Warn => t.warn,
                _ => t.text3,
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(p.source.name)
                        .font(crate::theme::medium(11.5))
                        .color(t.text),
                );
                ui.label(egui::RichText::new(said(p)).color(colour).size(11.5));
            });
        }
    }
    ui.add_space(4.0);
}

fn summary(probes: &[Probe]) -> String {
    let n = |v| probes.iter().filter(|p| p.verdict() == v).count();
    trf!(
        "{good} working · {bad} failing · {warn} to look at · {none} without a key",
        good = n(Verdict::Good),
        bad = n(Verdict::Bad),
        warn = n(Verdict::Warn),
        none = n(Verdict::NoKey)
    )
}

/// What a source's check found, in words.
fn said(p: &Probe) -> String {
    match &p.outcome {
        Outcome::Fresh(Got { latest: Some(date), .. }) => trf!("Answers · latest data {date}"),
        Outcome::Fresh(_) => tr("Answers").to_string(),
        Outcome::Old(g) => trf!(
            "Answers, but its latest data is old: {date}",
            date = g.latest.as_deref().unwrap_or("—")
        ),
        Outcome::Empty => tr("Answers, but with no data").to_string(),
        Outcome::NoKey => tr("No key saved").to_string(),
        Outcome::Quota => match &p.last_sync {
            (_, Some(e)) => trf!("Not asked, to save its free quota · last sync failed: {e}", e = trm(e)),
            (0, None) => tr("Not asked, to save its free quota · never synced here").to_string(),
            (ok, None) => trf!(
                "Not asked, to save its free quota · last sync {date}",
                date = today_utc(*ok)
            ),
        },
        Outcome::Failed(Problem::Refused) => tr("Refused the key").to_string(),
        Outcome::Failed(Problem::Unreachable) => tr("Couldn't be reached").to_string(),
        Outcome::Failed(Problem::NotLoggedIn) => {
            tr("The IBKR gateway isn't logged in. Log in to it in your browser.").to_string()
        }
        Outcome::Failed(Problem::Other(m)) => trm(m).to_string(),
    }
}

/// The report: a line per source, the ones that need a look first.
fn text(at: i64, probes: &[Probe]) -> String {
    let when = jiff::Timestamp::from_millisecond(at)
        .map(|z| z.strftime("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_default();
    let mut out = format!(
        "OpenDesk Terminal {} · {} · {when}\n{}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        summary(probes)
    );
    for (v, mark) in [
        (Verdict::Bad, "[X]"),
        (Verdict::Warn, "[!]"),
        (Verdict::NoKey, "[ ]"),
        (Verdict::Good, "[OK]"),
    ] {
        out.push('\n');
        for p in probes.iter().filter(|p| p.verdict() == v) {
            out.push_str(&format!("{mark} {}: {}", p.source.name, said(p)));
            if let Outcome::Fresh(g) | Outcome::Old(g) = &p.outcome {
                out.push_str(&format!(" · {}", trf!("rows: {n}", n = g.rows)));
            }
            if !matches!(p.outcome, Outcome::NoKey | Outcome::Quota) {
                out.push_str(&format!(" · {:.1} s", p.took_ms as f64 / 1000.0));
                // What the app's own updates said, which cover more series
                // than the one asked for here.
                match &p.last_sync {
                    (_, Some(e)) => out.push_str(&format!(" · {}", trf!("last sync failed: {e}", e = trm(e)))),
                    (0, None) => {}
                    (ok, None) => out.push_str(&format!(" · {}", trf!("last sync {date}", date = today_utc(*ok)))),
                }
            }
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_has_every_source_and_failures_first() {
        let s = SourceCheck::sample();
        let Run::Done(at, probes) = &*s.lock() else { panic!() };
        let r = text(*at, probes);
        for p in probes {
            assert_eq!(
                r.matches(&format!("] {}: ", p.source.name)).count(),
                1,
                "{}",
                p.source.name
            );
        }
        assert!(r.find("[X] Bybit").unwrap() < r.find("[OK] Binance").unwrap());
        assert!(!r.contains("://") && !r.contains(['/', '\\']), "{r}");
    }

    /// Demo mode shows the button, but clicking it asks no one.
    #[test]
    fn demo_mode_asks_no_one() {
        let mut d = crate::drive::Driver::new("source-check");
        d.app.open_settings(crate::settings::Cat::Providers);
        d.frame(vec![]);
        let button = d.text_rect("Check every source").expect("the button");
        d.click(button.center());
        d.frame(vec![]);
        assert!(d.text_rect("Check every source").is_some());
        assert!(d.text_rect("Copy report").is_none());
    }
}
