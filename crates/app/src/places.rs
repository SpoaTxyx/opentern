//! What search finds besides symbols: every screen Home lists, Settings'
//! pages, the macro boards' figures and the world board's markets, by
//! their name in the interface's language or in English. The names come
//! from where each is defined, so a new screen is found with no entry here.

use crate::app::App;
use crate::home::Link;
use crate::i18n::tr;
use crate::icons::ph;
use crate::research::company_page::View as CompanyView;
use crate::research::specs::Board;
use crate::settings::Cat;

#[derive(Clone)]
pub enum To {
    Link(Link),
    Settings(Cat),
    /// A macro figure's chart.
    Series(&'static str),
    /// A market of the world board, by its id.
    Market(&'static str),
    /// A company's accounts, by ticker.
    Company(String),
}

#[derive(Clone)]
pub struct Place {
    pub name: String,
    /// Where it is: the card, or the board and its group.
    pub under: String,
    pub icon: &'static str,
    pub to: To,
    /// The folded words it's found by.
    words: Vec<String>,
}

/// Other words people look for a thing by, in English and Spanish: what
/// its own name (in English) contains, and the words.
const ALSO: &[(&str, &str)] = &[
    ("CPI", "inflation inflacion precios"),
    ("nemploy", "paro desempleo jobless"),
    ("Brent", "petroleo oil crudo"),
    ("WTI", "petroleo oil crudo"),
    ("Yield curves", "bonos bonds treasury"),
    ("Portfolio", "inversiones holdings"),
    ("Accounts", "balance resultados beneficios earnings"),
    ("Executives", "insiders"),
    ("Calendar", "agenda"),
    ("Data providers", "claves clave api keys"),
    ("General", "idioma tema apariencia language theme"),
    ("Export and import", "copia backup"),
];

/// Lower case without accents, so "inflacion" finds "Inflación".
pub fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn split(s: &str) -> impl Iterator<Item = String> {
    fold(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>()
        .into_iter()
}

impl Place {
    /// `english` is the name's and the place's key.
    fn new(name: String, under: String, english: &str, icon: &'static str, to: To) -> Place {
        let also = ALSO.iter().filter(|a| english.contains(a.0)).map(|a| a.1);
        let mut words: Vec<String> = [name.as_str(), under.as_str(), english]
            .into_iter()
            .chain(also)
            .flat_map(split)
            .collect();
        words.sort();
        words.dedup();
        Place {
            name,
            under,
            icon,
            to,
            words,
        }
    }

    pub fn company(name: &str, ticker: String) -> Place {
        Place::new(
            name.to_string(),
            format!("{} · {ticker}", tr("Accounts")),
            "",
            ph::RECEIPT,
            To::Company(ticker),
        )
    }
}

/// How well `p` answers the folded query (lower is better), if it does:
/// every word typed has to begin one of its words.
fn rank(p: &Place, q: &str) -> Option<u8> {
    // Chinese and Japanese don't put spaces between words.
    let within = !q.is_ascii();
    let has = |w: &str| p.words.iter().any(|x| x.starts_with(w) || (within && x.contains(w)));
    let mut typed = split(q).peekable();
    typed.peek()?;
    if !typed.all(|w| has(&w)) {
        return None;
    }
    let name = fold(&p.name);
    let figure = u8::from(matches!(p.to, To::Series(_)));
    Some(if name == q {
        0
    } else if name.starts_with(q) {
        1 + figure
    } else {
        3 + figure
    })
}

/// Most of them shown for a query.
const MOST: usize = 12;

/// The places that answer `query`, best first.
pub fn find<'a>(all: &'a [Place], query: &str) -> Vec<&'a Place> {
    let q = fold(query.trim());
    if q.is_ascii() && q.len() < 2 {
        return Vec::new();
    }
    let mut hits: Vec<(u8, &Place)> = all.iter().filter_map(|p| Some((rank(p, &q)?, p))).collect();
    hits.sort_by_key(|h| h.0);
    hits.into_iter().take(MOST).map(|h| h.1).collect()
}

/// Whether the query is a whole word of the place's name.
pub fn says(p: &Place, query: &str) -> bool {
    let q = fold(query.trim());
    split(&p.name).any(|w| w == q)
}

/// Whether the query begins a word of `text`.
pub fn begins_word(text: &str, query: &str) -> bool {
    let q = fold(query.trim());
    fold(text)
        .match_indices(&q)
        .any(|(i, _)| !q.is_empty() && !fold(text)[..i].ends_with(char::is_alphanumeric))
}

/// Whether the query is the place's whole name.
pub fn named(p: &Place, query: &str) -> bool {
    fold(&p.name) == fold(query.trim())
}

impl App {
    /// Everything there is to find, in the language in use.
    pub(crate) fn places(&self) -> Vec<Place> {
        let mut out: Vec<Place> = Vec::new();
        for g in self.home_links() {
            for (name, link) in g.rows {
                // Listed on two cards: once here.
                if !out.iter().any(|p| p.name == name) {
                    let english = link.english();
                    out.push(Place::new(name, g.title.to_string(), english, g.icon, To::Link(link)));
                }
            }
        }
        // Home has one row for all of Settings, and one for the providers.
        for c in Cat::ALL.into_iter().filter(|c| *c != Cat::Providers) {
            out.push(Place::new(
                tr(c.title()).to_string(),
                tr("Settings").to_string(),
                c.title(),
                c.icon(),
                To::Settings(c),
            ));
        }
        for (class, id, name) in opentern_data::world::LIST {
            out.push(Place::new(
                tr(name).to_string(),
                tr(class.label()).to_string(),
                name,
                ph::CHART_LINE_UP,
                To::Market(id),
            ));
        }
        for b in Board::ALL {
            for g in b.groups() {
                for r in g.rows {
                    out.push(Place::new(
                        tr(r.name).to_string(),
                        format!("{} · {}", tr(b.label()), tr(g.name)),
                        &format!("{} {} {}", r.name, b.label(), g.name),
                        ph::CHART_LINE,
                        To::Series(r.id),
                    ));
                }
            }
        }
        out
    }

    pub(crate) fn open_place(&mut self, ctx: &egui::Context, to: To) {
        // Settings covers whatever is opened behind it.
        if !matches!(to, To::Settings(_)) {
            self.settings = None;
        }
        match to {
            To::Link(l) => self.follow(l),
            To::Settings(c) => self.show_settings(c),
            To::Series(id) => self.open_series(id),
            To::Market(id) => {
                let known = self
                    .front
                    .world
                    .as_ref()
                    .and_then(|w| w.row(id))
                    .map(|r| r.symbol.clone());
                self.open_symbol_synced(known.unwrap_or_else(|| opentern_core::Symbol::bare(id)));
            }
            To::Company(ticker) => {
                self.follow(Link::Company(CompanyView::Accounts));
                self.load_company(ctx, &ticker);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Driver;

    fn first(all: &[Place], q: &str) -> String {
        find(all, q).first().map(|p| p.name.clone()).unwrap_or_default()
    }

    #[test]
    fn finds_screens_figures_and_settings_in_both_languages() {
        let d = Driver::new("places");
        let en = d.app.places();
        assert_eq!(first(&en, "HEATMAP"), "Heatmap");
        assert_eq!(first(&en, "gold"), "Gold");
        let spain = find(&en, "inflation spain");
        assert!(!spain.is_empty() && spain.iter().all(|p| p.under.contains("Spain")));
        assert!(begins_word("Banco Santander, S.A.", "SANT") && !begins_word("Clorox", "ORO"));
        assert!(find(&en, "x").is_empty() && find(&en, "zzqx").is_empty());

        crate::i18n::set(crate::i18n::Lang::Spanish);
        let es = d.app.places();
        assert_eq!(first(&es, "CARTERA"), "Cartera");
        assert_eq!(first(&es, "calendario"), "Calendario");
        assert_eq!(first(&es, "ORO"), "Oro");
        // Without the accent, by another word, and still in English.
        assert!(find(&es, "inflacion espana").iter().any(|p| p.name.contains("IPC")));
        assert!(
            find(&es, "idioma")
                .iter()
                .any(|p| matches!(p.to, To::Settings(Cat::General)))
        );
        assert!(find(&es, "heatmap").iter().any(|p| p.name == "Mapa de calor"));
    }

    #[test]
    fn search_leads_to_screens_figures_and_accounts() {
        use crate::dialogs::{Modal, SymbolSearch};
        use crate::research::Page;
        let ctrl_k = |d: &mut Driver| {
            d.frame(vec![egui::Event::Key {
                key: egui::Key::K,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }]);
        };
        let ask = |d: &mut Driver, q: &str| {
            d.app.modal = Some(Modal::Symbol(SymbolSearch::new(q)));
            d.frame(vec![]);
            d.wait(|a| matches!(&a.modal, Some(Modal::Symbol(s)) if s.got == s.seq));
        };
        let mut d = Driver::new("places-open");
        ctrl_k(&mut d);
        assert!(matches!(d.app.modal, Some(Modal::Symbol(_))));
        d.app.modal = None;

        ask(&mut d, "HEATMAP");
        d.key(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(d.app.modal.is_none());
        assert!(d.app.research.page == Page::Map && d.app.overview_open());

        // From Settings too, and to one of its pages.
        d.app.show_settings(Cat::General);
        ctrl_k(&mut d);
        assert!(matches!(d.app.modal, Some(Modal::Symbol(_))));
        ask(&mut d, "KEYBOARD SHORTCUTS");
        d.key(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(d.app.settings.as_ref().is_some_and(|s| s.cat == Cat::Shortcuts));

        ask(&mut d, "UNEMPLOYMENT RATE SPAIN");
        d.key(egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(d.app.chart.symbol.id, "ESTAT:UNEMP_ES");
        assert!(d.app.settings.is_none());

        // A ticker still opens its chart, with its accounts a row below.
        ask(&mut d, "AAPL");
        assert!(d.texts().iter().any(|t| t == "Accounts · AAPL"));
        d.key(egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(d.app.chart.symbol.ticker(), "AAPL");
        ask(&mut d, "AAPL");
        d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        d.key(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(d.app.research.page == Page::Company);

        // Adding to a list finds symbols only.
        let mut adding = SymbolSearch::adding();
        adding.query = "HEATMAP".into();
        d.app.modal = Some(Modal::Symbol(adding));
        d.frame(vec![]);
        let texts = d.texts();
        let dialog = &texts[texts.iter().rposition(|t| t == "Add to watchlist").unwrap()..];
        assert!(!dialog.iter().any(|t| t == "Heatmap"), "{dialog:?}");
    }
}
