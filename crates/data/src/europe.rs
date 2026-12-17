//! Europe macro series without a key: the ECB Data Portal (official
//! rates, €STR, the AAA yield curve, reference exchange rates) and
//! Eurostat (HICP inflation, GDP, unemployment for the euro area and
//! Spain). Both serve SDMX-CSV, parsed here by header name so column
//! order never matters. Series land in the same local `history.db`
//! as the FRED catalogue, with their source and licence attached,
//! and chart as `ECB:DFR`, `ESTAT:HICP_EA`, …
//!
//! Attribution: "Source: ECB statistics" / "Source: Eurostat (online
//! data code: …)", as each asks. €STR and the reference rates are
//! for information only. Neither publishes a request limit; the
//! update is spaced and at most twice a day (see `history`).
//!
//! Privacy: the ECB and Eurostat receive the user's IP and the series
//! asked for. No key exists to send. Nothing else leaves the computer.

use crate::fred::Observation;
use crate::provider::{self, Result, Shared};

/// One European catalogue series and where to fetch it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    /// Stored id and chart symbol (`ECB:DFR`).
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    pub adjusted: bool,
    pub licence: &'static str,
    pub note: &'static str,
    /// The SDMX-CSV request for this series alone.
    pub url: &'static str,
}

const ECB_LICENCE: &str = "Free reuse citing the source: Source: ECB statistics.";
const ESTAT_LICENCE: &str = "Free reuse citing the source: Source: Eurostat (online data code in the note).";

pub const CATALOG: &[Series] = &[
    Series {
        id: "ECB:DFR",
        name: "ECB deposit facility rate",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percent per year",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "The rate that anchors euro money markets; only changes on decision days.",
        url: "https://data-api.ecb.europa.eu/service/data/FM/B.U2.EUR.4F.KR.DFR.LEV?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:MRO",
        name: "ECB main refinancing rate",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percent per year",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Fixed-rate tender rate; changes only on decision days.",
        url: "https://data-api.ecb.europa.eu/service/data/FM/B.U2.EUR.4F.KR.MRR_FR.LEV?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:ESTR",
        name: "€STR overnight rate",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percent per year",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Published next TARGET day at 08:00 CET; for information only.",
        url: "https://data-api.ecb.europa.eu/service/data/EST/B.EU000A2X2A25.WT?format=csvdata&detail=dataonly&startPeriod=2019-10-01",
    },
    Series {
        id: "ECB:EURUSD",
        name: "EUR/USD ECB reference rate",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "US dollars per euro",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Daily reference fixing, not a tradable price; for information only.",
        url: "https://data-api.ecb.europa.eu/service/data/EXR/D.USD.EUR.SP00.A?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:AAA2Y",
        name: "Euro area AAA 2-year yield (ECB curve)",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percent per year, continuous compounding",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Modelled Svensson spot curve of AAA issuers, not one bond's yield.",
        url: "https://data-api.ecb.europa.eu/service/data/YC/B.U2.EUR.4F.G_N_A.SV_C_YM.SR_2Y?format=csvdata&detail=dataonly&startPeriod=2004-09-01",
    },
    Series {
        id: "ECB:AAA10Y",
        name: "Euro area AAA 10-year yield (ECB curve)",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percent per year, continuous compounding",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Modelled Svensson spot curve of AAA issuers, not one bond's yield.",
        url: "https://data-api.ecb.europa.eu/service/data/YC/B.U2.EUR.4F.G_N_A.SV_C_YM.SR_10Y?format=csvdata&detail=dataonly&startPeriod=2004-09-01",
    },
    Series {
        id: "ECB:AAA30Y",
        name: "Euro area AAA 30-year yield (ECB curve)",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percent per year, continuous compounding",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Modelled Svensson spot curve of AAA issuers, not one bond's yield.",
        url: "https://data-api.ecb.europa.eu/service/data/YC/B.U2.EUR.4F.G_N_A.SV_C_YM.SR_30Y?format=csvdata&detail=dataonly&startPeriod=2004-09-01",
    },
    Series {
        id: "ESTAT:HICP_EA",
        name: "Euro area inflation (HICP, year on year)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code prc_hicp_minr (ECOICOP v2; the old prc_hicp_manr froze at Dec 2025).",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/prc_hicp_minr/M.RCH_A.TOTAL.EA?format=SDMX-CSV&lastNObservations=360",
    },
    Series {
        id: "ESTAT:HICP_ES",
        name: "Spain inflation (HICP, year on year)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code prc_hicp_minr (ECOICOP v2).",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/prc_hicp_minr/M.RCH_A.TOTAL.ES?format=SDMX-CSV&lastNObservations=360",
    },
    Series {
        id: "ESTAT:GDP_EA",
        name: "Euro area GDP growth (quarter on quarter)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "percent change on previous quarter",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code namq_10_gdp; not annualised; revised after first release.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV_PCH_PRE.SCA.B1GQ.EA?format=SDMX-CSV&lastNObservations=160",
    },
    Series {
        id: "ESTAT:GDP_ES",
        name: "Spain GDP growth (quarter on quarter)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "percent change on previous quarter",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code namq_10_gdp; not annualised; revised after first release.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV_PCH_PRE.SCA.B1GQ.ES?format=SDMX-CSV&lastNObservations=160",
    },
    Series {
        id: "ESTAT:UNEMP_EA",
        name: "Euro area unemployment rate",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "percent of the labour force",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code une_rt_m; EA21 composition from 2026.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/une_rt_m/M.SA.TOTAL.PC_ACT.T.EA21?format=SDMX-CSV&lastNObservations=360",
    },
    Series {
        id: "ESTAT:UNEMP_ES",
        name: "Spain unemployment rate",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "percent of the labour force",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code une_rt_m.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/une_rt_m/M.SA.TOTAL.PC_ACT.T.ES?format=SDMX-CSV&lastNObservations=360",
    },
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// Splits one CSV line, honouring double-quoted fields (titles carry
/// commas). SDMX-CSV has no embedded newlines in the fields we read.
fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// A period as its first day: `2026-12-17`, `2026-12` and `2026-Q4`
/// all become a `YYYY-MM-DD` date the history database can order.
fn period_date(p: &str) -> Option<String> {
    let p = p.trim();
    if p.len() == 10 && p.as_bytes()[4] == b'-' {
        return Some(p.to_string());
    }
    if p.len() == 7 && p.as_bytes()[4] == b'-' && !p.contains('Q') {
        return Some(format!("{p}-01"));
    }
    if let Some((y, q)) = p.split_once("-Q") {
        let month = match q {
            "1" => "01",
            "2" => "04",
            "3" => "07",
            "4" => "10",
            _ => return None,
        };
        return Some(format!("{y}-{month}-01"));
    }
    None
}

/// Parses an SDMX-CSV reply (ECB `csvdata` or Eurostat `SDMX-CSV`)
/// by header name: `TIME_PERIOD` and `OBS_VALUE` wherever they sit.
/// Empty values are skipped, never stored as zero. The sources give
/// no per-observation publication date here, so `published` is None
/// and revisions overwrite by period, not by vintage.
pub fn parse_sdmx_csv(text: &str) -> Vec<Observation> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    let cols = split_csv(header);
    let at = |name: &str| cols.iter().position(|c| c.trim() == name);
    let (Some(t), Some(v)) = (at("TIME_PERIOD"), at("OBS_VALUE")) else {
        return Vec::new();
    };
    let mut out: Vec<Observation> = lines
        .filter_map(|line| {
            let f = split_csv(line);
            let date = period_date(f.get(t)?)?;
            let value: f64 = f.get(v)?.trim().parse().ok()?;
            Some(Observation {
                date,
                value,
                published: None,
            })
        })
        .collect();
    out.sort_by(|a, b| a.date.cmp(&b.date));
    out
}

/// Fetches one catalogue series. One request; the caller spaces them.
pub fn fetch(s: &Series) -> Result<Vec<Observation>> {
    let text = provider::get_text(&Shared, s.url)?;
    Ok(parse_sdmx_csv(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ecb_csv_by_header_and_skips_empty() {
        // ECB csvdata with detail=dataonly, columns in their order,
        // a quoted title carrying a comma, an empty value.
        let csv = "KEY,FREQ,REF_AREA,TIME_PERIOD,OBS_VALUE,OBS_STATUS,TITLE\n\
            FM.B.U2.EUR.4F.KR.DFR.LEV,B,U2,2026-06-11,2.00,,\"Deposit facility, rate\"\n\
            FM.B.U2.EUR.4F.KR.DFR.LEV,B,U2,2026-09-17,,,\n\
            FM.B.U2.EUR.4F.KR.DFR.LEV,B,U2,2026-12-17,1.75,,\n";
        let obs = parse_sdmx_csv(csv);
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].date, "2026-06-11");
        assert_eq!(obs[1].value, 1.75);
        assert_eq!(obs[1].published, None);
    }

    #[test]
    fn parses_eurostat_monthly_and_quarterly_periods() {
        let csv = "DATAFLOW,LAST UPDATE,freq,unit,coicop18,geo,TIME_PERIOD,OBS_VALUE,OBS_FLAG\n\
            ESTAT:PRC_HICP_MINR(1.0),2026-12-17,M,RCH_A,TOTAL,EA,2026-11,2.1,p\n\
            ESTAT:PRC_HICP_MINR(1.0),2026-12-17,M,RCH_A,TOTAL,EA,2026-10,2.4,\n";
        let obs = parse_sdmx_csv(csv);
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].date, "2026-10-01", "sorted oldest first");
        assert_eq!(obs[1].value, 2.1);
        assert_eq!(period_date("2026-Q3").as_deref(), Some("2026-07-01"));
        assert_eq!(period_date("2026-Q5"), None);
        assert_eq!(period_date("garbage"), None);
        assert!(parse_sdmx_csv("").is_empty());
        assert!(parse_sdmx_csv("a,b\n1,2\n").is_empty());
    }

    #[test]
    fn catalogue_is_complete_and_keyless() {
        assert_eq!(CATALOG.len(), 13);
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        for s in CATALOG {
            assert!(s.id.starts_with("ECB:") || s.id.starts_with("ESTAT:"), "{}", s.id);
            assert!(s.url.starts_with("https://"), "{}", s.id);
            assert!(!s.url.contains("api_key"), "no key in {}", s.id);
            assert!(!s.name.is_empty() && !s.licence.is_empty(), "{}", s.id);
        }
        // The live HICP dataset, not the one frozen at Dec 2025.
        assert!(series("ESTAT:HICP_EA").unwrap().url.contains("prc_hicp_minr"));
        assert!(series("ECB:DFR").is_some());
    }
}
