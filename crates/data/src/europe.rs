//! Europe macro series without a key: the ECB Data Portal (official
//! rates, €STR, yield curves, money and credit, the Eurosystem
//! balance sheet) and Eurostat (inflation, activity, sentiment,
//! labour, fiscal and external accounts for the euro area and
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
/// Euribor is an EMMI fixing distributed by Refinitiv: the ECB
/// republishes it, but reuse is not open like ECB statistics, so
/// it stays personal and local, never exported (see `history`).
const INE_LICENCE: &str = "Free reuse citing the source: Source: INE (Instituto Nacional de Estadística).";
const BDE_LICENCE: &str = "Free reuse citing the source: Source: Banco de España, Boletín Estadístico.";
const EURIBOR_LICENCE: &str =
    "Euribor fixing by EMMI via Refinitiv, republished by the ECB: personal local use only, do not redistribute.";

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
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "US dollars per euro",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Daily reference fixing (concertation around 14:10 CET, published around 16:00 CET on TARGET days), not a tradable price; for information only. Spanish: tipo de referencia BCE EUR/USD.",
        url: "https://data-api.ecb.europa.eu/service/data/EXR/D.USD.EUR.SP00.A?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:EURGBP",
        name: "EUR/GBP ECB reference rate",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "pound sterling per euro",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Daily reference fixing (concertation around 14:10 CET, published around 16:00 CET on TARGET days), not a tradable price; for information only. Spanish: tipo de referencia BCE EUR/GBP.",
        url: "https://data-api.ecb.europa.eu/service/data/EXR/D.GBP.EUR.SP00.A?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:EURJPY",
        name: "EUR/JPY ECB reference rate",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "Japanese yen per euro",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Daily reference fixing (concertation around 14:10 CET, published around 16:00 CET on TARGET days), not a tradable price; for information only. Spanish: tipo de referencia BCE EUR/JPY.",
        url: "https://data-api.ecb.europa.eu/service/data/EXR/D.JPY.EUR.SP00.A?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:EURCHF",
        name: "EUR/CHF ECB reference rate",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "Swiss francs per euro",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Daily reference fixing (concertation around 14:10 CET, published around 16:00 CET on TARGET days), not a tradable price; for information only. Spanish: tipo de referencia BCE EUR/CHF.",
        url: "https://data-api.ecb.europa.eu/service/data/EXR/D.CHF.EUR.SP00.A?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:EURCNY",
        name: "EUR/CNY ECB reference rate",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "Chinese yuan per euro",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Daily reference fixing (concertation around 14:10 CET, published around 16:00 CET on TARGET days), not a tradable price; for information only. Spanish: tipo de referencia BCE EUR/CNY.",
        url: "https://data-api.ecb.europa.eu/service/data/EXR/D.CNY.EUR.SP00.A?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:EURAUD",
        name: "EUR/AUD ECB reference rate",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "Australian dollars per euro",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Daily reference fixing (concertation around 14:10 CET, published around 16:00 CET on TARGET days), not a tradable price; for information only. Spanish: tipo de referencia BCE EUR/AUD.",
        url: "https://data-api.ecb.europa.eu/service/data/EXR/D.AUD.EUR.SP00.A?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:EURCAD",
        name: "EUR/CAD ECB reference rate",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "Canadian dollars per euro",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Daily reference fixing (concertation around 14:10 CET, published around 16:00 CET on TARGET days), not a tradable price; for information only. Spanish: tipo de referencia BCE EUR/CAD.",
        url: "https://data-api.ecb.europa.eu/service/data/EXR/D.CAD.EUR.SP00.A?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:EURNZD",
        name: "EUR/NZD ECB reference rate",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "New Zealand dollars per euro",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Daily reference fixing (concertation around 14:10 CET, published around 16:00 CET on TARGET days), not a tradable price; for information only. Spanish: tipo de referencia BCE EUR/NZD.",
        url: "https://data-api.ecb.europa.eu/service/data/EXR/D.NZD.EUR.SP00.A?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:GBPUSD",
        name: "GBP/USD cross from ECB reference rates (derived)",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "US dollars per pound sterling",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Derived on this computer from the ECB daily reference fixings (ECB:EURUSD / ECB:EURGBP, same day); never fetched and not a tradable price. Spanish: cruce derivado en local desde los tipos de referencia del BCE.",
        url: "",
    },
    Series {
        id: "ECB:USDJPY",
        name: "USD/JPY cross from ECB reference rates (derived)",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "Japanese yen per US dollar",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Derived on this computer from the ECB daily reference fixings (ECB:EURJPY / ECB:EURUSD, same day); never fetched and not a tradable price. Spanish: cruce derivado en local desde los tipos de referencia del BCE.",
        url: "",
    },
    Series {
        id: "ECB:USDCHF",
        name: "USD/CHF cross from ECB reference rates (derived)",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "Swiss francs per US dollar",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Derived on this computer from the ECB daily reference fixings (ECB:EURCHF / ECB:EURUSD, same day); never fetched and not a tradable price. Spanish: cruce derivado en local desde los tipos de referencia del BCE.",
        url: "",
    },
    Series {
        id: "ECB:AUDUSD",
        name: "AUD/USD cross from ECB reference rates (derived)",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "US dollars per Australian dollar",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Derived on this computer from the ECB daily reference fixings (ECB:EURUSD / ECB:EURAUD, same day); never fetched and not a tradable price. Spanish: cruce derivado en local desde los tipos de referencia del BCE.",
        url: "",
    },
    Series {
        id: "ECB:USDCAD",
        name: "USD/CAD cross from ECB reference rates (derived)",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "Canadian dollars per US dollar",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Derived on this computer from the ECB daily reference fixings (ECB:EURCAD / ECB:EURUSD, same day); never fetched and not a tradable price. Spanish: cruce derivado en local desde los tipos de referencia del BCE.",
        url: "",
    },
    Series {
        id: "ECB:NZDUSD",
        name: "NZD/USD cross from ECB reference rates (derived)",
        category: "Currencies · ECB reference",
        source: "European Central Bank",
        units: "US dollars per New Zealand dollar",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Derived on this computer from the ECB daily reference fixings (ECB:EURUSD / ECB:EURNZD, same day); never fetched and not a tradable price. Spanish: cruce derivado en local desde los tipos de referencia del BCE.",
        url: "",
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
    Series {
        id: "ESTAT:CORE_EA",
        name: "Euro area core inflation (HICP ex energy and food, year on year)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code prc_hicp_minr, TOT_X_NRG_FOOD. Spanish: inflación subyacente IPCA eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/prc_hicp_minr/M.RCH_A.TOT_X_NRG_FOOD.EA?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:CORE_ES",
        name: "Spain core inflation (HICP ex energy and food, year on year)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code prc_hicp_minr, TOT_X_NRG_FOOD. Spanish: inflación subyacente IPCA España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/prc_hicp_minr/M.RCH_A.TOT_X_NRG_FOOD.ES?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:PPI_EA",
        name: "Euro area producer prices, domestic market (industry)",
        category: "Europe · activity",
        source: "Eurostat",
        units: "index, 2021=100",
        frequency: "monthly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code sts_inppd_m, B-D, not adjusted. Spanish: precios de producción industrial eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/sts_inppd_m/M.PRC_PRR_DOM.B-D.NSA.I21.EA21?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:IP_EA",
        name: "Euro area industrial production",
        category: "Europe · activity",
        source: "Eurostat",
        units: "index, 2021=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code sts_inpr_m, B-D, seasonally and calendar adjusted. Spanish: producción industrial eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/sts_inpr_m/M.PRD.B-D.SCA.I21.EA21?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:RETAIL_EA",
        name: "Euro area retail trade volume (ex fuel)",
        category: "Europe · activity",
        source: "Eurostat",
        units: "index, 2021=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code sts_trtu_m, G47 ex G473, SCA. Spanish: ventas minoristas en volumen eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/sts_trtu_m/M.VOL_SLS.G47_X_G473.SCA.I21.EA21?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:CONSTR_EA",
        name: "Euro area construction production",
        category: "Europe · activity",
        source: "Eurostat",
        units: "index, 2021=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code sts_copr_m, F, SCA. Spanish: producción de la construcción eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/sts_copr_m/M.PRD.F.SCA.I21.EA21?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:SERVICES_EA",
        name: "Euro area services production",
        category: "Europe · activity",
        source: "Eurostat",
        units: "index, 2021=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code sts_sepr_m, G-N ex K, SCA. Spanish: producción de servicios eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/sts_sepr_m/M.PRD.G-N_X_K.SCA.I21.EA21?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:ESI_EA",
        name: "Euro area economic sentiment indicator (ESI)",
        category: "Europe · sentiment",
        source: "Eurostat",
        units: "index, long-term average=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code ei_bssi_m_r2 (DG ECFIN survey), SA. Spanish: confianza económica ESI eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/ei_bssi_m_r2/M.BS-ESI-I.SA.EA21?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:CONS_EA",
        name: "Euro area consumer confidence",
        category: "Europe · sentiment",
        source: "Eurostat",
        units: "balance, percentage points",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code ei_bsco_m (DG ECFIN survey), SA. Spanish: confianza del consumidor eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/ei_bsco_m/M.BS-CSMCI.SA.BAL.EA21?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:YOUTH_EA",
        name: "Euro area youth unemployment rate (under 25)",
        category: "Europe · labour",
        source: "Eurostat",
        units: "percent of the labour force under 25",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code une_rt_m, Y_LT25, SA. Spanish: desempleo juvenil eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/une_rt_m/M.SA.Y_LT25.PC_ACT.T.EA21?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:VAC_EA",
        name: "Euro area job vacancy rate",
        category: "Europe · labour",
        source: "Eurostat",
        units: "percent of all posts",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code jvs_q_r21 (NACE Rev. 2.1 from 2026; earlier quarters on Rev. 2), B-T, SA. Spanish: tasa de vacantes de empleo eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/jvs_q_r21/Q.B-T.TOTAL.SA.JVR.EA21?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:PPI_ES",
        name: "Spain producer prices, domestic market (industry)",
        category: "Europe · activity",
        source: "Eurostat",
        units: "index, 2021=100",
        frequency: "monthly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code sts_inppd_m, B-D, not adjusted. Spanish: precios de producción industrial España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/sts_inppd_m/M.PRC_PRR_DOM.B-D.NSA.I21.ES?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:IP_ES",
        name: "Spain industrial production",
        category: "Europe · activity",
        source: "Eurostat",
        units: "index, 2021=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code sts_inpr_m, B-D, seasonally and calendar adjusted. Spanish: producción industrial España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/sts_inpr_m/M.PRD.B-D.SCA.I21.ES?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:RETAIL_ES",
        name: "Spain retail trade volume (ex fuel)",
        category: "Europe · activity",
        source: "Eurostat",
        units: "index, 2021=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code sts_trtu_m, G47 ex G473, SCA. Spanish: ventas minoristas en volumen España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/sts_trtu_m/M.VOL_SLS.G47_X_G473.SCA.I21.ES?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:CONSTR_ES",
        name: "Spain construction production",
        category: "Europe · activity",
        source: "Eurostat",
        units: "index, 2021=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code sts_copr_m, F, SCA. Spanish: producción de la construcción España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/sts_copr_m/M.PRD.F.SCA.I21.ES?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:SERVICES_ES",
        name: "Spain services production",
        category: "Europe · activity",
        source: "Eurostat",
        units: "index, 2021=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code sts_sepr_m, G-N ex K, SCA. Spanish: producción de servicios España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/sts_sepr_m/M.PRD.G-N_X_K.SCA.I21.ES?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:ESI_ES",
        name: "Spain economic sentiment indicator (ESI)",
        category: "Europe · sentiment",
        source: "Eurostat",
        units: "index, long-term average=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code ei_bssi_m_r2 (DG ECFIN survey), SA. Spanish: confianza económica ESI España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/ei_bssi_m_r2/M.BS-ESI-I.SA.ES?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:CONS_ES",
        name: "Spain consumer confidence",
        category: "Europe · sentiment",
        source: "Eurostat",
        units: "balance, percentage points",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code ei_bsco_m (DG ECFIN survey), SA. Spanish: confianza del consumidor España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/ei_bsco_m/M.BS-CSMCI.SA.BAL.ES?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:YOUTH_ES",
        name: "Spain youth unemployment rate (under 25)",
        category: "Europe · labour",
        source: "Eurostat",
        units: "percent of the labour force under 25",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code une_rt_m, Y_LT25, SA. Spanish: desempleo juvenil España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/une_rt_m/M.SA.Y_LT25.PC_ACT.T.ES?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:VAC_ES",
        name: "Spain job vacancy rate",
        category: "Europe · labour",
        source: "Eurostat",
        units: "percent of all posts",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code jvs_q_r21 (NACE Rev. 2.1 from 2026; earlier quarters on Rev. 2), B-T, SA. Spanish: tasa de vacantes de empleo España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/jvs_q_r21/Q.B-T.TOTAL.SA.JVR.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:INDCONF_EA",
        name: "Euro area industrial confidence",
        category: "Europe · sentiment",
        source: "Eurostat",
        units: "balance, percentage points",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code ei_bsin_m_r2 (DG ECFIN survey), SA. Spanish: confianza de la industria eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/ei_bsin_m_r2/M.BS-ICI.SA.BAL.EA21?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:EEI_EA",
        name: "Euro area employment expectations indicator (EEI)",
        category: "Europe · sentiment",
        source: "Eurostat",
        units: "index, long-term average=100",
        frequency: "monthly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code ei_bsee_m_r2 (DG ECFIN survey), SA. Spanish: expectativas de empleo EEI eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/ei_bsee_m_r2/M.BS-EEI-I.SA.INX.EA21?format=SDMX-CSV&lastNObservations=600",
    },
    Series {
        id: "ESTAT:LABOURCOST_EA",
        name: "Euro area labour cost per hour (year on year)",
        category: "Europe · labour",
        source: "Eurostat",
        units: "percent, annual rate of change",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code lc_lci_r2_q, B-S total labour cost, SCA. Spanish: coste laboral por hora eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/lc_lci_r2_q/Q.SCA.PCH_SM.B-S.D1_D4_MD5.EA21?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:HHCONS_EA",
        name: "Euro area household consumption growth (quarter on quarter)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "percent change on previous quarter, volume",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code namq_10_gdp, P31_S14_S15, SCA; not annualised. Spanish: consumo de los hogares eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV_PCH_PRE.SCA.P31_S14_S15.EA?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:INVEST_EA",
        name: "Euro area gross fixed capital formation (volume)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "million euro, chain-linked volumes 2020",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code namq_10_gdp, P51G, SCA. Spanish: inversión FBCF eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV20_MEUR.SCA.P51G.EA?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:EXPORTS_EA",
        name: "Euro area exports of goods and services (volume)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "million euro, chain-linked volumes 2020",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code namq_10_gdp, P6, SCA. Spanish: exportaciones de bienes y servicios eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV20_MEUR.SCA.P6.EA?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:HHCONS_ES",
        name: "Spain household consumption growth (quarter on quarter)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "percent change on previous quarter, volume",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code namq_10_gdp, P31_S14_S15, SCA; not annualised. Spanish: consumo de los hogares España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV_PCH_PRE.SCA.P31_S14_S15.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:INVEST_ES",
        name: "Spain gross fixed capital formation (volume)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "million euro, chain-linked volumes 2020",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code namq_10_gdp, P51G, SCA. Spanish: inversión FBCF España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV20_MEUR.SCA.P51G.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:EXPORTS_ES",
        name: "Spain exports of goods and services (volume)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "million euro, chain-linked volumes 2020",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code namq_10_gdp, P6, SCA. Spanish: exportaciones de bienes y servicios España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV20_MEUR.SCA.P6.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:IMPORTS_ES",
        name: "Spain imports of goods and services (volume)",
        category: "Europe · inflation and growth",
        source: "Eurostat",
        units: "million euro, chain-linked volumes 2020",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code namq_10_gdp, P7, SCA. Spanish: importaciones de bienes y servicios España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV20_MEUR.SCA.P7.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:GOVDEBT_EA",
        name: "Euro area government debt (% of GDP)",
        category: "Europe · fiscal and external",
        source: "Eurostat",
        units: "percent of GDP",
        frequency: "quarterly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code gov_10q_ggdebt, general government gross debt. Spanish: deuda pública eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/gov_10q_ggdebt/Q.GD.S13.PC_GDP.EA21?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:GOVDEBT_ES",
        name: "Spain government debt (% of GDP)",
        category: "Europe · fiscal and external",
        source: "Eurostat",
        units: "percent of GDP",
        frequency: "quarterly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code gov_10q_ggdebt, general government gross debt. Spanish: deuda pública España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/gov_10q_ggdebt/Q.GD.S13.PC_GDP.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:GOVBAL_ES",
        name: "Spain government balance (% of GDP)",
        category: "Europe · fiscal and external",
        source: "Eurostat",
        units: "percent of GDP",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code gov_10q_ggnfa, B9 net lending/borrowing, SCA. Spanish: saldo presupuestario España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/gov_10q_ggnfa/Q.PC_GDP.SCA.S13.B9.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:GOVREV_ES",
        name: "Spain government revenue (% of GDP)",
        category: "Europe · fiscal and external",
        source: "Eurostat",
        units: "percent of GDP",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code gov_10q_ggnfa, TR total revenue, SCA. Spanish: ingresos públicos España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/gov_10q_ggnfa/Q.PC_GDP.SCA.S13.TR.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:GOVEXP_ES",
        name: "Spain government expenditure (% of GDP)",
        category: "Europe · fiscal and external",
        source: "Eurostat",
        units: "percent of GDP",
        frequency: "quarterly",
        adjusted: true,
        licence: ESTAT_LICENCE,
        note: "Online data code gov_10q_ggnfa, TE total expenditure, SCA. Spanish: gastos públicos España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/gov_10q_ggnfa/Q.PC_GDP.SCA.S13.TE.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:CA_ES",
        name: "Spain current account balance (% of GDP)",
        category: "Europe · fiscal and external",
        source: "Eurostat",
        units: "percent of GDP",
        frequency: "quarterly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code bop_gdp6_q, current account balance vs rest of world, NSA. Spanish: balanza por cuenta corriente España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/bop_gdp6_q/Q.PC_GDP.NSA.CA.BAL.WRL_REST.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:NIIP_ES",
        name: "Spain net international investment position (% of GDP)",
        category: "Europe · fiscal and external",
        source: "Eurostat",
        units: "percent of GDP",
        frequency: "quarterly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code bop_gdp6_q, net IIP end of period vs rest of world. Spanish: posición de inversión internacional neta España.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/bop_gdp6_q/Q.PC_GDP.NSA.FA__NENDI.N_LE.WRL_REST.ES?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ESTAT:HPI_EA",
        name: "Euro area house price index",
        category: "Europe · housing",
        source: "Eurostat",
        units: "index, 2015=100",
        frequency: "quarterly",
        adjusted: false,
        licence: ESTAT_LICENCE,
        note: "Online data code prc_hpi_q, total purchases. Spanish: precios de la vivienda eurozona.",
        url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/prc_hpi_q/Q.TOTAL.I15_Q.EA21?format=SDMX-CSV&lastNObservations=240",
    },
    Series {
        id: "ECB:M1",
        name: "Euro area M1 money supply growth (year on year)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: true,
        licence: ECB_LICENCE,
        note: "BSI annual growth rate, seasonally adjusted. Spanish: agregado monetario M1 eurozona.",
        url: "https://data-api.ecb.europa.eu/service/data/BSI/M.U2.Y.V.M10.X.I.U2.2300.Z01.A?format=csvdata&detail=dataonly&startPeriod=1980-01",
    },
    Series {
        id: "ECB:M2",
        name: "Euro area M2 money supply growth (year on year)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: true,
        licence: ECB_LICENCE,
        note: "BSI annual growth rate, seasonally adjusted. Spanish: agregado monetario M2 eurozona.",
        url: "https://data-api.ecb.europa.eu/service/data/BSI/M.U2.Y.V.M20.X.I.U2.2300.Z01.A?format=csvdata&detail=dataonly&startPeriod=1980-01",
    },
    Series {
        id: "ECB:M3",
        name: "Euro area M3 money supply growth (year on year)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: true,
        licence: ECB_LICENCE,
        note: "BSI annual growth rate, seasonally adjusted. Spanish: agregado monetario M3 eurozona.",
        url: "https://data-api.ecb.europa.eu/service/data/BSI/M.U2.Y.V.M30.X.I.U2.2300.Z01.A?format=csvdata&detail=dataonly&startPeriod=1980-01",
    },
    Series {
        id: "ECB:CREDIT_HH",
        name: "Euro area adjusted loans to households growth (year on year)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: true,
        licence: ECB_LICENCE,
        note: "BSI adjusted annual growth (sales/securitisation removed). Spanish: crédito ajustado a hogares eurozona.",
        url: "https://data-api.ecb.europa.eu/service/data/BSI/M.U2.Y.U.A20T.A.I.U2.2250.Z01.A?format=csvdata&detail=dataonly&startPeriod=2000-01",
    },
    Series {
        id: "ECB:CREDIT_NFC",
        name: "Euro area adjusted loans to non-financial corporations growth (year on year)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: true,
        licence: ECB_LICENCE,
        note: "BSI adjusted annual growth. Spanish: crédito ajustado a empresas no financieras eurozona.",
        url: "https://data-api.ecb.europa.eu/service/data/BSI/M.U2.Y.U.A20T.A.I.U2.2240.Z01.A?format=csvdata&detail=dataonly&startPeriod=2000-01",
    },
    Series {
        id: "ECB:CREDIT_HOUSING",
        name: "Euro area loans to households for house purchase growth (year on year)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: true,
        licence: ECB_LICENCE,
        note: "BSI annual growth. Spanish: crédito a hogares para vivienda eurozona.",
        url: "https://data-api.ecb.europa.eu/service/data/BSI/M.U2.N.A.A22.A.I.U2.2250.Z01.A?format=csvdata&detail=dataonly&startPeriod=2000-01",
    },
    Series {
        id: "ECB:DEPOSITS_HH",
        name: "Euro area household deposits growth (year on year)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: true,
        licence: ECB_LICENCE,
        note: "BSI annual growth, overnight plus redeemable deposits. Spanish: depósitos de hogares eurozona.",
        url: "https://data-api.ecb.europa.eu/service/data/BSI/M.U2.N.A.L20.A.I.U2.2250.Z01.A?format=csvdata&detail=dataonly&startPeriod=2000-01",
    },
    Series {
        id: "ECB:MORTGAGE_EA",
        name: "Euro area mortgage rate, new business (composite)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "percent per year",
        frequency: "monthly",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "MIR composite indicator of borrowing costs for house purchase. Spanish: tipo hipotecario nuevas operaciones eurozona.",
        url: "https://data-api.ecb.europa.eu/service/data/MIR/M.U2.B.A2C.AM.R.A.2250.EUR.N?format=csvdata&detail=dataonly&startPeriod=2003-01",
    },
    Series {
        id: "ECB:NFC_COST",
        name: "Euro area cost of borrowing for non-financial corporations (composite)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "percent per year",
        frequency: "monthly",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "MIR composite indicator of borrowing costs for NFC loans. Spanish: coste del préstamo a empresas eurozona.",
        url: "https://data-api.ecb.europa.eu/service/data/MIR/M.U2.B.A2I.AM.R.A.2240.EUR.N?format=csvdata&detail=dataonly&startPeriod=2003-01",
    },
    Series {
        id: "ECB:EURIBOR12M",
        name: "Euribor 12-month (monthly average)",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percent per year",
        frequency: "monthly",
        adjusted: false,
        licence: EURIBOR_LICENCE,
        note: "FM series; underlying fixing by EMMI via Refinitiv. Personal local use only, never exported. Spanish: euríbor a 12 meses.",
        url: "https://data-api.ecb.europa.eu/service/data/FM/M.U2.EUR.RT.MM.EURIBOR1YD_.HSTA?format=csvdata&detail=dataonly&startPeriod=1994-01",
    },
    Series {
        id: "ECB:ALL10Y",
        name: "Euro area all-issuers 10-year yield (ECB curve)",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percent per year, continuous compounding",
        frequency: "daily",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Modelled Svensson spot curve, all issuers (not only AAA). Spanish: curva eurozona todos los emisores 10 años.",
        url: "https://data-api.ecb.europa.eu/service/data/YC/B.U2.EUR.4F.G_N_C.SV_C_YM.SR_10Y?format=csvdata&detail=dataonly&startPeriod=2004-09-01",
    },
    Series {
        id: "ECB:BALANCE",
        name: "Eurosystem balance sheet, total assets",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "million euro",
        frequency: "weekly",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "ILM weekly financial statement, total assets. Spanish: balance del Eurosistema.",
        url: "https://data-api.ecb.europa.eu/service/data/ILM/W.U2.C.T000000.Z5.Z01?format=csvdata&detail=dataonly&startPeriod=1999-01-01",
    },
    Series {
        id: "ECB:MORTGAGE_ES",
        name: "Spain mortgage rate, new business (composite)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "percent per year",
        frequency: "monthly",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "MIR composite indicator of borrowing costs for house purchase, same AM weighting as the euro area. Spanish: tipo hipotecario nuevas operaciones España.",
        url: "https://data-api.ecb.europa.eu/service/data/MIR/M.ES.B.A2C.AM.R.A.2250.EUR.N?format=csvdata&detail=dataonly&startPeriod=2003-01",
    },
    Series {
        id: "ECB:ES10Y",
        name: "Spain 10-year government bond yield (monthly average)",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percent per year",
        frequency: "monthly",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "IRS long-term interest rate for convergence purposes, monthly average. Spanish: bono España 10 años.",
        url: "https://data-api.ecb.europa.eu/service/data/IRS/M.ES.L.L40.CI.0000.EUR.N.Z?format=csvdata&detail=dataonly&startPeriod=1991-11",
    },
    Series {
        id: "ECB:DE10Y",
        name: "Germany 10-year government bond yield (monthly average)",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percent per year",
        frequency: "monthly",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "IRS long-term interest rate for convergence purposes, monthly average. Spanish: bono Alemania 10 años.",
        url: "https://data-api.ecb.europa.eu/service/data/IRS/M.DE.L.L40.CI.0000.EUR.N.Z?format=csvdata&detail=dataonly&startPeriod=1990-01",
    },
    Series {
        id: "ECB:ESDE_SPREAD",
        name: "Spain-Germany 10-year spread (risk premium)",
        category: "Europe · rates",
        source: "European Central Bank",
        units: "percentage points",
        frequency: "monthly",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "Derived locally from ECB:ES10Y minus ECB:DE10Y monthly averages; never fetched. Spanish: prima de riesgo España-Alemania 10 años.",
        url: "",
    },
    Series {
        id: "ECB:TARGET_ES",
        name: "Spain TARGET balance (end of period)",
        category: "Europe · money and credit",
        source: "European Central Bank",
        units: "million euro",
        frequency: "monthly",
        adjusted: false,
        licence: ECB_LICENCE,
        note: "TGB net TARGET balance of Banco de España; negative is a net liability to the Eurosystem. Spanish: saldo TARGET España.",
        url: "https://data-api.ecb.europa.eu/service/data/TGB/M.ES.N.A094T.U2.EUR.E?format=csvdata&detail=dataonly&startPeriod=2008-01",
    },
    Series {
        id: "INE:EPA_EMPLOYED",
        name: "Spain employed population (EPA)",
        category: "Europe · labour",
        source: "INE (Spain)",
        units: "thousand people",
        frequency: "quarterly",
        adjusted: false,
        licence: INE_LICENCE,
        note: "Tempus3 EPA387796, total employed, not seasonally adjusted. Spanish: ocupados EPA España.",
        url: "https://servicios.ine.es/wstempus/js/ES/DATOS_SERIE/EPA387796?nult=1000",
    },
    Series {
        id: "INE:CORE_CPI",
        name: "Spain core CPI inflation (year on year)",
        category: "Europe · inflation and growth",
        source: "INE (Spain)",
        units: "percent, annual rate of change",
        frequency: "monthly",
        adjusted: false,
        licence: INE_LICENCE,
        note: "Tempus3 IPC292510, general ex unprocessed food and energy. Spanish: inflación subyacente IPC España.",
        url: "https://servicios.ine.es/wstempus/js/ES/DATOS_SERIE/IPC292510?nult=1000",
    },
    Series {
        id: "INE:HPI",
        name: "Spain house price index (IPV)",
        category: "Europe · housing",
        source: "INE (Spain)",
        units: "index, 2025=100",
        frequency: "quarterly",
        adjusted: false,
        licence: INE_LICENCE,
        note: "Tempus3 IPV1209, general index, base 2025. Spanish: precios de la vivienda España IPV.",
        url: "https://servicios.ine.es/wstempus/js/ES/DATOS_SERIE/IPV1209?nult=1000",
    },
    Series {
        id: "INE:MORTGAGES",
        name: "Spain mortgages on dwellings (new)",
        category: "Europe · housing",
        source: "INE (Spain)",
        units: "number of mortgages",
        frequency: "monthly",
        adjusted: false,
        licence: INE_LICENCE,
        note: "Tempus3 HPT34618, dwellings, new base. Spanish: hipotecas constituidas sobre viviendas España.",
        url: "https://servicios.ine.es/wstempus/js/ES/DATOS_SERIE/HPT34618?nult=1000",
    },
    Series {
        id: "INE:HOME_SALES",
        name: "Spain home sales (transactions)",
        category: "Europe · housing",
        source: "INE (Spain)",
        units: "number of transactions",
        frequency: "monthly",
        adjusted: false,
        licence: INE_LICENCE,
        note: "Tempus3 ETDP1510, total dwellings sold. Spanish: compraventa de viviendas España.",
        url: "https://servicios.ine.es/wstempus/js/ES/DATOS_SERIE/ETDP1510?nult=1000",
    },
    Series {
        id: "BDE:NPL",
        name: "Spain bank non-performing loan ratio",
        category: "Europe · money and credit",
        source: "Banco de España",
        units: "percent of total credit",
        frequency: "monthly",
        adjusted: false,
        licence: BDE_LICENCE,
        note: "Boletín Estadístico table 4.3, doubtful loans to resident private sector over total, credit institutions and EFCs. Spanish: morosidad bancaria España, ratio de dudosos.",
        url: "https://app.bde.es/bierest/resources/srdatosapp/listaSeries?idioma=es&series=D_BEEA2020&rango=MAX",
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

/// A period as its first day: `2026-12-17`, `2026-12`, `2026-Q4` and
/// `2026-W51` (ISO week, its Monday) all become a `YYYY-MM-DD` date the history database can order.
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
    if let Some((y, w)) = p.split_once("-W") {
        let monday =
            jiff::civil::ISOWeekDate::new(y.parse().ok()?, w.parse().ok()?, jiff::civil::Weekday::Monday).ok()?;
        return Some(monday.date().to_string());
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

/// Parses an INE Tempus3 `DATOS_SERIE` reply: one JSON object whose
/// `Data` rows carry `Fecha` (epoch milliseconds at Madrid midnight
/// on the period's first day) and `Valor`. Half a day is added
/// before taking the UTC date, so the Madrid offset never shifts
/// the period into the previous month. Secret/suppressed rows
/// (`Secreto`) and missing values are skipped, never stored as zero.
pub fn parse_tempus3(text: &str) -> Vec<Observation> {
    serde_json::from_str::<serde_json::Value>(text)
        .map(|v| tempus3_rows(&v))
        .unwrap_or_default()
}

/// Parses a Tempus3 `DATOS_TABLA` reply, an array of those
/// objects, into each series' observations by its `COD`.
pub fn parse_tempus3_table(text: &str) -> std::collections::HashMap<String, Vec<Observation>> {
    let Ok(serde_json::Value::Array(all)) = serde_json::from_str(text) else {
        return Default::default();
    };
    all.iter()
        .filter_map(|v| Some((v.get("COD")?.as_str()?.to_string(), tempus3_rows(v))))
        .collect()
}

fn tempus3_rows(v: &serde_json::Value) -> Vec<Observation> {
    let Some(rows) = v.get("Data").and_then(|d| d.as_array()) else {
        return Vec::new();
    };
    let mut out: Vec<Observation> = rows
        .iter()
        .filter(|r| r.get("Secreto").and_then(|s| s.as_bool()) != Some(true))
        .filter_map(|r| {
            let ms = r.get("Fecha")?.as_i64()?;
            let value = r.get("Valor")?.as_f64()?;
            Some(Observation {
                date: crate::history::today_utc(ms + 43_200_000),
                value,
                published: None,
            })
        })
        .collect();
    out.sort_by(|a, b| a.date.cmp(&b.date));
    out
}

/// Parses a Banco de España `listaSeries` reply: an array whose
/// first element carries parallel `fechas` (ISO, first of month)
/// and `valores` arrays, newest first. Nulls are skipped.
pub fn parse_bde(text: &str) -> Vec<Observation> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(first) = v.as_array().and_then(|a| a.first()) else {
        return Vec::new();
    };
    let (Some(fechas), Some(valores)) = (
        first.get("fechas").and_then(|f| f.as_array()),
        first.get("valores").and_then(|f| f.as_array()),
    ) else {
        return Vec::new();
    };
    let mut out: Vec<Observation> = fechas
        .iter()
        .zip(valores)
        .filter_map(|(f, v)| {
            Some(Observation {
                date: f.as_str()?.get(..10)?.to_string(),
                value: v.as_f64()?,
                published: None,
            })
        })
        .collect();
    out.sort_by(|a, b| a.date.cmp(&b.date));
    out
}

/// Currency crosses derived locally from the ECB euro reference
/// fixings: (stored id, numerator leg, denominator leg), all
/// `ECB:` series. The ECB publishes only euro pairs; a cross is
/// the same-day ratio of its two legs, labelled derived wherever
/// it shows, and is never fetched.
pub const FX_CROSSES: &[(&str, &str, &str)] = &[
    ("ECB:GBPUSD", "ECB:EURUSD", "ECB:EURGBP"),
    ("ECB:USDJPY", "ECB:EURJPY", "ECB:EURUSD"),
    ("ECB:USDCHF", "ECB:EURCHF", "ECB:EURUSD"),
    ("ECB:AUDUSD", "ECB:EURUSD", "ECB:EURAUD"),
    ("ECB:USDCAD", "ECB:EURCAD", "ECB:EURUSD"),
    ("ECB:NZDUSD", "ECB:EURUSD", "ECB:EURNZD"),
];

/// One derived cross: same-day ratio of the two stored legs.
/// Days missing on either leg (or a zero denominator) stay blank,
/// never interpolated or carried forward.
pub fn cross(numerator: &[Observation], denominator: &[Observation]) -> Vec<Observation> {
    let den: std::collections::HashMap<&str, f64> = denominator.iter().map(|o| (o.date.as_str(), o.value)).collect();
    numerator
        .iter()
        .filter_map(|o| {
            let d = den.get(o.date.as_str()).copied().filter(|v| *v != 0.0)?;
            Some(Observation {
                date: o.date.clone(),
                value: o.value / d,
                published: None,
            })
        })
        .collect()
}

/// The Spain-Germany spread, derived locally from the two stored
/// monthly bond yields: same-period difference, periods missing on
/// either leg left blank, never interpolated.
pub fn spread(es: &[Observation], de: &[Observation]) -> Vec<Observation> {
    es.iter()
        .filter_map(|o| {
            let other = de.iter().find(|d| d.date == o.date)?;
            Some(Observation {
                date: o.date.clone(),
                value: o.value - other.value,
                published: None,
            })
        })
        .collect()
}

/// Fetches one catalogue series. One request; the caller spaces them.
/// INE answers Tempus3 JSON, Banco de España its own JSON, and the
/// ECB and Eurostat SDMX-CSV. The derived spread has no URL and is
/// never fetched (see `spread`).
pub fn fetch(s: &Series) -> Result<Vec<Observation>> {
    let text = provider::get_text(&Shared, s.url)?;
    Ok(if s.id.starts_with("INE:") {
        parse_tempus3(&text)
    } else if s.id.starts_with("BDE:") {
        parse_bde(&text)
    } else {
        parse_sdmx_csv(&text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ECB dates its weekly balance sheet by ISO week.
    #[test]
    fn weeks_start_on_their_monday() {
        assert_eq!(period_date("2026-W51").as_deref(), Some("2026-12-14"));
        assert_eq!(period_date("1999-W01").as_deref(), Some("1999-01-04"));
        assert_eq!(period_date("2026-W60"), None);
    }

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
    fn parses_tempus3_periods_without_timezone_shift() {
        // IPV quarterly: Fecha is Madrid midnight on 2026-01-01
        // (2025-12-31T23:00Z) and 2026-04-01 (2026-03-31T22:00Z,
        // summer time); both must land on the quarter's first day.
        let json = r#"{"COD":"IPV1209","Data":[
            {"Fecha":1774994400000,"Anyo":2026,"Valor":111.095,"Secreto":false},
            {"Fecha":1767222000000,"Anyo":2026,"Valor":107.458,"Secreto":false},
            {"Fecha":1782856800000,"Anyo":2026,"Valor":null,"Secreto":true}]}"#;
        let obs = parse_tempus3(json);
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].date, "2026-01-01");
        assert_eq!(obs[1].date, "2026-04-01");
        assert!(parse_tempus3("nope").is_empty());
    }

    #[test]
    fn parses_bde_and_derives_the_spread() {
        let json = r#"[{"serie":"D_BEEA2020",
            "fechas":["2026-09-01T08:15:00Z","2026-08-01T08:15:00Z"],
            "valores":[2.5,null]}]"#;
        let obs = parse_bde(json);
        assert_eq!(obs.len(), 1);
        assert_eq!(obs[0].date, "2026-09-01");
        let es = vec![Observation {
            date: "2026-11-01".into(),
            value: 3.888,
            published: None,
        }];
        let de = vec![
            Observation {
                date: "2026-10-01".into(),
                value: 3.2,
                published: None,
            },
            Observation {
                date: "2026-11-01".into(),
                value: 3.293,
                published: None,
            },
        ];
        let sp = spread(&es, &de);
        assert_eq!(sp.len(), 1);
        assert!((sp[0].value - 0.595).abs() < 1e-9);
        // A derived cross divides same-day legs only: the day
        // missing on one leg and the zero denominator stay blank.
        let obs = |date: &str, value: f64| Observation {
            date: date.into(),
            value,
            published: None,
        };
        let num = vec![
            obs("2026-12-21", 1.08),
            obs("2026-12-22", 1.09),
            obs("2026-12-23", 1.10),
        ];
        let den = vec![obs("2026-12-21", 0.84), obs("2026-12-23", 0.0)];
        let cr = cross(&num, &den);
        assert_eq!(cr.len(), 1);
        assert_eq!(cr[0].date, "2026-12-21");
        assert!((cr[0].value - 1.08 / 0.84).abs() < 1e-12);
    }

    #[test]
    fn catalogue_is_complete_and_keyless() {
        assert_eq!(CATALOG.len(), 87);
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        for s in CATALOG {
            assert!(
                s.id.starts_with("ECB:")
                    || s.id.starts_with("ESTAT:")
                    || s.id.starts_with("INE:")
                    || s.id.starts_with("BDE:"),
                "{}",
                s.id
            );
            assert!(s.url.starts_with("https://") || s.url.is_empty(), "{}", s.id);
            assert!(!s.url.contains("api_key"), "no key in {}", s.id);
            assert!(!s.name.is_empty() && !s.licence.is_empty(), "{}", s.id);
        }
        // The live HICP dataset, not the one frozen at Dec 2025.
        assert!(series("ESTAT:HICP_EA").unwrap().url.contains("prc_hicp_minr"));
        assert!(series("ECB:DFR").is_some());
        // Spain and the euro area both present in the new blocks,
        // and Euribor carries its restrictive licence, not the ECB one.
        assert!(series("ESTAT:GOVDEBT_ES").is_some());
        assert!(series("ESTAT:ESI_EA").is_some());
        assert!(series("ECB:EURIBOR12M").unwrap().licence.contains("personal"));
        // Currencies: eight euro pairs fetched from the ECB EXR
        // dataset, six crosses derived locally (no URL, never
        // fetched) and labelled derived in name and note.
        let fx: Vec<&Series> = CATALOG
            .iter()
            .filter(|s| s.category == "Currencies · ECB reference")
            .collect();
        assert_eq!(fx.len(), 14);
        assert_eq!(fx.iter().filter(|s| !s.url.is_empty()).count(), 8);
        for (id, num, den) in FX_CROSSES {
            let s = series(id).unwrap();
            assert!(s.url.is_empty(), "{id} is derived, never fetched");
            assert!(s.name.contains("derived") && s.note.contains("Derived"), "{id}");
            assert!(series(num).is_some() && series(den).is_some(), "{id} legs");
        }
        assert!(series("ECB:EURGBP").unwrap().url.contains("EXR/D.GBP.EUR.SP00.A"));
    }
}
