//! The economic calendar: what's about to be published and what just
//! was, each with the readings it carries: the value, the one before and
//! how much it usually moves. There is no free source of forecasts, so
//! none is shown.

use super::macro_page::{day, moved, written};
use super::specs::{self, Row};
use super::{Loaded, card, clipped};
use crate::app::App;
use crate::i18n::{nt, tr, trf};
use crate::theme::{self, Theme};
use crate::widgets as w;
use egui::{Align2, Rect, Sense, Ui, pos2, vec2};
use opentern_data::board::chart_symbol;
use opentern_data::fred::Release;

const GAP: f32 = 12.0;
const HEAD_H: f32 = 34.0;
const EVENT_H: f32 = 30.0;
const ROW_H: f32 = 24.0;
/// How far back a published figure is listed.
pub const BACK_DAYS: i64 = 31;

/// A release worth following: FRED's name for it, ours, and its series.
struct Followed {
    release: &'static str,
    name: &'static str,
    series: &'static [&'static str],
}

const fn follow(release: &'static str, name: &'static str, series: &'static [&'static str]) -> Followed {
    Followed { release, name, series }
}

/// FRED publishes some three hundred releases, most of them daily rates
/// or local figures; these are the ones that move markets. The names are
/// FRED's own (fred.stlouisfed.org/releases, read 2026-12-29).
const FOLLOWED: &[Followed] = &[
    follow(
        "Consumer Price Index",
        nt!("US inflation (CPI)"),
        &["FRED:CPIAUCSL", "FRED:CPILFESL"],
    ),
    follow(
        "Employment Situation",
        nt!("US jobs report (Employment Situation)"),
        &["FRED:PAYEMS", "FRED:UNRATE", "FRED:CES0500000003"],
    ),
    follow(
        "Personal Income and Outlays",
        nt!("US income and spending (PCE)"),
        &["FRED:PCEPI", "FRED:PCEPILFE", "FRED:PCEC96"],
    ),
    follow("Gross Domestic Product", nt!("US GDP"), &["FRED:GDPC1"]),
    follow(
        "Advance Monthly Sales for Retail and Food Services",
        nt!("US retail sales"),
        &["FRED:RSAFS", "FRED:RRSFS"],
    ),
    follow(
        "G.17 Industrial Production and Capacity Utilization",
        nt!("US industrial production"),
        &["FRED:INDPRO", "FRED:TCU"],
    ),
    follow(
        "Unemployment Insurance Weekly Claims Report",
        nt!("US jobless claims"),
        &["FRED:ICSA", "FRED:CCSA"],
    ),
    follow(
        "Job Openings and Labor Turnover Survey",
        nt!("US job openings (JOLTS)"),
        &["FRED:JTSJOL", "FRED:JTSQUR"],
    ),
    follow(
        "Surveys of Consumers",
        nt!("US consumer sentiment (Michigan)"),
        &["FRED:UMCSENT", "FRED:MICH"],
    ),
    follow(
        "New Residential Construction",
        nt!("US housing starts"),
        &["FRED:HOUST", "FRED:PERMIT"],
    ),
    follow(
        "Existing Home Sales",
        nt!("US existing home sales"),
        &["FRED:EXHOSLUSM495S"],
    ),
    follow("New Residential Sales", nt!("US new home sales"), &["FRED:HSN1F"]),
    follow(
        "S&P Cotality Case-Shiller Home Price Indices",
        nt!("US home prices (Case-Shiller)"),
        &["FRED:CSUSHPINSA"],
    ),
    follow(
        "Manufacturer's Shipments, Inventories, and Orders (M3) Survey",
        nt!("US durable goods and factory orders"),
        &["FRED:DGORDER", "FRED:NEWORDER"],
    ),
    follow(
        "U.S. International Trade in Goods and Services",
        nt!("US foreign trade"),
        &["FRED:BOPGSTB"],
    ),
    follow(
        "U.S. Import and Export Price Indexes",
        nt!("US import prices"),
        &["FRED:IR"],
    ),
    follow(
        "Construction Spending",
        nt!("US construction spending"),
        &["FRED:TTLCONS"],
    ),
    follow("H.6 Money Stock Measures", nt!("US money supply"), &["FRED:M2SL"]),
    follow("G.19 Consumer Credit", nt!("US consumer credit"), &["FRED:TOTALSL"]),
    follow(
        "Senior Loan Officer Opinion Survey on Bank Lending Practices",
        nt!("US bank lending survey"),
        &["FRED:DRTSCILM"],
    ),
    follow(
        "Chicago Fed National Activity Index",
        nt!("US national activity (Chicago Fed)"),
        &["FRED:CFNAI"],
    ),
];

/// Whether a release of FRED's calendar is one the app follows.
pub fn followed(release: &str) -> bool {
    FOLLOWED.iter().any(|f| f.release == release)
}

/// A release's name in the interface's language.
pub fn release_name(release: &str) -> String {
    FOLLOWED
        .iter()
        .find(|f| f.release == release)
        .map_or_else(|| release.to_string(), |f| tr(f.name).to_string())
}

/// One line of the calendar.
struct Event {
    /// `YYYY-MM-DD`, in the person's time zone when there's an hour.
    date: String,
    /// The hour, when its publisher gives one.
    time: Option<String>,
    name: String,
    rows: Vec<&'static Row>,
    /// What an alert on it is set with: event, label, source.
    alert: (String, String, String),
    tip: String,
}

/// The series an official schedule's event moves.
fn series_of(event: &str) -> &'static [&'static str] {
    let release = match event {
        "FED:FOMC" => return &["FRED:DFF"],
        "ECB:DECISION" => return &["ECB:DFR"],
        "BLS:CPI" => "Consumer Price Index",
        "BLS:EMPLOYMENT" => "Employment Situation",
        _ => return &[],
    };
    FOLLOWED.iter().find(|f| f.release == release).map_or(&[], |f| f.series)
}

fn rows_of(ids: &[&str]) -> Vec<&'static Row> {
    ids.iter().filter_map(|id| specs::find(id)).collect()
}

/// What's coming, soonest first: the official schedules, which give an
/// hour, and FRED's calendar for the rest.
fn coming(releases: &[Release], now: i64) -> Vec<Event> {
    let today = opentern_data::history::today_utc(now);
    let until = opentern_data::history::add_days(&today, 60);
    let mut out: Vec<Event> = crate::macro_events::schedule(now)
        .into_iter()
        .filter_map(|(k, o)| {
            let z = jiff::Timestamp::from_millisecond(o.at_ms)
                .ok()?
                .to_zoned(jiff::tz::TimeZone::system());
            Some(Event {
                date: z.date().to_string(),
                time: Some(z.strftime("%H:%M").to_string()),
                name: crate::macro_events::label_text(k.id, k.label),
                rows: rows_of(series_of(k.id)),
                alert: (k.id.into(), k.label.into(), k.source.into()),
                tip: format!("{}\n{}", k.source, crate::macro_events::note_text(k.id)),
            })
        })
        .filter(|e| e.date <= until)
        .collect();
    // The same report on both calendars is listed once, with its hour.
    let official = |r: &Release| match r.name.as_str() {
        "Consumer Price Index" => out.iter().any(|e| e.alert.0 == "BLS:CPI" && e.date == r.date),
        "Employment Situation" => out.iter().any(|e| e.alert.0 == "BLS:EMPLOYMENT" && e.date == r.date),
        _ => false,
    };
    let more: Vec<Event> = releases
        .iter()
        .filter(|r| r.date >= today && !official(r))
        .filter_map(|r| event(r))
        .collect();
    out.extend(more);
    out.sort_by(|a, b| (&a.date, &a.time, &a.name).cmp(&(&b.date, &b.time, &b.name)));
    // A report's figures go under its next date only: the later ones
    // would repeat them.
    let mut seen: Vec<&str> = Vec::new();
    for e in &mut out {
        if e.rows.first().is_some_and(|r| seen.contains(&r.id)) {
            e.rows.clear();
        }
        seen.extend(e.rows.iter().map(|r| r.id));
    }
    out
}

fn event(r: &Release) -> Option<Event> {
    let f = FOLLOWED.iter().find(|f| f.release == r.name)?;
    Some(Event {
        date: r.date.clone(),
        time: None,
        name: tr(f.name).to_string(),
        rows: rows_of(f.series),
        alert: (
            format!("{}{}", crate::macro_events::FRED_PREFIX, r.name),
            r.name.clone(),
            "FRED calendar".into(),
        ),
        tip: format!("{}\n{}", r.name, tr("FRED gives the date only, no hour.")),
    })
}

/// The latest date each release came out, newest first. A series keeps
/// one newest reading, so an earlier date of the same release can't be
/// given its figure.
fn published(releases: &[Release], today: &str) -> Vec<Event> {
    let mut out: Vec<Event> = Vec::new();
    for r in releases.iter().rev().filter(|r| r.date.as_str() <= today) {
        if let Some(e) = event(r)
            && !out.iter().any(|x| x.alert.0 == e.alert.0)
        {
            out.push(e);
        }
    }
    out
}

/// Whether a series was downloaded after a release of that day: the big
/// ones come out by 10:00 in New York, 15:00 UTC in winter.
fn arrived(date: &str, updated_ms: i64) -> bool {
    opentern_data::curves::day_of(date).is_some_and(|d| updated_ms >= d * 86_400_000 + 15 * 3_600_000)
}

enum Ask {
    Chart(&'static Row),
    Alert((String, String, String)),
}

impl App {
    pub(super) fn calendar_page(&mut self, ui: &mut Ui, t: &Theme) {
        let Some(loaded) = self.research.loaded.clone() else {
            return;
        };
        let now = crate::alerts::now_ms();
        let today = opentern_data::history::today_utc(now);
        let next = coming(&loaded.releases, now);
        let last = published(&loaded.releases, &today);
        let area = ui.max_rect().shrink2(vec2(10.0, 10.0));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area));
        c.set_clip_rect(area.intersect(ui.clip_rect()));
        c.style_mut().spacing.scroll = egui::style::ScrollStyle::floating();
        theme::quieten(&mut c.style_mut().spacing.scroll, theme::scroll_shown(ui.ctx()));
        let (mut ask, mut key) = (None, false);
        egui::ScrollArea::vertical()
            .id_salt("economic-calendar")
            .auto_shrink([false; 2])
            .show(&mut c, |ui| {
                let top = ui.cursor().min;
                let width = ui.available_width();
                let two = width > 960.0;
                let w1 = if two { (width - GAP) / 2.0 } else { width };
                let a = Rect::from_min_size(top, vec2(w1, list_height(&next)));
                list(ui, t, a, tr("Coming up"), &next, &loaded, false, &mut ask);
                let at = if two {
                    pos2(top.x + w1 + GAP, top.y)
                } else {
                    pos2(top.x, a.bottom() + GAP)
                };
                let b = if last.is_empty() {
                    let b = Rect::from_min_size(at, vec2(w1, 92.0));
                    key = no_key(ui, t, b);
                    b
                } else {
                    let b = Rect::from_min_size(at, vec2(w1, list_height(&last)));
                    list(ui, t, b, tr("Published"), &last, &loaded, true, &mut ask);
                    b
                };
                let end = a.bottom().max(b.bottom()) + 4.0;
                ui.allocate_rect(Rect::from_min_max(top, pos2(top.x + width, end)), Sense::hover());
            });
        if key {
            self.show_settings(crate::settings::Cat::Providers);
        }
        match ask {
            Some(Ask::Chart(row)) => self.open_series(&chart_symbol(row.id, row.view)),
            Some(Ask::Alert((event, label, source))) => self.open_event_alert_dialog(&event, &label, &source),
            None => {}
        }
    }
}

fn no_key(ui: &mut Ui, t: &Theme, r: Rect) -> bool {
    card(ui, t, r);
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(14.0, 12.0))));
    c.label(
        egui::RichText::new(tr("Published"))
            .font(theme::semibold(13.0))
            .color(t.text),
    );
    super::quiet(&mut c, t, tr("US figures come from FRED, with a free key of yours."));
    w::text_link(&mut c, t, tr("Open Data providers")).clicked()
}

fn list_height(events: &[Event]) -> f32 {
    HEAD_H
        + events
            .iter()
            .map(|e| EVENT_H + e.rows.len() as f32 * ROW_H)
            .sum::<f32>()
        + 8.0
}

/// A card of events with their series under each. `out` for published
/// ones: the figure and the one before; for the rest, the last known.
#[allow(clippy::too_many_arguments)]
fn list(
    ui: &mut Ui,
    t: &Theme,
    r: Rect,
    title: &str,
    events: &[Event],
    loaded: &Loaded,
    out: bool,
    ask: &mut Option<Ask>,
) {
    card(ui, t, r);
    let p = ui.painter().clone();
    let right = r.right() - 14.0;
    let (value, before, usual) = (right - 192.0, right - 106.0, right);
    let head = r.top() + HEAD_H / 2.0 + 1.0;
    p.text(
        pos2(r.left() + 14.0, head),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(13.0),
        t.text,
    );
    let labels = [
        (value, if out { tr("Figure") } else { tr("Last") }),
        (before, tr("Previous")),
        (usual, tr("Usual change")),
    ];
    for (x, s) in labels {
        p.text(pos2(x, head), Align2::RIGHT_CENTER, s, theme::regular(11.0), t.text3);
    }
    let mut y = r.top() + HEAD_H;
    for (i, e) in events.iter().enumerate() {
        let line = Rect::from_min_size(pos2(r.left() + 1.0, y), vec2(r.width() - 2.0, EVENT_H));
        let resp = ui
            .interact(line, ui.id().with((title, "event", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            p.rect_filled(line, 0, t.hover_wash());
        }
        let when = match &e.time {
            Some(h) => format!("{} {h}", day(&e.date)),
            None => day(&e.date),
        };
        let x = p
            .text(
                pos2(right, line.center().y),
                Align2::RIGHT_CENTER,
                when,
                theme::regular(12.0),
                t.text2,
            )
            .left();
        clipped(
            ui,
            pos2(line.left() + 13.0, line.center().y),
            Align2::LEFT_CENTER,
            &e.name,
            theme::medium(13.0),
            t.text,
            x - line.left() - 25.0,
        );
        if resp
            .on_hover_text(format!("{}\n{}", e.tip, tr("Click for an alert")))
            .clicked()
        {
            *ask = Some(Ask::Alert(e.alert.clone()));
        }
        y += EVENT_H;
        for row in &e.rows {
            let line = Rect::from_min_size(pos2(r.left() + 1.0, y), vec2(r.width() - 2.0, ROW_H));
            series_line(ui, t, line, (value, before, usual), row, e, loaded, out, ask);
            y += ROW_H;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn series_line(
    ui: &mut Ui,
    t: &Theme,
    line: Rect,
    (value, before, usual): (f32, f32, f32),
    row: &'static Row,
    e: &Event,
    loaded: &Loaded,
    out: bool,
    ask: &mut Option<Ask>,
) {
    let y = line.center().y;
    let p = ui.painter().clone();
    let resp = ui
        .interact(
            line,
            ui.id().with(("figure", &e.date, &e.alert.0, row.id)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        p.rect_filled(line, 0, t.hover_wash());
    }
    clipped(
        ui,
        pos2(line.left() + 25.0, y),
        Align2::LEFT_CENTER,
        tr(row.name),
        theme::regular(12.5),
        t.text2,
        value - 74.0 - line.left() - 25.0,
    );
    let put = |x: f32, s: String, font, col| {
        p.text(pos2(x, y), Align2::RIGHT_CENTER, s, font, col);
    };
    let reading = loaded.readings.get(row.id);
    let known = reading.filter(|_| !out || arrived(&e.date, loaded.updated.get(row.id).copied().unwrap_or(0)));
    let (Some(r), true) = (known, resp.enabled()) else {
        put(value, "—".into(), theme::regular(12.5), t.text3);
        if out && reading.is_some() {
            resp.on_hover_text(tr("Not downloaded yet"));
        }
        return;
    };
    put(value, written(row.unit, r.value), theme::semibold(12.5), t.text);
    if let Some(c) = r.change {
        put(before, written(row.unit, r.value - c), theme::regular(12.5), t.text2);
    }
    if let Some(u) = r.usual {
        let s = moved(row.unit, u);
        put(
            usual,
            format!("±{}", s.trim_start_matches('+')),
            theme::regular(12.5),
            t.text3,
        );
    }
    let mut tip = trf!("{}: {}", day(&r.date), written(row.unit, r.value));
    if let (Some(c), Some(u)) = (r.change, r.usual) {
        tip.push('\n');
        tip.push_str(&trf!("Change {}", moved(row.unit, c)));
        if out && u > 0.0 && c.abs() >= 2.0 * u {
            // The one mark on the list: a move well past the usual.
            p.circle_filled(pos2(line.left() + 15.0, y), 2.5, t.accent);
            tip.push('\n');
            tip.push_str(tr("More than twice its usual change"));
        }
    }
    if resp.on_hover_text(tip).clicked() {
        *ask = Some(Ask::Chart(row));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;
    use crate::research::Page;
    use opentern_data::history::{History, add_days, today_utc};

    #[test]
    fn every_followed_series_is_on_a_board() {
        for f in FOLLOWED {
            assert_eq!(rows_of(f.series).len(), f.series.len(), "{}", f.release);
        }
        for id in ["FED:FOMC", "ECB:DECISION", "BLS:CPI", "BLS:EMPLOYMENT"] {
            assert!(!rows_of(series_of(id)).is_empty(), "{id}");
        }
    }

    #[test]
    fn a_release_keeps_its_latest_date_and_an_official_one_its_hour() {
        let r = |name: &str, date: &str| Release {
            name: name.into(),
            date: date.into(),
        };
        let all = [
            r("Unemployment Insurance Weekly Claims Report", "2026-12-17"),
            r("Unemployment Insurance Weekly Claims Report", "2026-12-24"),
            r("H.15 Selected Interest Rates", "2026-12-28"),
            r("Consumer Price Index", "2027-01-13"),
            r("Gross Domestic Product", "2027-01-28"),
        ];
        let out = published(&all, "2026-12-29");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].date, "2026-12-24");
        // 29 Dec 2026, noon UTC.
        let next = coming(
            &all,
            opentern_data::curves::day_of("2026-12-29").unwrap() * 86_400_000 + 43_200_000,
        );
        let cpi: Vec<_> = next.iter().filter(|e| e.date == "2027-01-13").collect();
        assert_eq!(cpi.len(), 1);
        assert!(cpi[0].time.is_some());
        assert!(next.iter().any(|e| e.date == "2027-01-28" && e.time.is_none()));
        assert!(!arrived(
            "2026-12-24",
            opentern_data::curves::day_of("2026-12-24").unwrap() * 86_400_000
        ));
    }

    #[test]
    fn the_page_shows_a_figure_only_once_it_was_downloaded() {
        let mut d = Driver::new("economic-calendar");
        let now = crate::alerts::now_ms();
        let today = today_utc(now);
        {
            let mut h = History::open_at(&d.dir.join("history.db")).unwrap();
            h.register_catalog().unwrap();
            let obs = |v: &[f64]| -> Vec<opentern_data::fred::Observation> {
                let n = v.len() as i64;
                v.iter()
                    .enumerate()
                    .map(|(i, &value)| opentern_data::fred::Observation {
                        date: add_days(&today, (i as i64 - n) * 7),
                        value,
                        published: None,
                    })
                    .collect()
            };
            h.store("ICSA", &obs(&[210_000.0, 214_000.0, 225_000.0]), now).unwrap();
            // Last downloaded before its release.
            h.store("UMCSENT", &obs(&[70.0, 71.0]), now - 20 * 86_400_000).unwrap();
            let r = |name: &str, back: i64| Release {
                name: name.into(),
                date: add_days(&today, -back),
            };
            h.store_releases(
                "fred",
                &[
                    r("Unemployment Insurance Weekly Claims Report", 5),
                    r("Surveys of Consumers", 5),
                ],
            )
            .unwrap();
        }
        d.app.open_research(Page::Calendar);
        d.texts();
        d.wait(|a| a.research.loaded.is_some());
        let texts = d.texts();
        for want in ["Coming up", "Published", "US jobless claims", "225K", "214K"] {
            assert!(texts.iter().any(|x| x == want), "{want} in {texts:?}");
        }
        assert!(!texts.iter().any(|x| x == "71.0"), "{texts:?}");
    }
}
