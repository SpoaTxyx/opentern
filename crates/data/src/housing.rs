//! House prices and rents by place: Spain's regions and
//! provinces, and US states and large metropolitan areas.
//! Sources, formats and terms checked 2026-12-29:
//!
//! - INE house price index (IPV), sale prices, quarterly,
//!   by region: table 80270 (base 2025). The older table
//!   25171 (base 2015) still answers but stopped at 2025 Q4.
//! - INE rental index (IPVA), yearly, by province: table
//!   59059. The Basque Country and Navarre are not in it.
//! - Housing ministry (MIVAU) appraised value, €/m²,
//!   quarterly, by province. These are appraisals, not sale
//!   prices; the file writes 0 where there is no figure.
//! - FHFA purchase-only index, quarterly, seasonally
//!   adjusted, by state and for the 100 largest metros.
//!
//! No key anywhere. Each feed is one file carrying every
//! place, asked for at most every three days: INE answers a
//! table without `nult` with an empty redirect, so it is
//! always sent.
//!
//! Licence: INE and MIVAU publish for reuse with
//! attribution (CC BY 4.0); FHFA data is a US government
//! work. Local storage and export are allowed citing them.
//!
//! Privacy: each source receives the user's IP. Nothing
//! else leaves the computer.

use crate::europe;
use crate::fred::Observation;
use crate::provider::{self, Error, Result, Shared};
use std::collections::HashMap;
use std::sync::LazyLock;

/// One downloaded file, and the group of places it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feed {
    /// Sale price index by Spanish region (INE IPV).
    Regions,
    /// Appraised €/m² by Spanish province (MIVAU).
    Appraised,
    /// Rental index by Spanish province (INE IPVA).
    Rent,
    /// Purchase-only index by US state (FHFA).
    States,
    /// Purchase-only index by large US metro (FHFA).
    Metros,
}

impl Feed {
    pub const ALL: [Feed; 5] = [Feed::Regions, Feed::Appraised, Feed::Rent, Feed::States, Feed::Metros];

    pub fn url(self) -> &'static str {
        match self {
            Feed::Regions => "https://servicios.ine.es/wstempus/js/ES/DATOS_TABLA/80270?nult=400",
            Feed::Rent => "https://servicios.ine.es/wstempus/js/ES/DATOS_TABLA/59059?nult=400",
            Feed::Appraised => "https://cdn.mivau.gob.es/portal-web-mivau/Datos_MIVAU/CSV/VDP006_01.csv",
            Feed::States => "https://www.fhfa.gov/hpi/download/quarterly_datasets/hpi_po_state.txt",
            Feed::Metros => "https://www.fhfa.gov/hpi/download/quarterly_datasets/hpi_po_metro.txt",
        }
    }

    /// The source's id in the catalogue and the sync log.
    pub fn source_id(self) -> &'static str {
        match self {
            Feed::Regions | Feed::Rent => "ine",
            Feed::Appraised => "mivau",
            Feed::States | Feed::Metros => "fhfa",
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Feed::Regions | Feed::Rent => "INE (Spain)",
            Feed::Appraised => "MIVAU (Spain)",
            Feed::States | Feed::Metros => "FHFA (US)",
        }
    }

    pub fn licence(self) -> &'static str {
        match self {
            Feed::Regions | Feed::Rent => {
                "Free reuse citing the source (CC BY 4.0): Source: INE (Instituto Nacional de Estadística)."
            }
            Feed::Appraised => {
                "Free reuse citing the source (CC BY 4.0): Source: Ministerio de Vivienda y Agenda Urbana (MIVAU)."
            }
            Feed::States | Feed::Metros => {
                "US government work, free use citing the source: Source: Federal Housing Finance Agency (FHFA), House Price Index."
            }
        }
    }

    pub fn units(self) -> &'static str {
        match self {
            Feed::Regions => "index, 2025 = 100",
            Feed::Appraised => "euros per square metre",
            Feed::Rent => "index, 2015 = 100",
            Feed::States | Feed::Metros => "index, 1991 Q1 = 100",
        }
    }

    pub fn frequency(self) -> &'static str {
        match self {
            Feed::Rent => "annual",
            _ => "quarterly",
        }
    }

    pub fn adjusted(self) -> bool {
        matches!(self, Feed::States | Feed::Metros)
    }

    pub fn category(self) -> &'static str {
        match self {
            Feed::Regions | Feed::Appraised | Feed::Rent => "Real estate · Spain",
            Feed::States | Feed::Metros => "Real estate · United States",
        }
    }

    fn note(self) -> &'static str {
        match self {
            Feed::Regions => {
                "Sale prices, all dwellings (IPV, table 80270), quarterly, not seasonally adjusted. An index compares a place with itself over time, not places with each other. Spanish: precio de la vivienda."
            }
            Feed::Appraised => {
                "Average appraised value of unsubsidised housing, quarterly. An appraisal, not a sale price. Spanish: valor tasado de la vivienda."
            }
            Feed::Rent => {
                "Rents of main residences from tax data (IPVA, table 59059), yearly and published long after the year ends. Spanish: precio del alquiler."
            }
            Feed::States => {
                "Purchase-only repeat-sales index of homes with conforming mortgages, seasonally adjusted, quarterly. An index compares a place with itself over time, not places with each other."
            }
            Feed::Metros => {
                "Purchase-only repeat-sales index, seasonally adjusted, quarterly, for the 100 largest metropolitan areas and divisions. An index compares a place with itself over time, not places with each other."
            }
        }
    }
}

/// One place's series. The national house price index is
/// `INE:HPI`, in the Europe catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`INE:IPV_MADRID`).
    pub id: String,
    pub name: String,
    pub place: &'static str,
    pub feed: Feed,
    pub note: &'static str,
    /// How the source's file names it.
    code: &'static str,
}

/// Region id, name and the source's series code.
const REGIONS: &[(&str, &str, &str)] = &[
    ("ANDALUCIA", "Andalucía", "IPV1623"),
    ("ARAGON", "Aragón", "IPV1638"),
    ("ASTURIAS", "Asturias", "IPV1653"),
    ("ILLES_BALEARS", "Illes Balears", "IPV1668"),
    ("CANARIAS", "Canarias", "IPV1534"),
    ("CANTABRIA", "Cantabria", "IPV1549"),
    ("CASTILLA_Y_LEON", "Castilla y León", "IPV1564"),
    ("CASTILLA_LA_MANCHA", "Castilla-La Mancha", "IPV1579"),
    ("CATALUNA", "Cataluña", "IPV1594"),
    ("COMUNITAT_VALENCIANA", "Comunitat Valenciana", "IPV1392"),
    ("EXTREMADURA", "Extremadura", "IPV1407"),
    ("GALICIA", "Galicia", "IPV1422"),
    ("MADRID", "Madrid", "IPV1437"),
    ("MURCIA", "Murcia", "IPV1452"),
    ("NAVARRA", "Navarra", "IPV1467"),
    ("PAIS_VASCO", "País Vasco", "IPV1482"),
    ("LA_RIOJA", "La Rioja", "IPV1497"),
    ("CEUTA", "Ceuta", "IPV1512"),
    ("MELILLA", "Melilla", "IPV1517"),
];
/// Official province code, id, name and rental series code
/// (empty where the INE publishes none).
const PROVINCES: &[(&str, &str, &str, &str)] = &[
    ("01", "ARABA", "Araba/Álava", ""),
    ("02", "ALBACETE", "Albacete", "IPVA5376"),
    ("03", "ALICANTE", "Alicante/Alacant", "IPVA5373"),
    ("04", "ALMERIA", "Almería", "IPVA5370"),
    ("05", "AVILA", "Ávila", "IPVA5367"),
    ("06", "BADAJOZ", "Badajoz", "IPVA5364"),
    ("07", "ILLES_BALEARS", "Illes Balears", "IPVA5361"),
    ("08", "BARCELONA", "Barcelona", "IPVA5358"),
    ("09", "BURGOS", "Burgos", "IPVA5355"),
    ("10", "CACERES", "Cáceres", "IPVA5352"),
    ("11", "CADIZ", "Cádiz", "IPVA5349"),
    ("12", "CASTELLON", "Castellón/Castelló", "IPVA5346"),
    ("13", "CIUDAD_REAL", "Ciudad Real", "IPVA5343"),
    ("14", "CORDOBA", "Córdoba", "IPVA5340"),
    ("15", "A_CORUNA", "A Coruña", "IPVA5337"),
    ("16", "CUENCA", "Cuenca", "IPVA5334"),
    ("17", "GIRONA", "Girona", "IPVA5331"),
    ("18", "GRANADA", "Granada", "IPVA5328"),
    ("19", "GUADALAJARA", "Guadalajara", "IPVA5325"),
    ("20", "GIPUZKOA", "Gipuzkoa", ""),
    ("21", "HUELVA", "Huelva", "IPVA5322"),
    ("22", "HUESCA", "Huesca", "IPVA5319"),
    ("23", "JAEN", "Jaén", "IPVA5316"),
    ("24", "LEON", "León", "IPVA5313"),
    ("25", "LLEIDA", "Lleida", "IPVA5310"),
    ("26", "LA_RIOJA", "La Rioja", "IPVA5307"),
    ("27", "LUGO", "Lugo", "IPVA5304"),
    ("28", "MADRID", "Madrid", "IPVA5301"),
    ("29", "MALAGA", "Málaga", "IPVA5298"),
    ("30", "MURCIA", "Murcia", "IPVA5295"),
    ("31", "NAVARRA", "Navarra", ""),
    ("32", "OURENSE", "Ourense", "IPVA5292"),
    ("33", "ASTURIAS", "Asturias", "IPVA5289"),
    ("34", "PALENCIA", "Palencia", "IPVA5286"),
    ("35", "LAS_PALMAS", "Las Palmas", "IPVA5283"),
    ("36", "PONTEVEDRA", "Pontevedra", "IPVA5280"),
    ("37", "SALAMANCA", "Salamanca", "IPVA5277"),
    ("38", "SANTA_CRUZ_DE_TENERIFE", "Santa Cruz de Tenerife", "IPVA5274"),
    ("39", "CANTABRIA", "Cantabria", "IPVA5271"),
    ("40", "SEGOVIA", "Segovia", "IPVA5268"),
    ("41", "SEVILLA", "Sevilla", "IPVA5265"),
    ("42", "SORIA", "Soria", "IPVA5262"),
    ("43", "TARRAGONA", "Tarragona", "IPVA5259"),
    ("44", "TERUEL", "Teruel", "IPVA5256"),
    ("45", "TOLEDO", "Toledo", "IPVA5253"),
    ("46", "VALENCIA", "Valencia/València", "IPVA5250"),
    ("47", "VALLADOLID", "Valladolid", "IPVA5247"),
    ("48", "BIZKAIA", "Bizkaia", ""),
    ("49", "ZAMORA", "Zamora", "IPVA5244"),
    ("50", "ZARAGOZA", "Zaragoza", "IPVA5241"),
    ("51", "CEUTA", "Ceuta", "IPVA5238"),
    ("52", "MELILLA", "Melilla", "IPVA5235"),
];
const STATES: &[(&str, &str)] = &[
    ("AL", "Alabama"),
    ("AK", "Alaska"),
    ("AZ", "Arizona"),
    ("AR", "Arkansas"),
    ("CA", "California"),
    ("CO", "Colorado"),
    ("CT", "Connecticut"),
    ("DE", "Delaware"),
    ("DC", "District of Columbia"),
    ("FL", "Florida"),
    ("GA", "Georgia"),
    ("HI", "Hawaii"),
    ("ID", "Idaho"),
    ("IL", "Illinois"),
    ("IN", "Indiana"),
    ("IA", "Iowa"),
    ("KS", "Kansas"),
    ("KY", "Kentucky"),
    ("LA", "Louisiana"),
    ("ME", "Maine"),
    ("MD", "Maryland"),
    ("MA", "Massachusetts"),
    ("MI", "Michigan"),
    ("MN", "Minnesota"),
    ("MS", "Mississippi"),
    ("MO", "Missouri"),
    ("MT", "Montana"),
    ("NE", "Nebraska"),
    ("NV", "Nevada"),
    ("NH", "New Hampshire"),
    ("NJ", "New Jersey"),
    ("NM", "New Mexico"),
    ("NY", "New York"),
    ("NC", "North Carolina"),
    ("ND", "North Dakota"),
    ("OH", "Ohio"),
    ("OK", "Oklahoma"),
    ("OR", "Oregon"),
    ("PA", "Pennsylvania"),
    ("RI", "Rhode Island"),
    ("SC", "South Carolina"),
    ("SD", "South Dakota"),
    ("TN", "Tennessee"),
    ("TX", "Texas"),
    ("UT", "Utah"),
    ("VT", "Vermont"),
    ("VA", "Virginia"),
    ("WA", "Washington"),
    ("WV", "West Virginia"),
    ("WI", "Wisconsin"),
    ("WY", "Wyoming"),
];
/// Metropolitan area code and name.
const METROS: &[(&str, &str)] = &[
    ("10580", "Albany-Schenectady-Troy, NY"),
    ("10740", "Albuquerque, NM"),
    ("10900", "Allentown-Bethlehem-Easton, PA-NJ"),
    ("11244", "Anaheim-Santa Ana-Irvine, CA"),
    ("11694", "Arlington-Alexandria-Reston, VA-WV"),
    ("12054", "Atlanta-Sandy Springs-Roswell, GA"),
    ("12420", "Austin-Round Rock-San Marcos, TX"),
    ("12540", "Bakersfield-Delano, CA"),
    ("12580", "Baltimore-Columbia-Towson, MD"),
    ("12940", "Baton Rouge, LA"),
    ("13820", "Birmingham, AL"),
    ("14260", "Boise City, ID"),
    ("14454", "Boston, MA"),
    ("14860", "Bridgeport-Stamford-Danbury, CT"),
    ("15380", "Buffalo-Cheektowaga, NY"),
    ("15764", "Cambridge-Newton-Framingham, MA"),
    ("15804", "Camden, NJ"),
    ("15980", "Cape Coral-Fort Myers, FL"),
    ("16700", "Charleston-North Charleston, SC"),
    ("16740", "Charlotte-Concord-Gastonia, NC-SC"),
    ("16984", "Chicago-Naperville-Schaumburg, IL"),
    ("17140", "Cincinnati, OH-KY-IN"),
    ("17410", "Cleveland, OH"),
    ("17820", "Colorado Springs, CO"),
    ("17900", "Columbia, SC"),
    ("18140", "Columbus, OH"),
    ("19124", "Dallas-Plano-Irving, TX"),
    ("19430", "Dayton-Kettering-Beavercreek, OH"),
    ("19740", "Denver-Aurora-Centennial, CO"),
    ("19780", "Des Moines-West Des Moines, IA"),
    ("19804", "Detroit-Dearborn-Livonia, MI"),
    ("21340", "El Paso, TX"),
    ("20994", "Elgin, IL"),
    ("21794", "Everett, WA"),
    ("22744", "Fort Lauderdale-Pompano Beach-Sunrise, FL"),
    ("23104", "Fort Worth-Arlington-Grapevine, TX"),
    ("23224", "Frederick-Gaithersburg-Bethesda, MD"),
    ("23420", "Fresno, CA"),
    ("24340", "Grand Rapids-Wyoming-Kentwood, MI"),
    ("24660", "Greensboro-High Point, NC"),
    ("24860", "Greenville-Anderson-Greer, SC"),
    ("25540", "Hartford-West Hartford-East Hartford, CT"),
    ("26420", "Houston-Pasadena-The Woodlands, TX"),
    ("26900", "Indianapolis-Carmel-Greenwood, IN"),
    ("27260", "Jacksonville, FL"),
    ("28140", "Kansas City, MO-KS"),
    ("28940", "Knoxville, TN"),
    ("29460", "Lakeland-Winter Haven, FL"),
    ("29484", "Lakewood-New Brunswick, NJ"),
    ("29820", "Las Vegas-Henderson-North Las Vegas, NV"),
    ("30780", "Little Rock-North Little Rock-Conway, AR"),
    ("31084", "Los Angeles-Long Beach-Glendale, CA"),
    ("31140", "Louisville/Jefferson County, KY-IN"),
    ("31924", "Marietta, GA"),
    ("32820", "Memphis, TN-MS-AR"),
    ("33124", "Miami-Miami Beach-Kendall, FL"),
    ("33340", "Milwaukee-Waukesha, WI"),
    ("33460", "Minneapolis-St. Paul-Bloomington, MN-WI"),
    ("33874", "Montgomery County-Bucks County-Chester County, PA"),
    ("34980", "Nashville-Davidson--Murfreesboro--Franklin, TN"),
    ("35004", "Nassau County-Suffolk County, NY"),
    ("35380", "New Orleans-Metairie, LA"),
    ("35614", "New York-Jersey City-White Plains, NY-NJ"),
    ("35084", "Newark, NJ"),
    ("35840", "North Port-Bradenton-Sarasota, FL"),
    ("36084", "Oakland-Fremont-Berkeley, CA"),
    ("36420", "Oklahoma City, OK"),
    ("36540", "Omaha, NE-IA"),
    ("36740", "Orlando-Kissimmee-Sanford, FL"),
    ("37100", "Oxnard-Thousand Oaks-Ventura, CA"),
    ("37964", "Philadelphia, PA"),
    ("38060", "Phoenix-Mesa-Chandler, AZ"),
    ("38300", "Pittsburgh, PA"),
    ("38900", "Portland-Vancouver-Hillsboro, OR-WA"),
    ("39300", "Providence-Warwick, RI-MA"),
    ("39340", "Provo-Orem-Lehi, UT"),
    ("39580", "Raleigh-Cary, NC"),
    ("40060", "Richmond, VA"),
    ("40140", "Riverside-San Bernardino-Ontario, CA"),
    ("40380", "Rochester, NY"),
    ("40900", "Sacramento-Roseville-Folsom, CA"),
    ("41620", "Salt Lake City-Murray, UT"),
    ("41700", "San Antonio-New Braunfels, TX"),
    ("41740", "San Diego-Chula Vista-Carlsbad, CA"),
    ("41884", "San Francisco-San Mateo-Redwood City, CA"),
    ("41940", "San Jose-Sunnyvale-Santa Clara, CA"),
    ("42644", "Seattle-Bellevue-Kent, WA"),
    ("41180", "St. Louis, MO-IL"),
    ("41304", "St. Petersburg-Clearwater-Largo, FL"),
    ("44700", "Stockton-Lodi, CA"),
    ("45104", "Tacoma-Lakewood, WA"),
    ("45294", "Tampa, FL"),
    ("46060", "Tucson, AZ"),
    ("46140", "Tulsa, OK"),
    ("47260", "Virginia Beach-Chesapeake-Norfolk, VA-NC"),
    ("47664", "Warren-Troy-Farmington Hills, MI"),
    ("47764", "Washington, DC-MD"),
    ("48424", "West Palm Beach-Boca Raton-Delray Beach, FL"),
    ("48864", "Wilmington, DE-MD-NJ"),
    ("49340", "Worcester, MA"),
];

/// Every place's series, grouped by feed.
pub static CATALOG: LazyLock<Vec<Series>> = LazyLock::new(|| {
    let make = |feed: Feed, id: String, name: String, place, code| Series {
        id,
        name,
        place,
        feed,
        note: feed.note(),
        code,
    };
    let mut out = Vec::new();
    for (id, place, code) in REGIONS {
        let name = format!("{place} house price index (INE)");
        out.push(make(Feed::Regions, format!("INE:IPV_{id}"), name, place, code));
    }
    for (id, place, code) in [("ES", "Spain", "00")]
        .into_iter()
        .chain(PROVINCES.iter().map(|(code, id, place, _)| (*id, *place, *code)))
    {
        let name = format!("{place} appraised housing value, €/m² (MIVAU)");
        out.push(make(Feed::Appraised, format!("MIVAU:VT_{id}"), name, place, code));
    }
    for (id, place, code) in [("ES", "Spain", "IPVA4962")]
        .into_iter()
        .chain(PROVINCES.iter().map(|(_, id, place, rent)| (*id, *place, *rent)))
        .filter(|(.., rent)| !rent.is_empty())
    {
        let name = format!("{place} rental price index (INE)");
        out.push(make(Feed::Rent, format!("INE:RENT_{id}"), name, place, code));
    }
    for (feed, places) in [(Feed::States, STATES), (Feed::Metros, METROS)] {
        for (code, place) in places {
            let name = format!("{place} house price index (FHFA)");
            out.push(make(feed, format!("FHFA:{code}"), name, place, code));
        }
    }
    out
});

pub fn series(id: &str) -> Option<&'static Series> {
    static BY_ID: LazyLock<HashMap<&'static str, &'static Series>> =
        LazyLock::new(|| CATALOG.iter().map(|s| (s.id.as_str(), s)).collect());
    BY_ID.get(id).copied()
}

/// Downloads a feed: each of its series that the file has
/// figures for, oldest first.
pub fn fetch(feed: Feed) -> Result<Vec<(&'static Series, Vec<Observation>)>> {
    let found = parse(feed, &provider::get_text(&Shared, feed.url())?);
    if found.is_empty() {
        return Err(Error::Bad(format!(
            "{} answered without any house price figures",
            feed.source()
        )));
    }
    Ok(found)
}

/// Reads a feed's file. Places it does not mention are left
/// out, and a missing figure is skipped, never read as zero.
pub fn parse(feed: Feed, text: &str) -> Vec<(&'static Series, Vec<Observation>)> {
    let mut by_code = match feed {
        Feed::Regions | Feed::Rent => europe::parse_tempus3_table(text),
        Feed::Appraised => parse_appraised(text),
        Feed::States => parse_fhfa(text, "indx_sa"),
        Feed::Metros => parse_fhfa(text, "index_sa"),
    };
    CATALOG
        .iter()
        .filter(|s| s.feed == feed)
        .filter_map(|s| {
            let mut obs = by_code.remove(s.code).filter(|o| !o.is_empty())?;
            obs.sort_by(|a, b| a.date.cmp(&b.date));
            Some((s, obs))
        })
        .collect()
}

/// A quarter's figure, dated on the quarter's first day.
fn quarter(year: &str, quarter: &str, value: &str) -> Option<Observation> {
    let year: u16 = year.parse().ok()?;
    let quarter: u8 = quarter.parse().ok().filter(|q| (1..=4).contains(q))?;
    let value: f64 = value.parse().ok().filter(|v: &f64| v.is_finite() && *v > 0.0)?;
    Some(Observation {
        date: format!("{year:04}-{:02}-01", quarter * 3 - 2),
        value,
        published: None,
    })
}

/// Reads delimited rows by their header names into
/// observations per place.
fn parse_quarters(text: &str, sep: char, columns: [&str; 4]) -> HashMap<String, Vec<Observation>> {
    let mut out: HashMap<String, Vec<Observation>> = HashMap::new();
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let header: Vec<&str> = lines.next().unwrap_or_default().split(sep).map(str::trim).collect();
    let at = columns.map(|c| header.iter().position(|h| *h == c));
    let [Some(place), Some(year), Some(qtr), Some(value)] = at else {
        return out;
    };
    for line in lines {
        let cells: Vec<&str> = line.split(sep).map(str::trim).collect();
        let cell = |i: usize| cells.get(i).copied().unwrap_or_default();
        if let Some(o) = quarter(cell(year), cell(qtr), cell(value)) {
            out.entry(cell(place).to_string()).or_default().push(o);
        }
    }
    out
}

fn parse_appraised(text: &str) -> HashMap<String, Vec<Observation>> {
    parse_quarters(text, ';', ["COD_PROV", "ANIO", "TRIMESTRE", "VALOR_TASADO_EUR_M2"])
}

/// FHFA's two tab-separated files differ only in the name of
/// the place and value columns.
fn parse_fhfa(text: &str, value: &str) -> HashMap<String, Vec<Observation>> {
    let place = if text.starts_with("state") { "state" } else { "cbsa" };
    parse_quarters(text, '\t', [place, "yr", "qtr", value])
}

/// One place's latest figure and how it got there.
#[derive(Clone, Debug)]
pub struct Reading {
    pub id: String,
    pub place: String,
    /// The whole country rather than a part of it.
    pub national: bool,
    /// The latest period's first day.
    pub date: String,
    pub value: f64,
    /// Percent change on the same period one and five years
    /// before; `None` where either end is missing.
    pub year: Option<f64>,
    pub five_years: Option<f64>,
    /// The last ten years, oldest first.
    pub recent: Vec<f64>,
}

/// Reads one place's stored figures.
pub fn reading(id: &str, place: &str, national: bool, obs: &[Observation]) -> Option<Reading> {
    let last = obs.last()?;
    let ago = |years: i32| {
        let year: i32 = last.date.get(..4)?.parse().ok()?;
        Some(format!("{:04}{}", year - years, last.date.get(4..)?))
    };
    let change = |years: i32| {
        let from = ago(years)?;
        let base = obs.iter().find(|o| o.date == from)?;
        Some((last.value / base.value - 1.0) * 100.0)
    };
    let start = ago(10).unwrap_or_default();
    Some(Reading {
        id: id.to_string(),
        place: place.to_string(),
        national,
        date: last.date.clone(),
        value: last.value,
        year: change(1),
        five_years: change(5),
        recent: obs.iter().filter(|o| o.date >= start).map(|o| o.value).collect(),
    })
}

/// Every place of a feed with stored figures, the country first.
pub fn readings(h: &crate::history::History, feed: Feed) -> Vec<Reading> {
    let national = (feed == Feed::Regions)
        .then(|| reading("INE:HPI", "Spain", true, &h.observations("INE:HPI")))
        .flatten();
    let places = CATALOG.iter().filter(|s| s.feed == feed).filter_map(|s| {
        let whole = matches!(s.id.as_str(), "MIVAU:VT_ES" | "INE:RENT_ES");
        reading(&s.id, s.place, whole, &h.observations(&s.id))
    });
    national.into_iter().chain(places).collect()
}

/// A period's first day as people name it: `2026 Q3` for the
/// quarterly feeds, `2024` for the yearly one.
pub fn period(feed: Feed, date: &str) -> String {
    let year = date.get(..4).unwrap_or(date);
    match date.get(5..7).and_then(|m| m.parse::<u8>().ok()) {
        Some(month) if feed.frequency() == "quarterly" => format!("{year} Q{}", month.div_ceil(3)),
        _ => year.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_ids_are_unique_and_complete() {
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        let count = |f| CATALOG.iter().filter(|s| s.feed == f).count();
        assert_eq!(Feed::ALL.map(count), [19, 53, 49, 51, 100]);
        assert_eq!(series("INE:RENT_MALAGA").unwrap().place, "Málaga");
        assert!(series("INE:RENT_BIZKAIA").is_none(), "the INE publishes none");
        assert!(ids.iter().all(|id| crate::europe::series(id).is_none()));
    }

    #[test]
    fn changes_compare_the_same_period_or_nothing() {
        let o = |date: &str, value: f64| Observation {
            date: date.into(),
            value,
            published: None,
        };
        // 2021 Q3 is missing: no five-year change, not a near one.
        let obs = [o("2021-04-01", 80.0), o("2025-07-01", 100.0), o("2026-07-01", 110.0)];
        let r = reading("FHFA:CA", "California", false, &obs).unwrap();
        assert!((r.year.unwrap() - 10.0).abs() < 1e-9);
        assert_eq!(r.five_years, None);
        assert_eq!(r.recent.len(), 3);
        assert_eq!(period(Feed::States, &r.date), "2026 Q3");
        assert_eq!(period(Feed::Rent, "2024-01-01"), "2024");
        assert!(reading("FHFA:CA", "California", false, &[]).is_none());
    }

    #[test]
    fn reads_an_ine_table_by_series_code() {
        // Fecha is Madrid midnight on 2026-07-01 and 2026-04-01.
        let json = r#"[
            {"COD":"IPV1437","Nombre":"Madrid","Data":[
                {"Fecha":1782856800000,"Valor":116.2,"Secreto":false},
                {"Fecha":1774994400000,"Valor":113.5,"Secreto":false},
                {"Fecha":1767222000000,"Valor":null,"Secreto":true}]},
            {"COD":"IPV9999","Nombre":"Other","Data":[{"Fecha":1782856800000,"Valor":1.0}]}]"#;
        let got = parse(Feed::Regions, json);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.id, "INE:IPV_MADRID");
        let dates: Vec<&str> = got[0].1.iter().map(|o| o.date.as_str()).collect();
        assert_eq!(dates, ["2026-04-01", "2026-07-01"]);
        assert!(parse(Feed::Regions, "").is_empty());
        assert!(parse(Feed::Rent, "<html>").is_empty());
    }

    #[test]
    fn reads_appraised_values_and_skips_zeros() {
        let csv = "\u{feff}NIVEL_TERRITORIAL;COD_CCAA;NOM_CCAA;COD_PROV;NOM_PROV;ANIO;TRIMESTRE;VALOR_TASADO_EUR_M2\r\n\
            PROVINCIA;00;Nacional;00;Nacional;2026;2;2355\r\n\
            PROVINCIA;13;Madrid;28;Madrid;2026;2;4089.6\r\n\
            PROVINCIA;13;Madrid;28;Madrid;2026;1;4001.2\r\n\
            PROVINCIA;18;Ceuta;51;Ceuta;1995;1;0\r\n";
        let got = parse(Feed::Appraised, csv);
        assert_eq!(got.len(), 2, "Ceuta has no figure");
        let madrid = &got.iter().find(|(s, _)| s.id == "MIVAU:VT_MADRID").unwrap().1;
        assert_eq!((madrid[0].date.as_str(), madrid[1].value), ("2026-01-01", 4089.6));
    }

    #[test]
    fn reads_fhfa_states_and_metros() {
        let states = "state\tyr\tqtr\tindx_nsa\tindx_sa\twarning\n\
            AK\t2026\t3\t410.0\t405.5\t* Note\nAK\t2026\t5\t1\t1\t\nZZ\t2026\t3\t1\t1\t\n";
        let got = parse(Feed::States, states);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.name, "Alaska house price index (FHFA)");
        assert_eq!((got[0].1.len(), got[0].1[0].value), (1, 405.5));
        let metros = "cbsa\tmetro_name\tyr\tqtr\tindex_nsa\tindex_sa\r\n\
            10580\t\"Albany-Schenectady-Troy, NY\"\t1991\t2\t99.89\t100.41\r\n";
        let got = parse(Feed::Metros, metros);
        assert_eq!((got[0].0.id.as_str(), got[0].1[0].value), ("FHFA:10580", 100.41));
        assert_eq!(got[0].1[0].date, "1991-04-01");
    }
}
