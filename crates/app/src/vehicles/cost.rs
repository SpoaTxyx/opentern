//! What a car bought abroad costs once registered in Spain: duty, VAT
//! and registration tax, each with its base, its rate and the rule it
//! comes from. Pure figures, nothing on screen.
//!
//! Checked 2026-12-29 against the official texts:
//!
//! - Duty: TARIC, heading 8703 (10 %; 0 % for cars made in, and bought
//!   from, countries with a preference in force) and 9705 10 (0 %,
//!   collectors' pieces). For the US, Regulation (EU) 2026/1455, from
//!   1 July 2026 until 31 December 2029.
//! - VAT: Law 37/1992, articles 13 (what counts as new), 83 (base of an
//!   import), 90 (21 %) and 91.Uno.4 (10 %, collectors' pieces).
//! - Registration tax: Law 38/1992, articles 69 and 70; the regions'
//!   own rates as the tax agency lists them.
//! - Official values: Order HAC/1501/2025 (for 2026): table price times
//!   a percentage by age, over 1 plus the tax rates.

use crate::i18n::nt;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// When the rules below were last read at their source.
pub const CHECKED: &str = "2026-12-29";

pub const TARIC: &str = "https://ec.europa.eu/taxation_customs/dds2/taric/taric_consultation.jsp?Lang=en";
pub const US_DUTY: &str = "https://eur-lex.europa.eu/eli/reg/2026/1455/oj/eng";
pub const VAT_LAW: &str = "https://www.boe.es/buscar/act.php?id=BOE-A-1992-28740";
pub const RATES: &str = "https://sede.agenciatributaria.gob.es/Sede/vehiculos-embarcaciones/primera-matriculacion-medios-transporte/son-tipos-impuesto-aplicar-caso/tipos-impositivos.html";
pub const VALUES: &str = "https://www.boe.es/diario_boe/txt.php?id=BOE-A-2025-26357";

const VAT: f64 = 21.0;

/// Where a car is bought.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Spain,
    #[default]
    Eu,
    Us,
    Uk,
    Japan,
    Switzerland,
    Korea,
    Canada,
    Other,
}

impl Place {
    pub const ALL: [Place; 9] = [
        Place::Spain,
        Place::Eu,
        Place::Us,
        Place::Uk,
        Place::Japan,
        Place::Switzerland,
        Place::Korea,
        Place::Canada,
        Place::Other,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Place::Spain => nt!("Spain"),
            Place::Eu => nt!("European Union"),
            Place::Us => nt!("United States"),
            Place::Uk => nt!("United Kingdom"),
            Place::Japan => nt!("Japan"),
            Place::Switzerland => nt!("Switzerland"),
            Place::Korea => nt!("South Korea"),
            Place::Canada => nt!("Canada"),
            Place::Other => nt!("Other country"),
        }
    }

    pub fn in_eu(self) -> bool {
        matches!(self, Place::Spain | Place::Eu)
    }

    /// A car made there, with proof, pays no duty.
    pub fn has_preference(self) -> bool {
        !self.in_eu() && self != Place::Other
    }
}

/// What's known of the car's official CO₂ figure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Co2 {
    Known,
    /// It had to be measured and there's no paper to show it.
    #[default]
    Unproven,
    /// Too old for the measurement to have been required.
    NeverRequired,
}

/// The regions of the mainland and the Balearics, with the rates that
/// differ from the State's: 160–199 g/km, from 200 g/km, not measured.
type Rates = (f64, f64, f64);
const STATE: Rates = (9.75, 14.75, 12.0);
pub const REGIONS: [(&str, Rates); 16] = [
    ("Andalucía", STATE),
    ("Aragón", STATE),
    ("Asturias", (9.75, 16.0, 12.0)),
    ("Cantabria", (9.75, 15.0, 12.0)),
    ("Castilla y León", STATE),
    ("Castilla-La Mancha", STATE),
    ("Cataluña", (9.75, 16.0, 12.0)),
    ("Comunitat Valenciana", (9.75, 16.0, 12.0)),
    ("Extremadura", STATE),
    ("Galicia", STATE),
    ("Illes Balears", (9.75, 16.0, 12.0)),
    ("La Rioja", STATE),
    ("Madrid", STATE),
    ("Murcia", (9.75, 15.9, 12.0)),
    ("Navarra", STATE),
    ("País Vasco", STATE),
];

/// Share of the table price left by age: up to 1 year, up to 2…
const LEFT: [f64; 13] = [
    100.0, 84.0, 67.0, 56.0, 47.0, 39.0, 34.0, 28.0, 24.0, 19.0, 17.0, 13.0, 10.0,
];

/// Everything the sum needs, in euros.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Input {
    pub price: f64,
    /// Transport and insurance.
    pub transport: f64,
    /// Approval, inspection, plates, agent.
    pub paperwork: f64,
    pub from: Place,
    /// Made in the country it's bought in, with proof.
    pub made_there: bool,
    /// A collectors' piece for customs (heading 9705).
    pub collector: bool,
    pub first: Option<Date>,
    pub km: Option<f64>,
    pub co2: Co2,
    pub grams: f64,
    pub region: String,
    /// The car's price as new in the official table, if it's there.
    pub table: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Price,
    Transport,
    Duty,
    Vat,
    Registration,
    Paperwork,
}

impl What {
    pub fn name(self) -> &'static str {
        match self {
            What::Price => nt!("Price paid"),
            What::Transport => nt!("Transport and insurance"),
            What::Duty => nt!("Customs duty"),
            What::Vat => nt!("VAT"),
            What::Registration => nt!("Registration tax"),
            What::Paperwork => nt!("Approval and plates"),
        }
    }
}

/// One line of the sum.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub what: What,
    pub amount: f64,
    /// For a tax: what it's charged on and the rate, in percent.
    pub tax: Option<(f64, f64)>,
    /// The rule: its short name and where to read it.
    pub source: Option<(&'static str, &'static str)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cost {
    pub lines: Vec<Line>,
    pub total: f64,
    /// What to know about this particular case.
    pub notes: Vec<&'static str>,
}

/// New for VAT: under six months since it was first registered, or no
/// more than 6,000 km. Either is enough, however old the car.
pub fn is_new(first: Option<Date>, km: Option<f64>, today: Date) -> bool {
    use jiff::ToSpan;
    let young = first.is_some_and(|d| d.checked_add(6.months()).is_ok_and(|end| today < end));
    young || km.is_some_and(|k| k <= 6000.0)
}

/// Whole years started since `first`, as the table counts them, and the
/// percentage of the price that's left.
fn left(first: Date, today: Date) -> f64 {
    use jiff::ToSpan;
    let passed = (1..LEFT.len() as i32)
        .take_while(|&y| first.checked_add(y.years()).is_ok_and(|d| d < today))
        .count();
    LEFT[passed]
}

fn registration_rate(i: &Input) -> f64 {
    let (third, fourth, fifth) = REGIONS.iter().find(|(n, _)| *n == i.region).map_or(STATE, |r| r.1);
    match i.co2 {
        Co2::Unproven => fourth,
        Co2::NeverRequired => fifth,
        Co2::Known if i.grams <= 120.0 => 0.0,
        Co2::Known if i.grams < 160.0 => 4.75,
        Co2::Known if i.grams < 200.0 => third,
        Co2::Known => fourth,
    }
}

pub fn cost(i: &Input, today: Date) -> Cost {
    let mut lines = Vec::new();
    let mut notes = Vec::new();
    let plain = |what, amount| Line {
        what,
        amount,
        tax: None,
        source: None,
    };
    let charged = |what, base: f64, rate: f64, source| Line {
        what,
        amount: base * rate / 100.0,
        tax: Some((base, rate)),
        source: Some(source),
    };
    let new = is_new(i.first, i.km, today);
    // The US cars' 0 % has an end date; the others' agreements don't.
    let us_free = today <= jiff::civil::date(2029, 12, 31);
    let made_there = i.made_there && i.from.has_preference() && (i.from != Place::Us || us_free);
    lines.push(plain(What::Price, i.price));
    lines.push(plain(What::Transport, i.transport));

    // The base the registration tax takes for a new car: that of VAT.
    let mut vat_base = i.price;
    if !i.from.in_eu() {
        let value = i.price + i.transport;
        let (rate, source) = if i.collector {
            (0.0, ("TARIC 9705", TARIC))
        } else if made_there && i.from == Place::Us {
            (0.0, ("(EU) 2026/1455", US_DUTY))
        } else if made_there {
            (0.0, ("TARIC 8703", TARIC))
        } else {
            (10.0, ("TARIC 8703", TARIC))
        };
        let duty = charged(What::Duty, value, rate, source);
        vat_base = value + duty.amount;
        lines.push(duty);
        let vat = if i.collector { 10.0 } else { VAT };
        lines.push(charged(What::Vat, vat_base, vat, ("Ley 37/1992", VAT_LAW)));
        if i.collector {
            notes.push(nt!(
                "Customs decides whether it is a collectors' piece: at least 30 years old, in its original state, no longer made and of historical interest."
            ));
        } else if made_there {
            notes.push(nt!(
                "No duty only with proof of origin. A European car bought there pays the 10 %."
            ));
        }
    } else if i.from == Place::Eu {
        if new {
            lines.push(charged(What::Vat, i.price, VAT, ("Ley 37/1992", VAT_LAW)));
            notes.push(nt!(
                "New for VAT: under 6 months old or up to 6,000 km. VAT is paid in Spain, so enter the price without the other country's VAT."
            ));
        } else {
            notes.push(nt!(
                "Bought from a private seller, your region may also ask for transfer tax. It isn't in this sum."
            ));
        }
    }

    if i.from != Place::Spain {
        let rate = registration_rate(i);
        let base = if new {
            vat_base
        } else if let (Some(table), Some(first)) = (i.table, i.first) {
            notes.push(nt!(
                "Official value from the 2026 table, less today's VAT and registration rates; those of the year it was first registered may apply instead."
            ));
            table * left(first, today) / 100.0 / (1.0 + (VAT + rate) / 100.0)
        } else {
            notes.push(nt!(
                "Registration tax worked out on the price paid. With the first registration date and the official table's price it is usually more exact."
            ));
            i.price
        };
        lines.push(charged(What::Registration, base, rate, ("Agencia Tributaria", RATES)));
        if i.co2 == Co2::NeverRequired {
            notes.push(nt!(
                "Ask the tax agency whether its CO₂ had to be measured: if so and it can't be shown, the highest rate applies."
            ));
        }
        if matches!(i.region.as_str(), "Navarra" | "País Vasco") {
            notes.push(nt!(
                "This region has its own tax office: the State's rate is used here, check it there."
            ));
        }
    }
    lines.push(plain(What::Paperwork, i.paperwork));
    if today.year() > 2026 {
        notes.push(nt!("These are the 2026 rules: check what changed since."));
    }
    Cost {
        total: lines.iter().map(|l| l.amount).sum(),
        lines,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Date = jiff::civil::date(2026, 12, 29);

    fn us() -> Input {
        Input {
            price: 50_000.0,
            transport: 3_000.0,
            paperwork: 1_000.0,
            from: Place::Us,
            first: Some(jiff::civil::date(1990, 5, 1)),
            km: Some(80_000.0),
            co2: Co2::NeverRequired,
            region: "Madrid".into(),
            ..Input::default()
        }
    }

    fn line(c: &Cost, w: What) -> f64 {
        let l = c.lines.iter().find(|l| l.what == w);
        l.map_or(f64::NAN, |l| (l.amount * 100.0).round() / 100.0)
    }

    #[test]
    fn a_car_from_outside_pays_duty_then_vat_on_top() {
        let c = cost(&us(), TODAY);
        assert_eq!(line(&c, What::Duty), 5_300.0);
        assert_eq!(line(&c, What::Vat), 12_243.0, "21 % of 58,300");
        assert_eq!(line(&c, What::Registration), 6_000.0, "12 % of the price");
        assert_eq!(c.total, 77_543.0);
    }

    #[test]
    fn made_there_or_a_collectors_piece_pays_no_duty() {
        let made = Input {
            made_there: true,
            ..us()
        };
        let c = cost(&made, TODAY);
        assert_eq!((line(&c, What::Duty), line(&c, What::Vat)), (0.0, 11_130.0));
        // No agreement, so where it was made changes nothing.
        let elsewhere = Input {
            from: Place::Other,
            ..made.clone()
        };
        let later = cost(&made, jiff::civil::date(2030, 1, 1));
        assert_eq!(line(&later, What::Duty), 5_300.0, "the US rule ended");
        assert_eq!(line(&cost(&elsewhere, TODAY), What::Duty), 5_300.0);
        let piece = Input {
            collector: true,
            ..us()
        };
        let c = cost(&piece, TODAY);
        assert_eq!((line(&c, What::Duty), line(&c, What::Vat)), (0.0, 5_300.0));
    }

    #[test]
    fn inside_the_eu_only_a_new_car_pays_vat_here() {
        let used = Input {
            from: Place::Eu,
            ..us()
        };
        let c = cost(&used, TODAY);
        assert!(line(&c, What::Vat).is_nan() && line(&c, What::Duty).is_nan());
        // An old car with few kilometres is new for VAT.
        let few = Input {
            km: Some(6_000.0),
            ..used
        };
        assert_eq!(line(&cost(&few, TODAY), What::Vat), 10_500.0);
        assert!(!is_new(Some(jiff::civil::date(2026, 6, 29)), Some(6_001.0), TODAY));
        assert!(is_new(Some(jiff::civil::date(2026, 6, 30)), Some(6_001.0), TODAY));
        let spain = Input {
            from: Place::Spain,
            ..us()
        };
        assert_eq!(cost(&spain, TODAY).total, 54_000.0);
    }

    #[test]
    fn the_official_value_falls_with_age_and_sheds_its_taxes() {
        for (y, m, d, want) in [
            (2025, 12, 29, 100.0),
            (2025, 12, 28, 84.0),
            (2015, 1, 1, 13.0),
            (2014, 12, 28, 10.0),
            (1990, 5, 1, 10.0),
        ] {
            assert_eq!(left(jiff::civil::date(y, m, d), TODAY), want, "{y}-{m}-{d}");
        }
        let c = cost(
            &Input {
                table: Some(133_000.0),
                ..us()
            },
            TODAY,
        );
        // 13,300 over 1.33, at 12 %.
        assert_eq!(line(&c, What::Registration), 1_200.0);
    }

    #[test]
    fn the_registration_rate_follows_co2_and_region() {
        let rate = |region: &str, co2, grams| {
            registration_rate(&Input {
                region: region.into(),
                co2,
                grams,
                ..us()
            })
        };
        let known = |g| rate("Madrid", Co2::Known, g);
        assert_eq!(
            [120.0, 121.0, 159.0, 160.0, 199.0, 200.0].map(known),
            [0.0, 4.75, 4.75, 9.75, 9.75, 14.75]
        );
        assert_eq!(rate("Murcia", Co2::Unproven, 0.0), 15.9);
        assert_eq!(rate("Cataluña", Co2::Known, 250.0), 16.0);
        assert_eq!(rate("Asturias", Co2::NeverRequired, 0.0), 12.0);
    }
}
