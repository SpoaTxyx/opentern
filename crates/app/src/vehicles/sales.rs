//! Sales of special cars the user writes down: what, where, when, for
//! how much and where it was seen. Kept in the workspace, never sent.

use super::cost::Place;
use crate::i18n::nt;
use jiff::civil::Date;
use opentern_data::history::History;
use serde::{Deserialize, Serialize};

pub const CURRENCIES: [&str; 7] = ["EUR", "USD", "GBP", "JPY", "CHF", "CAD", "AUD"];

/// An asking price is never mixed with a sale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Auction,
    Sold,
    Asking,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Auction, Kind::Sold, Kind::Asking];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Auction => nt!("Auction"),
            Kind::Sold => nt!("Private sale"),
            Kind::Asking => nt!("Asking price"),
        }
    }
}

/// A day as `2026-12-29`.
mod day {
    use jiff::civil::Date;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(d: &Date, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(d)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Date, D::Error> {
        String::deserialize(d)?.parse().map_err(D::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sale {
    pub car: String,
    pub place: Place,
    pub kind: Kind,
    #[serde(with = "day")]
    pub date: Date,
    pub price: f64,
    pub currency: String,
    /// In euros, at the ECB's rate of that day.
    pub eur: f64,
    #[serde(default)]
    pub km: Option<f64>,
    #[serde(default)]
    pub link: String,
}

/// The ECB's daily rates, as stored: units of each currency per euro.
#[derive(Clone, Debug, Default)]
pub struct Rates(pub Vec<(&'static str, Vec<(String, f64)>)>);

impl Rates {
    pub fn read(path: &std::path::Path) -> Rates {
        let Ok(h) = History::open_at(path) else {
            return Rates::default();
        };
        Rates(
            CURRENCIES[1..]
                .iter()
                .map(|c| {
                    // The ECB quotes the dollar as EURUSD, like the rest.
                    let all = h.observations(&format!("ECB:EUR{c}"));
                    (*c, all.into_iter().map(|o| (o.date, o.value)).collect())
                })
                .collect(),
        )
    }

    /// The rate in force on `on`, and its day: the last one published by
    /// then, at most ten days before.
    pub fn at(&self, currency: &str, on: Date) -> Option<(f64, String)> {
        use jiff::ToSpan;
        if currency == "EUR" {
            return Some((1.0, on.to_string()));
        }
        let all = &self.0.iter().find(|(c, _)| *c == currency)?.1;
        let day = on.to_string();
        let i = all.partition_point(|(d, _)| *d <= day);
        let (d, rate) = all.get(i.checked_sub(1)?)?;
        let oldest = on.checked_sub(10.days()).ok()?.to_string();
        (*d >= oldest && *rate > 0.0).then(|| (*rate, d.clone()))
    }
}

/// `45.000`, `45,000`, `45 000,50` or `45000.5`: a lone separator with
/// three digits after it groups thousands, as people write prices.
pub fn amount(text: &str) -> Option<f64> {
    let s: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '€' | '$' | '£' | '¥' | '\''))
        .collect();
    let last = s.rfind(['.', ',']);
    let plain = match last {
        None => s,
        Some(at) => {
            let mark = s.as_bytes()[at];
            let other = if mark == b'.' { ',' } else { '.' };
            let grouped = !s.contains(other) && (s.len() - at - 1 == 3 || s.bytes().filter(|b| *b == mark).count() > 1);
            let (whole, part) = if grouped {
                (s.as_str(), "")
            } else {
                (&s[..at], &s[at + 1..])
            };
            format!("{}.{part}", whole.replace(['.', ','], ""))
        }
    };
    plain.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

pub fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    (n > 0).then(|| (v[(n - 1) / 2] + v[n / 2]) / 2.0)
}

/// Real sales in euros, in Spain and elsewhere.
pub fn split<'a>(sales: impl IntoIterator<Item = &'a Sale>) -> (Vec<f64>, Vec<f64>) {
    let (here, away): (Vec<&Sale>, Vec<&Sale>) = sales
        .into_iter()
        .filter(|s| s.kind != Kind::Asking)
        .partition(|s| s.place == Place::Spain);
    let eur = |v: Vec<&Sale>| v.iter().map(|s| s.eur).collect();
    (eur(here), eur(away))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_are_read_as_people_write_them() {
        for (text, want) in [
            ("45000", 45_000.0),
            ("45.000", 45_000.0),
            ("45,000", 45_000.0),
            ("1.250.000 €", 1_250_000.0),
            ("45.000,50", 45_000.5),
            ("$45,000.50", 45_000.5),
            ("45000,5", 45_000.5),
            ("0", 0.0),
        ] {
            assert_eq!(amount(text), Some(want), "{text}");
        }
        for bad in ["", "abc", "-5", "1e999", "."] {
            assert_eq!(amount(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_rate_is_the_last_one_published_by_that_day() {
        let r = Rates(vec![(
            "USD",
            vec![("2026-12-18".into(), 1.10), ("2026-12-21".into(), 1.20)],
        )]);
        let at = |d: &str| r.at("USD", d.parse().unwrap()).map(|x| x.0);
        assert_eq!(at("2026-12-20"), Some(1.10), "the weekend takes Friday's");
        assert_eq!(at("2026-12-21"), Some(1.20));
        assert_eq!(at("2026-12-01"), None, "none yet");
        assert_eq!(at("2027-01-15"), None, "too old to use");
        assert_eq!(r.at("GBP", "2026-12-21".parse().unwrap()), None);
    }

    #[test]
    fn asking_prices_stay_out_of_the_medians() {
        let sale = |place, kind, eur| Sale {
            car: "x".into(),
            place,
            kind,
            date: "2026-01-01".parse().unwrap(),
            price: eur,
            currency: "EUR".into(),
            eur,
            km: None,
            link: String::new(),
        };
        let all = [
            sale(Place::Spain, Kind::Sold, 100.0),
            sale(Place::Spain, Kind::Asking, 900.0),
            sale(Place::Us, Kind::Auction, 60.0),
            sale(Place::Eu, Kind::Auction, 80.0),
        ];
        let (here, away) = split(&all);
        assert_eq!((median(here), median(away)), (Some(100.0), Some(70.0)));
        assert_eq!(median(Vec::new()), None);
    }
}
