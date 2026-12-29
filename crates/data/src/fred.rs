//! US macro series from FRED (Federal Reserve Bank of St. Louis), the
//! source for the cycle catalogue: recession, jobs, growth, inflation,
//! rates and curve, credit and stress, housing, liquidity and the
//! market — 99 series that between them tell the whole cycle. FRED
//! needs a free API key of the user's own (Settings → Data providers);
//! it lives in the OS keychain and is only ever sent to
//! api.stlouisfed.org. Without a key the app works as before and
//! Research explains how to get one.
//!
//! Personal, local use: this terminal is built for its owner alone,
//! never distributed or sold. The catalogue and its observations live
//! in the owner's own `history.db` on their computer and are not
//! shared or republished; each series keeps its original source and
//! licence below so that stays visible. That is the intended use, not
//! a legal guarantee — the FRED terms and each series' own licence
//! still govern.
//!
//! Privacy: FRED receives the user's IP, their key and the series ids
//! asked for. Nothing else leaves the computer.

use crate::provider::{self, Error, Result, Shared};

/// The notice the FRED API terms ask applications to carry.
pub const NOTICE: &str = "This product uses the FRED\u{ae} API but is not \
    endorsed or certified by the Federal Reserve Bank of St. Louis.";

/// One catalogue series: what it is, in plain words, who originally
/// publishes it, and under what licence it reaches this computer via
/// FRED. The 99-series cycle catalogue (the original 36 plus the
/// 63-series activity, financial and composite blocks catalogued
/// 2026-12-22); it grows by adding rows here
/// and the history module stores whatever the catalogue lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series {
    pub id: &'static str,
    pub name: &'static str,
    /// The block of the cycle it belongs to ("Employment", …).
    pub category: &'static str,
    /// The original publisher, before FRED.
    pub source: &'static str,
    pub units: &'static str,
    pub frequency: &'static str,
    /// Seasonally adjusted at source.
    pub adjusted: bool,
    /// Licence/attribution for this series, as shown in the app.
    pub licence: &'static str,
    /// What to know before reading it (history limits, revisions…).
    pub note: &'static str,
}

pub const CATALOG: &[Series] = &[
    Series {
        id: "USREC",
        name: "US recession indicator (NBER)",
        category: "Recession and cycle",
        source: "National Bureau of Economic Research",
        units: "1 = recession, 0 = expansion",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Shades recessions; announced with a long lag.",
    },
    Series {
        id: "SAHMREALTIME",
        name: "Sahm rule, real time",
        category: "Recession and cycle",
        source: "Claudia Sahm, from Bureau of Labor Statistics data",
        units: "percentage points",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "0.50 or more has marked the start of recessions.",
    },
    Series {
        id: "UNRATE",
        name: "US unemployment rate",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "percent",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Revised after first release.",
    },
    Series {
        id: "PAYEMS",
        name: "US nonfarm payrolls",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "thousands of jobs",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Read the monthly change; revised heavily.",
    },
    Series {
        id: "ICSA",
        name: "US initial jobless claims",
        category: "Employment",
        source: "Department of Labor",
        units: "claims",
        frequency: "weekly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Earliest layoff signal; a 4-week average reads better.",
    },
    Series {
        id: "CCSA",
        name: "US continued jobless claims",
        category: "Employment",
        source: "Department of Labor",
        units: "claims",
        frequency: "weekly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Published a week later than initial claims.",
    },
    Series {
        id: "GDPC1",
        name: "US real GDP",
        category: "Growth and activity",
        source: "Bureau of Economic Analysis",
        units: "billions of chained dollars, annual rate",
        frequency: "quarterly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Revised several times after first release.",
    },
    Series {
        id: "INDPRO",
        name: "US industrial production",
        category: "Growth and activity",
        source: "Federal Reserve Board",
        units: "index 2017=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Revised after first release.",
    },
    Series {
        id: "RSAFS",
        name: "US retail sales",
        category: "Growth and activity",
        source: "Census Bureau",
        units: "millions of dollars",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Revised after first release.",
    },
    Series {
        id: "CPIAUCSL",
        name: "US consumer prices (CPI)",
        category: "Inflation",
        source: "Bureau of Labor Statistics",
        units: "index 1982-84=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "An index: chart the year-on-year change for inflation.",
    },
    Series {
        id: "CPILFESL",
        name: "US core consumer prices (CPI)",
        category: "Inflation",
        source: "Bureau of Labor Statistics",
        units: "index 1982-84=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Excludes food and energy; chart the year-on-year change.",
    },
    Series {
        id: "PCEPILFE",
        name: "US core PCE price index",
        category: "Inflation",
        source: "Bureau of Economic Analysis",
        units: "index 2017=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "The Fed's preferred inflation gauge, core version.",
    },
    Series {
        id: "DFF",
        name: "Federal funds effective rate",
        category: "Rates and curve",
        source: "Federal Reserve Board",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "The policy rate in force.",
    },
    Series {
        id: "DGS3MO",
        name: "US Treasury 3-month yield",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Short end of the curve; the bill the Fed's stance anchors.",
    },
    Series {
        id: "DGS2",
        name: "US Treasury 2-year yield",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "",
    },
    Series {
        id: "DGS5",
        name: "US Treasury 5-year yield",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Belly of the curve.",
    },
    Series {
        id: "DGS10",
        name: "US Treasury 10-year yield",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "",
    },
    Series {
        id: "DGS30",
        name: "US Treasury 30-year yield",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Long end: term premium and fiscal supply live here.",
    },
    Series {
        id: "T10Y2Y",
        name: "10-year minus 2-year Treasury spread",
        category: "Rates and curve",
        source: "FRED, from Federal Reserve Board (H.15) yields",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Negative means the curve is inverted.",
    },
    Series {
        id: "T10Y3M",
        name: "10-year minus 3-month Treasury spread",
        category: "Rates and curve",
        source: "FRED, from Federal Reserve Board (H.15) yields",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "The inversion the Fed watches; negative means inverted.",
    },
    Series {
        id: "DFII10",
        name: "US 10-year real yield (TIPS)",
        category: "Rates and curve",
        source: "US Treasury, via the Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Real financial conditions.",
    },
    Series {
        id: "T10YIE",
        name: "10-year breakeven inflation",
        category: "Rates and curve",
        source: "FRED, from Federal Reserve Board (H.15) yields",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Market-implied inflation over 10 years.",
    },
    Series {
        id: "BAA10Y",
        name: "Moody's Baa corporate bond spread",
        category: "Credit and stress",
        source: "Moody's, via FRED",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Moody's data via FRED; personal use on this computer, do not redistribute.",
        note: "Baa yield minus the 10-year Treasury; history since 1986.",
    },
    Series {
        id: "BAMLH0A0HYM2",
        name: "US high-yield credit spread (ICE BofA)",
        category: "Credit and stress",
        source: "ICE BofA, via FRED",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "ICE BofA data via FRED; personal use on this computer, do not redistribute.",
        note: "Only about 3 years in FRED since Apr 2026 (ICE licence); use BAA10Y for long credit history.",
    },
    Series {
        id: "NFCI",
        name: "Chicago Fed financial conditions index",
        category: "Credit and stress",
        source: "Federal Reserve Bank of Chicago",
        units: "index",
        frequency: "weekly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "105 indicators in one; 0 is average conditions. Re-estimated.",
    },
    Series {
        id: "STLFSI4",
        name: "St. Louis Fed financial stress index",
        category: "Credit and stress",
        source: "Federal Reserve Bank of St. Louis",
        units: "index",
        frequency: "weekly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "18 stress series in one; 0 is normal stress. Re-estimated.",
    },
    Series {
        id: "VIXCLS",
        name: "VIX volatility index",
        category: "Credit and stress",
        source: "Cboe, via FRED",
        units: "index",
        frequency: "daily",
        adjusted: false,
        licence: "Cboe data via FRED; personal use on this computer, do not redistribute.",
        note: "Implied volatility of the S&P 500.",
    },
    Series {
        id: "HOUST",
        name: "US housing starts",
        category: "Housing and consumer",
        source: "Census Bureau",
        units: "thousands, annual rate",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Classic leading indicator; revised after first release.",
    },
    Series {
        id: "PERMIT",
        name: "US building permits",
        category: "Housing and consumer",
        source: "Census Bureau",
        units: "thousands, annual rate",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Leads housing starts; revised after first release.",
    },
    Series {
        id: "MORTGAGE30US",
        name: "US 30-year fixed mortgage rate",
        category: "Housing and consumer",
        source: "Freddie Mac, via FRED",
        units: "percent",
        frequency: "weekly",
        adjusted: false,
        licence: "Freddie Mac data via FRED; personal use on this computer, do not redistribute.",
        note: "The housing-rates channel.",
    },
    Series {
        id: "UMCSENT",
        name: "Consumer sentiment (Michigan)",
        category: "Housing and consumer",
        source: "University of Michigan, via FRED",
        units: "index 1966Q1=100",
        frequency: "monthly",
        adjusted: false,
        licence: "University of Michigan data via FRED; personal use on this computer, do not redistribute.",
        note: "Household sentiment.",
    },
    Series {
        id: "M2SL",
        name: "US money stock M2",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Board",
        units: "billions of dollars",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Broad liquidity; chart the year-on-year change.",
    },
    Series {
        id: "WALCL",
        name: "Federal Reserve balance sheet",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Board",
        units: "millions of dollars",
        frequency: "weekly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "QE/QT in one series.",
    },
    Series {
        id: "DTWEXBGS",
        name: "Nominal broad US dollar index",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Board",
        units: "index Jan 2006=100",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "The dollar against 26 currencies.",
    },
    Series {
        id: "DCOILWTICO",
        name: "Crude oil WTI",
        category: "Liquidity, dollar and commodities",
        source: "Energy Information Administration",
        units: "dollars per barrel",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Energy and imported inflation.",
    },
    Series {
        id: "SP500",
        name: "S&P 500",
        category: "Market",
        source: "S&P Dow Jones Indices, via FRED",
        units: "index",
        frequency: "daily",
        adjusted: false,
        licence: "S&P Dow Jones Indices data via FRED; personal use on this computer, do not redistribute.",
        note: "Only about 10 years in FRED (S&P licence); not a long-run index.",
    },
    Series {
        id: "JTSJOL",
        name: "US job openings (JOLTS)",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "thousands of openings",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Labour demand; JOLTS history starts Dec 2000.",
    },
    Series {
        id: "JTSQUR",
        name: "US quits rate (JOLTS)",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "percent",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Worker confidence; JOLTS history starts Dec 2000.",
    },
    Series {
        id: "JTSLDR",
        name: "US layoffs and discharges rate (JOLTS)",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "percent",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Separations; JOLTS history starts Dec 2000.",
    },
    Series {
        id: "U6RATE",
        name: "US broad labour underutilisation (U-6)",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "percent",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Slack beyond headline unemployment; from 1994.",
    },
    Series {
        id: "CIVPART",
        name: "US labour force participation rate",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "percent",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Labour supply; long trend is demographic.",
    },
    Series {
        id: "EMRATIO",
        name: "US employment-population ratio",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "percent",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Share of adults employed.",
    },
    Series {
        id: "AWHAETP",
        name: "US average weekly hours, private sector",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "hours",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Hours adjust before headcount; from Mar 2006.",
    },
    Series {
        id: "CES0500000003",
        name: "US average hourly earnings, private sector",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "dollars per hour",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Wage pressure; history from about 2006, chart the year-on-year change.",
    },
    Series {
        id: "TEMPHELPS",
        name: "US temporary help services employment",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "thousands of jobs",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Early hiring/layoff signal.",
    },
    Series {
        id: "UEMPMEAN",
        name: "US average weeks unemployed",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "weeks",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "How hard re-employment is.",
    },
    Series {
        id: "MANEMP",
        name: "US manufacturing employment",
        category: "Employment",
        source: "Bureau of Labor Statistics",
        units: "thousands of jobs",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Cyclical industrial jobs.",
    },
    Series {
        id: "CFNAI",
        name: "Chicago Fed National Activity Index",
        category: "Growth and activity",
        source: "Federal Reserve Bank of Chicago",
        units: "index, 0 = trend growth",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "85 indicators in one; below -0.70 has marked recessions.",
    },
    Series {
        id: "WEI",
        name: "Weekly Economic Index (Lewis-Mertens-Stock)",
        category: "Growth and activity",
        source: "Lewis, Mertens and Stock, via FRED",
        units: "index, scaled to GDP growth",
        frequency: "weekly",
        adjusted: false,
        licence: "Lewis-Mertens-Stock data via FRED; personal use on this computer, do not redistribute.",
        note: "Weekly nowcast, not an official Fed forecast; third-party components, and FRED warned only about 3 years will show from Apr 2026, so the local archive matters.",
    },
    Series {
        id: "DGORDER",
        name: "US durable goods new orders",
        category: "Growth and activity",
        source: "Census Bureau",
        units: "millions of dollars",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Nominal and volatile with transport orders.",
    },
    Series {
        id: "NEWORDER",
        name: "US core capital goods orders (nondefense ex aircraft)",
        category: "Growth and activity",
        source: "Census Bureau",
        units: "millions of dollars",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Business equipment investment plans; nominal.",
    },
    Series {
        id: "IPMAN",
        name: "US manufacturing industrial production",
        category: "Growth and activity",
        source: "Federal Reserve Board",
        units: "index 2022=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Real factory output.",
    },
    Series {
        id: "TCU",
        name: "US capacity utilisation, total industry",
        category: "Growth and activity",
        source: "Federal Reserve Board",
        units: "percent",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Industrial slack and price pressure.",
    },
    Series {
        id: "ISRATIO",
        name: "US business inventories to sales ratio",
        category: "Growth and activity",
        source: "Census Bureau",
        units: "ratio",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Stock building versus demand.",
    },
    Series {
        id: "PCEC96",
        name: "US real personal consumption expenditures",
        category: "Growth and activity",
        source: "Bureau of Economic Analysis",
        units: "billions of chained 2017 dollars, annual rate",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Real household spending; monthly history from 2007.",
    },
    Series {
        id: "DSPIC96",
        name: "US real disposable personal income",
        category: "Growth and activity",
        source: "Bureau of Economic Analysis",
        units: "billions of chained 2017 dollars, annual rate",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Household purchasing power.",
    },
    Series {
        id: "PSAVERT",
        name: "US personal saving rate",
        category: "Housing and consumer",
        source: "Bureau of Economic Analysis",
        units: "percent",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "The consumer cushion.",
    },
    Series {
        id: "RRSFS",
        name: "US real retail and food services sales",
        category: "Growth and activity",
        source: "Federal Reserve Bank of St. Louis, from Census and BLS data",
        units: "millions of 1982-84 dollars",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Derived by the St. Louis Fed: Census sales deflated by CPI.",
    },
    Series {
        id: "TOTALSA",
        name: "US total vehicle sales",
        category: "Housing and consumer",
        source: "Bureau of Economic Analysis",
        units: "millions of units, annual rate",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Rate- and credit-sensitive durable spending.",
    },
    Series {
        id: "HSN1F",
        name: "US new one-family houses sold",
        category: "Housing and consumer",
        source: "Census Bureau and HUD",
        units: "thousands, annual rate",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Volatile and revised; early housing demand.",
    },
    Series {
        id: "EXHOSLUSM495S",
        name: "US existing home sales",
        category: "Housing and consumer",
        source: "National Association of Realtors, via FRED",
        units: "units, annual rate",
        frequency: "monthly",
        adjusted: true,
        licence: "National Association of Realtors data via FRED; personal use on this computer, do not redistribute.",
        note: "Proprietary; FRED showed only about a year when catalogued, so the first download sets the real depth.",
    },
    Series {
        id: "CSUSHPINSA",
        name: "Case-Shiller US national home price index",
        category: "Housing and consumer",
        source: "S&P Dow Jones Indices, via FRED",
        units: "index Jan 2000=100",
        frequency: "monthly",
        adjusted: false,
        licence: "S&P Dow Jones Indices data via FRED; personal use on this computer, do not redistribute.",
        note: "Three-month moving average, published with a lag.",
    },
    Series {
        id: "USSTHPI",
        name: "US house price index (FHFA, all transactions)",
        category: "Housing and consumer",
        source: "Federal Housing Finance Agency",
        units: "index 1980Q1=100",
        frequency: "quarterly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Official long history; includes appraisals.",
    },
    Series {
        id: "TTLCONS",
        name: "US total construction spending",
        category: "Housing and consumer",
        source: "Census Bureau",
        units: "millions of dollars, annual rate",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Nominal residential and nonresidential building.",
    },
    Series {
        id: "PPIFID",
        name: "US producer prices, final demand",
        category: "Inflation",
        source: "Bureau of Labor Statistics",
        units: "index Nov 2009=100",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Pipeline price pressure; history from 2009.",
    },
    Series {
        id: "IR",
        name: "US import price index, all commodities",
        category: "Inflation",
        source: "Bureau of Labor Statistics",
        units: "index 2000=100",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Imported inflation, dollar and tariffs.",
    },
    Series {
        id: "PCEPI",
        name: "US PCE price index (headline)",
        category: "Inflation",
        source: "Bureau of Economic Analysis",
        units: "index 2017=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "The Fed's preferred inflation gauge, headline; revised often.",
    },
    Series {
        id: "CUSR0000SAH1",
        name: "US CPI shelter",
        category: "Inflation",
        source: "Bureau of Labor Statistics",
        units: "index 1982-84=100",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Lagging, heavy CPI component: rent persistence.",
    },
    Series {
        id: "MICH",
        name: "Michigan inflation expectation, 12 months",
        category: "Inflation",
        source: "University of Michigan, via FRED",
        units: "percent",
        frequency: "monthly",
        adjusted: false,
        licence: "University of Michigan data via FRED; personal use on this computer, do not redistribute.",
        note: "Household expectations; copyright, latest value held back by the source.",
    },
    Series {
        id: "EXPINF10YR",
        name: "US 10-year expected inflation (Cleveland Fed)",
        category: "Inflation",
        source: "Federal Reserve Bank of Cleveland",
        units: "percent",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Model estimate, not a market price.",
    },
    Series {
        id: "T5YIE",
        name: "US 5-year breakeven inflation rate",
        category: "Inflation",
        source: "Federal Reserve Bank of St. Louis, from Treasury yields",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Market inflation expectation, medium term.",
    },
    Series {
        id: "T5YIFR",
        name: "US 5-year, 5-year forward inflation expectation",
        category: "Inflation",
        source: "Federal Reserve Bank of St. Louis, from Treasury yields",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Long-run anchoring the Fed watches.",
    },
    Series {
        id: "DFII5",
        name: "US Treasury 5-year real yield (TIPS)",
        category: "Rates and curve",
        source: "Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Medium-term real rate.",
    },
    Series {
        id: "DFII30",
        name: "US Treasury 30-year real yield (TIPS)",
        category: "Rates and curve",
        source: "Federal Reserve Board (H.15)",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Long real rate; history from Feb 2010.",
    },
    Series {
        id: "SOFR",
        name: "SOFR (secured overnight financing rate)",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Bank of New York",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Repo funding cost; history from Apr 2018.",
    },
    Series {
        id: "IORB",
        name: "Interest rate on reserve balances (IORB)",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Board",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Floor of the rate corridor; from Jul 2021.",
    },
    Series {
        id: "RRPONTSYD",
        name: "Fed overnight reverse repo (ON RRP)",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Bank of New York",
        units: "billions of dollars",
        frequency: "daily",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Excess liquidity parked at the Fed; near zero before 2021.",
    },
    Series {
        id: "WRESBAL",
        name: "US bank reserve balances at the Fed",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Board (H.4.1)",
        units: "millions of dollars",
        frequency: "weekly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Weekly average; reserve scarcity gauge.",
    },
    Series {
        id: "BOGMBASE",
        name: "US monetary base, total",
        category: "Liquidity, dollar and commodities",
        source: "Federal Reserve Board (H.6)",
        units: "billions of dollars",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Currency plus reserve balances.",
    },
    Series {
        id: "BAMLC0A0CM",
        name: "ICE BofA US corporate investment-grade OAS",
        category: "Credit and stress",
        source: "ICE Data Indices, via FRED",
        units: "percent",
        frequency: "daily",
        adjusted: false,
        licence: "ICE Data Indices data via FRED; personal use on this computer, do not redistribute.",
        note: "Only about 3 years in FRED since Apr 2026 (ICE licence); AAA10Y carries the long history.",
    },
    Series {
        id: "AAA10Y",
        name: "Moody's Aaa spread over 10-year Treasury",
        category: "Credit and stress",
        source: "Moody's, via FRED",
        units: "percentage points",
        frequency: "daily",
        adjusted: false,
        licence: "Moody's data via FRED; personal use on this computer, do not redistribute.",
        note: "High-quality spread with long history, from 1983.",
    },
    Series {
        id: "TOTCI",
        name: "US commercial and industrial loans, all banks",
        category: "Credit and stress",
        source: "Federal Reserve Board (H.8)",
        units: "billions of dollars",
        frequency: "weekly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Bank lending to firms; weekly revisions.",
    },
    Series {
        id: "REALLN",
        name: "US real estate loans, all banks",
        category: "Credit and stress",
        source: "Federal Reserve Board (H.8)",
        units: "billions of dollars",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Bank exposure to property, residential and commercial.",
    },
    Series {
        id: "TOTALSL",
        name: "US total consumer credit outstanding",
        category: "Credit and stress",
        source: "Federal Reserve Board (G.19)",
        units: "millions of dollars",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Excludes mortgages.",
    },
    Series {
        id: "DRALACBS",
        name: "US bank loan delinquency rate, all loans",
        category: "Credit and stress",
        source: "Federal Reserve Board",
        units: "percent",
        frequency: "quarterly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Credit quality; published with a lag.",
    },
    Series {
        id: "DRTSCILM",
        name: "SLOOS: net banks tightening C&I standards, large firms",
        category: "Credit and stress",
        source: "Federal Reserve Board (SLOOS)",
        units: "net percent",
        frequency: "quarterly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Positive means tightening; leads investment and jobs.",
    },
    Series {
        id: "TDSP",
        name: "US household debt service to disposable income",
        category: "Housing and consumer",
        source: "Federal Reserve Board",
        units: "percent",
        frequency: "quarterly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Household burden; this presentation starts 2005.",
    },
    Series {
        id: "GFDEGDQ188S",
        name: "US federal debt, total public debt to GDP",
        category: "Fiscal and external",
        source: "Office of Management and Budget and Federal Reserve Bank of St. Louis",
        units: "percent of GDP",
        frequency: "quarterly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Gross federal debt, not only debt held by the public.",
    },
    Series {
        id: "FYFSGDA188S",
        name: "US federal surplus or deficit to GDP",
        category: "Fiscal and external",
        source: "Federal Reserve Bank of St. Louis, from Treasury and BEA data",
        units: "percent of GDP",
        frequency: "annual",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Fiscal year; negative is a deficit.",
    },
    Series {
        id: "BOPGSTB",
        name: "US trade balance, goods and services",
        category: "Fiscal and external",
        source: "Census Bureau and Bureau of Economic Analysis",
        units: "millions of dollars",
        frequency: "monthly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Revised monthly.",
    },
    Series {
        id: "NETFI",
        name: "US current account balance (NIPA)",
        category: "Fiscal and external",
        source: "Bureau of Economic Analysis",
        units: "billions of dollars, annual rate",
        frequency: "quarterly",
        adjusted: true,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Total external imbalance.",
    },
    Series {
        id: "RBUSBIS",
        name: "Real broad effective exchange rate, US dollar (BIS)",
        category: "Liquidity, dollar and commodities",
        source: "Bank for International Settlements, via FRED",
        units: "index 2020=100",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Real dollar competitiveness, CPI-adjusted.",
    },
    Series {
        id: "CFNAIMA3",
        name: "Chicago Fed National Activity Index, 3-month average",
        category: "Recession and cycle",
        source: "Federal Reserve Bank of Chicago",
        units: "index, 0 = trend growth",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Cleaner recession signal than the single month.",
    },
    Series {
        id: "USPHCI",
        name: "Coincident Economic Activity Index, United States",
        category: "Recession and cycle",
        source: "Federal Reserve Bank of Philadelphia",
        units: "index 2007=100",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Classic coincident index: jobs, unemployment, hours, wages.",
    },
    Series {
        id: "USALOLITOAASTSAM",
        name: "OECD composite leading indicator, United States",
        category: "Recession and cycle",
        source: "OECD Main Economic Indicators, via FRED",
        units: "index, amplitude adjusted",
        frequency: "monthly",
        adjusted: true,
        licence: "OECD data via FRED; cite the OECD and FRED, personal use on this computer.",
        note: "Amplitude-adjusted version; turning points ahead of the cycle.",
    },
    Series {
        id: "RECPROUSM156N",
        name: "Smoothed US recession probabilities (Chauvet-Piger)",
        category: "Recession and cycle",
        source: "Chauvet and Piger, via FRED",
        units: "percent",
        frequency: "monthly",
        adjusted: false,
        licence: "Chauvet-Piger data via FRED; personal use on this computer, do not redistribute.",
        note: "Coincident and smoothed: revisable, not a forecast.",
    },
    Series {
        id: "USEPUINDXM",
        name: "US economic policy uncertainty index",
        category: "Recession and cycle",
        source: "Baker, Bloom and Davis, via FRED",
        units: "index",
        frequency: "monthly",
        adjusted: false,
        licence: "Baker, Bloom and Davis data via FRED; personal use on this computer, do not redistribute.",
        note: "Uncertainty that precedes weaker investment and hiring.",
    },
    Series {
        id: "KCFSI",
        name: "Kansas City Financial Stress Index",
        category: "Credit and stress",
        source: "Federal Reserve Bank of Kansas City",
        units: "index, 0 = average",
        frequency: "monthly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Monthly stress gauge beside NFCI and STLFSI4.",
    },
    Series {
        id: "ANFCI",
        name: "Chicago Fed Adjusted National Financial Conditions Index",
        category: "Credit and stress",
        source: "Federal Reserve Bank of Chicago",
        units: "index, 0 = average",
        frequency: "weekly",
        adjusted: false,
        licence: "Public data via FRED; cite FRED and the original source.",
        note: "Tightening beyond what the real cycle explains.",
    },
];

pub fn series(id: &str) -> Option<&'static Series> {
    CATALOG.iter().find(|s| s.id == id)
}

/// One observation: the period it describes, its value, and — when the
/// source gives it — when that value was published/revised (FRED's
/// realtime period), so backtests can avoid lookahead.
#[derive(Clone, Debug, PartialEq)]
pub struct Observation {
    /// Period start, `YYYY-MM-DD`.
    pub date: String,
    pub value: f64,
    /// When this vintage became known (`realtime_start`), if given.
    pub published: Option<String>,
}

/// Parses a FRED `series/observations` reply. Missing values (".") are
/// skipped, never stored as zero.
pub fn parse_observations(v: &serde_json::Value) -> Vec<Observation> {
    let Some(rows) = v["observations"].as_array() else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|r| {
            let date = r["date"].as_str()?.to_string();
            let value: f64 = r["value"].as_str()?.trim().parse().ok()?;
            let published = r["realtime_start"].as_str().map(str::to_string);
            Some(Observation { date, value, published })
        })
        .collect()
}

/// Fetches one series' observations since `from` (`YYYY-MM-DD`; empty =
/// FRED's whole history). One request; the caller spaces them out
/// (FRED allows 120/minute; the 99-series catalogue is spaced well
/// under that, one request at a time).
pub fn fetch(key: &str, id: &str, from: &str) -> Result<Vec<Observation>> {
    let mut url = format!(
        "https://api.stlouisfed.org/fred/series/observations?series_id={id}&api_key={key}&file_type=json&sort_order=asc"
    );
    if !from.is_empty() {
        url.push_str(&format!("&observation_start={from}"));
    }
    let v = provider::get_json(&Shared, &url).map_err(|e| match e {
        // FRED answers a bad key with 400; say so plainly.
        Error::Bad(_) => Error::Bad("FRED refused the key. Check it in Settings → Data providers.".into()),
        e => e,
    })?;
    Ok(parse_observations(&v))
}

/// One upcoming (or recent) data publication from FRED's release
/// calendar: which release, and the date it is published. FRED
/// gives a date only — no hour, no timezone — so the app shows a
/// date and never invents a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub name: String,
    /// Publication date, `YYYY-MM-DD`.
    pub date: String,
}

/// Parses a `releases/dates` reply, keeping dates from `from`
/// (`YYYY-MM-DD`) on, oldest first, one row per release per date.
pub fn parse_releases(v: &serde_json::Value, from: &str) -> Vec<Release> {
    let Some(rows) = v["release_dates"].as_array() else {
        return Vec::new();
    };
    let mut out: Vec<Release> = rows
        .iter()
        .filter_map(|r| {
            let date = r["date"].as_str()?.to_string();
            (date.as_str() >= from).then(|| Release {
                name: r["release_name"].as_str().unwrap_or_default().to_string(),
                date,
            })
        })
        .filter(|r| !r.name.is_empty())
        .collect();
    out.sort_by(|a, b| a.date.cmp(&b.date).then(a.name.cmp(&b.name)));
    out.dedup();
    out
}

/// The most rows FRED sends at once.
const RELEASES_PAGE: usize = 1000;

fn releases_url(key: &str, from: &str, to: &str, offset: usize) -> String {
    format!(
        "https://api.stlouisfed.org/fred/releases/dates?api_key={key}&file_type=json\
         &realtime_start={from}&realtime_end={to}\
         &include_release_dates_with_no_data=true\
         &order_by=release_date&sort_order=asc&limit={RELEASES_PAGE}&offset={offset}"
    )
}

/// Fetches the release calendar from `from` to `to` (dates). Needs
/// `include_release_dates_with_no_data=true`, or future dates with
/// no data yet are left out — which is the whole point here. Some three
/// hundred releases, many of them daily, take a few pages.
pub fn fetch_releases(key: &str, from: &str, to: &str) -> Result<Vec<Release>> {
    let mut out = Vec::new();
    for page in 0..10 {
        let url = releases_url(key, from, to, page * RELEASES_PAGE);
        let v = provider::get_json(&Shared, &url).map_err(|e| match e {
            Error::Bad(_) => Error::Bad("FRED refused the key. Check it in Settings → Data providers.".into()),
            e => e,
        })?;
        out.extend(parse_releases(&v, from));
        if v["release_dates"].as_array().is_none_or(|r| r.len() < RELEASES_PAGE) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
    Ok(out)
}

/// One cheap request proving a FRED key works (Settings check).
pub fn check(key: &str) -> Result<()> {
    let url = format!("https://api.stlouisfed.org/fred/releases/dates?api_key={key}&file_type=json&limit=1");
    provider::get_json(&Shared, &url).map(|_| ()).map_err(|e| match e {
        Error::Bad(_) => Error::Bad(crate::provider::KEY_REFUSED.into()),
        e => e,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_observations_and_skips_missing() {
        let v: serde_json::Value = serde_json::json!({
            "observations": [
                {"date": "2026-11-01", "value": "4.12", "realtime_start": "2026-12-01", "realtime_end": "9999-12-31"},
                {"date": "2026-12-01", "value": ".", "realtime_start": "2026-12-16"},
                {"date": "2026-12-02", "value": "4.20"}
            ]
        });
        let obs = parse_observations(&v);
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].value, 4.12);
        assert_eq!(obs[0].published.as_deref(), Some("2026-12-01"));
        assert_eq!(obs[1].published, None);
    }

    #[test]
    fn the_calendar_address_is_one_a_client_accepts() {
        // Spaces left in it made every request fail before it was sent.
        let url = releases_url("k", "2026-12-01", "2027-02-01", 1000);
        assert!(!url.contains(char::is_whitespace), "{url}");
        assert!(url.contains("json&realtime_start=2026-12-01&realtime_end=2027-02-01&include"));
    }

    #[test]
    fn parses_the_release_calendar_from_a_date_on() {
        let v: serde_json::Value = serde_json::json!({
            "release_dates": [
                {"release_id": 10, "release_name": "Consumer Price Index", "date": "2026-12-10"},
                {"release_id": 50, "release_name": "Employment Situation", "date": "2027-01-08"},
                {"release_id": 10, "release_name": "Consumer Price Index", "date": "2027-01-13"},
                {"release_id": 10, "release_name": "Consumer Price Index", "date": "2027-01-13"},
                {"release_id": 99, "date": "2027-01-20"}
            ]
        });
        let got = parse_releases(&v, "2026-12-17");
        assert_eq!(got.len(), 2, "past, duplicate and nameless rows go");
        assert_eq!(got[0].name, "Employment Situation");
        assert_eq!(got[1].date, "2027-01-13");
        assert!(parse_releases(&serde_json::json!({}), "2026-01-01").is_empty());
    }

    #[test]
    fn catalogue_ids_are_unique() {
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        assert!(series("DGS10").is_some());
    }

    #[test]
    fn catalogue_is_the_99_cycle_series_with_metadata() {
        assert_eq!(CATALOG.len(), 99);
        // Every block of the cycle is present.
        for block in [
            "Recession and cycle",
            "Employment",
            "Growth and activity",
            "Inflation",
            "Rates and curve",
            "Credit and stress",
            "Housing and consumer",
            "Liquidity, dollar and commodities",
            "Market",
            "Fiscal and external",
        ] {
            assert!(CATALOG.iter().any(|s| s.category == block), "missing block {block}");
        }
        // Metadata is complete enough to show provenance per series.
        for s in CATALOG {
            assert!(!s.name.is_empty() && !s.source.is_empty(), "{}", s.id);
            assert!(!s.units.is_empty() && !s.licence.is_empty(), "{}", s.id);
            assert!(
                ["daily", "weekly", "monthly", "quarterly", "annual"].contains(&s.frequency),
                "{}",
                s.id
            );
        }
        // The licence-limited series carry their warning.
        assert!(series("BAMLH0A0HYM2").unwrap().note.contains("3 years"));
        assert!(series("BAA10Y").unwrap().note.contains("1986"));
        assert!(series("SP500").unwrap().note.contains("10 years"));
        assert!(series("VIXCLS").unwrap().licence.contains("Cboe"));
        // The 63-series block: every added id present, and the
        // licence-limited ones carry their warning.
        for id in [
            "JTSJOL",
            "CFNAI",
            "WEI",
            "EXHOSLUSM495S",
            "CSUSHPINSA",
            "MICH",
            "BAMLC0A0CM",
            "AAA10Y",
            "DRTSCILM",
            "FYFSGDA188S",
            "CFNAIMA3",
            "USPHCI",
            "RECPROUSM156N",
            "USEPUINDXM",
            "ANFCI",
        ] {
            assert!(series(id).is_some(), "{id}");
        }
        assert!(series("BAMLC0A0CM").unwrap().note.contains("3 years"));
        assert!(series("WEI").unwrap().note.contains("3 years"));
        assert!(series("EXHOSLUSM495S").unwrap().licence.contains("Realtors"));
        assert!(series("CSUSHPINSA").unwrap().licence.contains("S&P"));
        assert!(series("MICH").unwrap().note.contains("copyright"));
        assert_eq!(series("FYFSGDA188S").unwrap().frequency, "annual");
        assert!(NOTICE.contains("FRED"));
    }
}
