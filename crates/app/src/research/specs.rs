//! What the macro boards list: every series of the local catalogues a
//! person would follow, grouped, with a short name and the reading that
//! matters (`opentern_data::board::View`). Data only; the page draws it.

use crate::i18n::nt;
use opentern_data::board::View;

/// How a value is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    /// A percent.
    Pct,
    /// A small percent, with four decimals (a funding rate).
    Fine,
    /// A plain number with this many decimals.
    Num(usize),
    /// An amount: a prefix ("$", "€" or none) and what one unit is worth
    /// (1e6 for a series published in millions).
    Big(&'static str, f64),
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// The chart symbol (`FRED:UNRATE`).
    pub id: &'static str,
    pub name: &'static str,
    pub view: View,
    pub unit: Unit,
}

pub struct Group {
    pub name: &'static str,
    pub rows: &'static [Row],
}

/// One tab of the macro page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Board {
    #[default]
    Us,
    Euro,
    Spain,
    World,
    Crypto,
}

impl Board {
    pub const ALL: [Board; 5] = [Board::Us, Board::Euro, Board::Spain, Board::World, Board::Crypto];

    pub fn label(self) -> &'static str {
        match self {
            Board::Us => nt!("United States"),
            Board::Euro => nt!("Euro area"),
            Board::Spain => nt!("Spain"),
            Board::World => nt!("World and commodities"),
            Board::Crypto => nt!("Crypto"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Board::Us => "us",
            Board::Euro => "euro",
            Board::Spain => "spain",
            Board::World => "world",
            Board::Crypto => "crypto",
        }
    }

    pub fn from_key(s: &str) -> Option<Board> {
        Board::ALL.into_iter().find(|b| b.key() == s)
    }

    pub fn groups(self) -> &'static [Group] {
        match self {
            Board::Us => US,
            Board::Euro => EURO,
            Board::Spain => SPAIN,
            Board::World => WORLD,
            Board::Crypto => CRYPTO,
        }
    }
}

const fn row(id: &'static str, name: &'static str, view: View, unit: Unit) -> Row {
    Row { id, name, view, unit }
}

/// A rate or a share, as published.
const fn pct(id: &'static str, name: &'static str) -> Row {
    row(id, name, View::Level, Unit::Pct)
}

/// A level read as its change over a year.
const fn yoy(id: &'static str, name: &'static str) -> Row {
    row(id, name, View::Yoy, Unit::Pct)
}

const fn num(id: &'static str, name: &'static str, decimals: usize) -> Row {
    row(id, name, View::Level, Unit::Num(decimals))
}

const fn big(id: &'static str, name: &'static str, prefix: &'static str, one: f64) -> Row {
    row(id, name, View::Level, Unit::Big(prefix, one))
}

const US: &[Group] = &[
    Group {
        name: nt!("Inflation"),
        rows: &[
            yoy("FRED:CPIAUCSL", nt!("CPI, yearly")),
            yoy("FRED:CPILFESL", nt!("Core CPI, yearly")),
            yoy("FRED:PCEPI", nt!("PCE, yearly")),
            yoy("FRED:PCEPILFE", nt!("Core PCE, yearly")),
            yoy("FRED:CUSR0000SAH1", nt!("Shelter, yearly")),
            yoy("FRED:PPIFID", nt!("Producer prices, yearly")),
            yoy("FRED:IR", nt!("Import prices, yearly")),
            pct("FRED:MICH", nt!("Expected in 1 year (Michigan)")),
            pct("FRED:EXPINF10YR", nt!("Expected over 10 years (Cleveland Fed)")),
            pct("FRED:T5YIE", nt!("5-year breakeven")),
            pct("FRED:T10YIE", nt!("10-year breakeven")),
            pct("FRED:T5YIFR", nt!("5-year, 5 years ahead")),
        ],
    },
    Group {
        name: nt!("Jobs"),
        rows: &[
            pct("FRED:UNRATE", nt!("Unemployment rate")),
            pct("FRED:U6RATE", nt!("Broad unemployment (U-6)")),
            row(
                "FRED:PAYEMS",
                nt!("Payrolls, monthly change"),
                View::Step,
                Unit::Big("", 1e3),
            ),
            big("FRED:ICSA", nt!("Initial jobless claims"), "", 1.0),
            big("FRED:CCSA", nt!("Continued jobless claims"), "", 1.0),
            big("FRED:JTSJOL", nt!("Job openings"), "", 1e3),
            pct("FRED:JTSQUR", nt!("Quits rate")),
            pct("FRED:JTSLDR", nt!("Layoffs rate")),
            yoy("FRED:CES0500000003", nt!("Hourly earnings, yearly")),
            num("FRED:AWHAETP", nt!("Weekly hours"), 1),
            pct("FRED:CIVPART", nt!("Participation rate")),
            pct("FRED:EMRATIO", nt!("Employment to population")),
            num("FRED:UEMPMEAN", nt!("Weeks unemployed, average"), 1),
            yoy("FRED:TEMPHELPS", nt!("Temporary help, yearly")),
            yoy("FRED:MANEMP", nt!("Manufacturing jobs, yearly")),
        ],
    },
    Group {
        name: nt!("Recession and cycle"),
        rows: &[
            num("FRED:SAHMREALTIME", nt!("Sahm rule (0.50 is the alarm)"), 2),
            pct("FRED:RECPROUSM156N", nt!("Recession probability (Chauvet-Piger)")),
            pct("NYFED:REC_PROB", nt!("Recession in 12 months, from the curve")),
            num("FRED:CFNAIMA3", nt!("National activity, 3 months (Chicago Fed)"), 2),
            num("FRED:CFNAI", nt!("National activity (Chicago Fed)"), 2),
            yoy("FRED:USPHCI", nt!("Coincident index, yearly")),
            num("FRED:USALOLITOAASTSAM", nt!("OECD leading indicator"), 2),
            num("FRED:WEI", nt!("Weekly economic index"), 2),
            num("FRED:USEPUINDXM", nt!("Economic policy uncertainty"), 0),
            num("FRED:USREC", nt!("Recession now (1 is yes)"), 0),
        ],
    },
    Group {
        name: nt!("Growth and activity"),
        rows: &[
            yoy("FRED:GDPC1", nt!("Real GDP, yearly")),
            yoy("FRED:INDPRO", nt!("Industrial production, yearly")),
            yoy("FRED:IPMAN", nt!("Manufacturing output, yearly")),
            pct("FRED:TCU", nt!("Capacity utilisation")),
            yoy("FRED:RSAFS", nt!("Retail sales, yearly")),
            yoy("FRED:RRSFS", nt!("Real retail sales, yearly")),
            yoy("FRED:PCEC96", nt!("Real consumption, yearly")),
            yoy("FRED:DSPIC96", nt!("Real disposable income, yearly")),
            yoy("FRED:DGORDER", nt!("Durable goods orders, yearly")),
            yoy("FRED:NEWORDER", nt!("Core capital goods orders, yearly")),
            num("FRED:ISRATIO", nt!("Inventories to sales"), 2),
        ],
    },
    Group {
        name: nt!("Rates and curve"),
        rows: &[
            pct("FRED:DFF", nt!("Fed funds rate")),
            pct("FRED:SOFR", nt!("SOFR")),
            pct("FRED:IORB", nt!("Interest on reserves")),
            pct("FRED:DGS3MO", nt!("3-month Treasury")),
            pct("FRED:DGS2", nt!("2-year Treasury")),
            pct("FRED:DGS5", nt!("5-year Treasury")),
            pct("FRED:DGS10", nt!("10-year Treasury")),
            pct("FRED:DGS30", nt!("30-year Treasury")),
            pct("FRED:T10Y2Y", nt!("10-year minus 2-year")),
            pct("FRED:T10Y3M", nt!("10-year minus 3-month")),
            pct("FRED:DFII5", nt!("5-year real yield")),
            pct("FRED:DFII10", nt!("10-year real yield")),
            pct("FRED:DFII30", nt!("30-year real yield")),
        ],
    },
    Group {
        name: nt!("Credit and stress"),
        rows: &[
            pct("FRED:BAMLH0A0HYM2", nt!("High-yield spread")),
            pct("FRED:BAMLC0A0CM", nt!("Investment-grade spread")),
            pct("FRED:BAA10Y", nt!("Baa spread over 10 years")),
            pct("FRED:AAA10Y", nt!("Aaa spread over 10 years")),
            num("FRED:VIXCLS", nt!("VIX"), 2),
            num("FRED:NFCI", nt!("Financial conditions (Chicago Fed)"), 2),
            num("FRED:ANFCI", nt!("Financial conditions, adjusted"), 2),
            num("FRED:STLFSI4", nt!("Financial stress (St. Louis Fed)"), 2),
            num("FRED:KCFSI", nt!("Financial stress (Kansas City Fed)"), 2),
            num("OFR:FSI_US", nt!("Stress from the US (OFR)"), 2),
            num("EPU:US_DAILY", nt!("Policy uncertainty, daily"), 0),
            pct("FRED:DRTSCILM", nt!("Banks tightening loans, net")),
            pct("FRED:DRALACBS", nt!("Loan delinquency rate")),
            yoy("FRED:TOTCI", nt!("Business loans, yearly")),
            yoy("FRED:REALLN", nt!("Real estate loans, yearly")),
            yoy("FRED:TOTALSL", nt!("Consumer credit, yearly")),
            pct("BIS:TC_US", nt!("Private credit to GDP")),
            num("BIS:GAP_US", nt!("Credit gap to its trend"), 1),
            pct("BIS:DSR_US", nt!("Private debt service")),
        ],
    },
    Group {
        name: nt!("Housing and consumer"),
        rows: &[
            pct("FRED:MORTGAGE30US", nt!("30-year mortgage rate")),
            big("FRED:HOUST", nt!("Housing starts"), "", 1e3),
            big("FRED:PERMIT", nt!("Building permits"), "", 1e3),
            big("FRED:HSN1F", nt!("New home sales"), "", 1e3),
            big("FRED:EXHOSLUSM495S", nt!("Existing home sales"), "", 1.0),
            yoy("FRED:CSUSHPINSA", nt!("Home prices (Case-Shiller), yearly")),
            yoy("FRED:USSTHPI", nt!("Home prices (FHFA), yearly")),
            num("BIS:HOUSE_US", nt!("Real home prices, 2010 = 100"), 1),
            yoy("FRED:TTLCONS", nt!("Construction spending, yearly")),
            num("FRED:UMCSENT", nt!("Consumer sentiment (Michigan)"), 1),
            pct("FRED:PSAVERT", nt!("Saving rate")),
            pct("FRED:TDSP", nt!("Household debt service")),
            big("FRED:TOTALSA", nt!("Vehicle sales"), "", 1e6),
        ],
    },
    Group {
        name: nt!("Liquidity and dollar"),
        rows: &[
            yoy("FRED:M2SL", nt!("M2 money, yearly")),
            big("FRED:WALCL", nt!("Fed balance sheet"), "$", 1e6),
            big("FRED:WRESBAL", nt!("Bank reserves"), "$", 1e6),
            big("FRED:RRPONTSYD", nt!("Fed reverse repo"), "$", 1e9),
            big("FD:TGA", nt!("Treasury cash account"), "$", 1.0),
            yoy("FRED:BOGMBASE", nt!("Monetary base, yearly")),
            num("FRED:DTWEXBGS", nt!("Broad dollar index"), 2),
            num("FRED:RBUSBIS", nt!("Real effective dollar"), 2),
            num("FRED:SP500", nt!("S&P 500"), 2),
            num("FRED:DCOILWTICO", nt!("WTI crude, $"), 2),
        ],
    },
    Group {
        name: nt!("Repo and money market funds"),
        rows: &[
            pct("STFM:DVP_RATE", nt!("Repo rate, cleared (DVP)")),
            pct("STFM:GCF_RATE", nt!("Repo rate, dealers (GCF)")),
            pct("STFM:TRIPARTY_RATE", nt!("Repo rate, tri-party")),
            big("STFM:DVP_VOLUME", nt!("Repo volume, cleared"), "$", 1.0),
            big("STFM:GCF_VOLUME", nt!("Repo volume, dealers"), "$", 1.0),
            big("STFM:TRIPARTY_VOLUME", nt!("Repo volume, tri-party"), "$", 1.0),
            big("STFM:FAILS_TREASURY", nt!("Treasuries not delivered"), "$", 1.0),
            big("STFM:MMF_ASSETS", nt!("Money market funds"), "$", 1.0),
            big("STFM:MMF_TREASURY", nt!("Funds, in Treasuries"), "$", 1.0),
            big("STFM:MMF_REPO", nt!("Funds, lent in repo"), "$", 1.0),
        ],
    },
    Group {
        name: nt!("Hedge funds, by quarter"),
        rows: &[
            big("HFM:NET_ASSETS", nt!("Net assets"), "$", 1.0),
            big("HFM:GROSS_ASSETS", nt!("Gross assets"), "$", 1.0),
            big("HFM:REPO_DEBT", nt!("Borrowed in repo"), "$", 1.0),
            big("HFM:BROKER_DEBT", nt!("Borrowed from brokers"), "$", 1.0),
            num("HFM:TOP10_LEVERAGE", nt!("Leverage, ten largest"), 1),
            big("HFM:TREASURY_SHORT", nt!("Treasuries sold short"), "$", 1.0),
            pct("HFM:EQUITY_RETURN", nt!("Return, equity")),
            pct("HFM:MACRO_RETURN", nt!("Return, macro")),
            pct("HFM:CREDIT_RETURN", nt!("Return, credit")),
            pct("HFM:MULTI_RETURN", nt!("Return, multi-strategy")),
        ],
    },
    Group {
        name: nt!("Public accounts and trade"),
        rows: &[
            big("FD:DEBT_TOTAL", nt!("Federal debt"), "$", 1.0),
            big("FD:DEBT_PUBLIC", nt!("Debt held by the public"), "$", 1.0),
            big("FD:DEFICIT", nt!("Deficit of the month"), "$", 1.0),
            big("FD:RECEIPTS", nt!("Receipts of the month"), "$", 1.0),
            big("FD:OUTLAYS", nt!("Spending of the month"), "$", 1.0),
            pct("FRED:GFDEGDQ188S", nt!("Debt to GDP")),
            pct("FRED:FYFSGDA188S", nt!("Budget balance to GDP")),
            big("FRED:BOPGSTB", nt!("Trade balance"), "$", 1e6),
            big("FRED:NETFI", nt!("Current account"), "$", 1e9),
        ],
    },
];

const EURO: &[Group] = &[
    Group {
        name: nt!("Rates and curve"),
        rows: &[
            pct("ECB:DFR", nt!("ECB deposit rate")),
            pct("ECB:MRO", nt!("ECB main refinancing rate")),
            pct("ECB:ESTR", nt!("€STR overnight")),
            pct("ECB:EURIBOR12M", nt!("12-month Euribor")),
            pct("ECB:AAA2Y", nt!("2 years, AAA issuers")),
            pct("ECB:AAA10Y", nt!("10 years, AAA issuers")),
            pct("ECB:AAA30Y", nt!("30 years, AAA issuers")),
            pct("ECB:ALL10Y", nt!("10 years, all issuers")),
            pct("ECB:DE10Y", nt!("Germany 10 years")),
        ],
    },
    Group {
        name: nt!("Inflation"),
        rows: &[
            pct("ESTAT:HICP_EA", nt!("CPI, yearly")),
            pct("ESTAT:CORE_EA", nt!("Core CPI, yearly")),
            yoy("ESTAT:PPI_EA", nt!("Producer prices, yearly")),
            pct("ESTAT:LABOURCOST_EA", nt!("Labour cost, yearly")),
        ],
    },
    Group {
        name: nt!("Growth and activity"),
        rows: &[
            pct("ESTAT:GDP_EA", nt!("GDP, quarterly")),
            pct("ESTAT:HHCONS_EA", nt!("Household consumption, quarterly")),
            yoy("ESTAT:INVEST_EA", nt!("Investment, yearly")),
            yoy("ESTAT:EXPORTS_EA", nt!("Exports, yearly")),
            yoy("ESTAT:IP_EA", nt!("Industrial production, yearly")),
            yoy("ESTAT:RETAIL_EA", nt!("Retail trade, yearly")),
            yoy("ESTAT:CONSTR_EA", nt!("Construction, yearly")),
            yoy("ESTAT:SERVICES_EA", nt!("Services output, yearly")),
        ],
    },
    Group {
        name: nt!("Jobs"),
        rows: &[
            pct("ESTAT:UNEMP_EA", nt!("Unemployment rate")),
            pct("ESTAT:YOUTH_EA", nt!("Youth unemployment")),
            pct("ESTAT:VAC_EA", nt!("Job vacancy rate")),
        ],
    },
    Group {
        name: nt!("Confidence"),
        rows: &[
            num("ESTAT:ESI_EA", nt!("Economic sentiment (100 is average)"), 1),
            num("ESTAT:CONS_EA", nt!("Consumer confidence"), 1),
            num("ESTAT:INDCONF_EA", nt!("Industrial confidence"), 1),
            num("ESTAT:EEI_EA", nt!("Hiring expectations (100 is average)"), 1),
        ],
    },
    Group {
        name: nt!("Money and credit"),
        rows: &[
            pct("ECB:M1", nt!("M1 money, yearly")),
            pct("ECB:M2", nt!("M2 money, yearly")),
            pct("ECB:M3", nt!("M3 money, yearly")),
            pct("ECB:CREDIT_HH", nt!("Loans to households, yearly")),
            pct("ECB:CREDIT_HOUSING", nt!("Home loans, yearly")),
            pct("ECB:CREDIT_NFC", nt!("Business loans, yearly")),
            pct("ECB:DEPOSITS_HH", nt!("Household deposits, yearly")),
            pct("ECB:MORTGAGE_EA", nt!("Mortgage rate, new loans")),
            pct("ECB:NFC_COST", nt!("Business borrowing cost")),
            big("ECB:BALANCE", nt!("Eurosystem balance sheet"), "€", 1e6),
        ],
    },
    Group {
        name: nt!("Housing and public accounts"),
        rows: &[
            yoy("ESTAT:HPI_EA", nt!("Home prices, yearly")),
            pct("ESTAT:GOVDEBT_EA", nt!("Debt to GDP")),
        ],
    },
];

const SPAIN: &[Group] = &[
    Group {
        name: nt!("Inflation"),
        rows: &[
            pct("ESTAT:HICP_ES", nt!("CPI, yearly")),
            pct("ESTAT:CORE_ES", nt!("Core CPI, yearly")),
            pct("INE:CORE_CPI", nt!("Core CPI, yearly (INE)")),
            yoy("ESTAT:PPI_ES", nt!("Producer prices, yearly")),
        ],
    },
    Group {
        name: nt!("Jobs"),
        rows: &[
            pct("ESTAT:UNEMP_ES", nt!("Unemployment rate")),
            pct("ESTAT:YOUTH_ES", nt!("Youth unemployment")),
            big("INE:EPA_EMPLOYED", nt!("People employed (EPA)"), "", 1e3),
            pct("ESTAT:VAC_ES", nt!("Job vacancy rate")),
        ],
    },
    Group {
        name: nt!("Rates and credit"),
        rows: &[
            pct("ECB:ES10Y", nt!("10-year bond")),
            num("ECB:ESDE_SPREAD", nt!("Risk premium over Germany, points"), 2),
            pct("ECB:MORTGAGE_ES", nt!("Mortgage rate, new loans")),
            pct("BDE:NPL", nt!("Bad loans")),
            big("ECB:TARGET_ES", nt!("TARGET balance"), "€", 1e6),
            pct("BIS:TC_ES", nt!("Private credit to GDP")),
            num("BIS:GAP_ES", nt!("Credit gap to its trend"), 1),
            pct("BIS:DSR_ES", nt!("Private debt service")),
            num("EPU:ES", nt!("Policy uncertainty"), 0),
            num("GPR:ES", nt!("Geopolitical risk"), 2),
        ],
    },
    Group {
        name: nt!("Growth and activity"),
        rows: &[
            pct("ESTAT:GDP_ES", nt!("GDP, quarterly")),
            pct("ESTAT:HHCONS_ES", nt!("Household consumption, quarterly")),
            yoy("ESTAT:INVEST_ES", nt!("Investment, yearly")),
            yoy("ESTAT:EXPORTS_ES", nt!("Exports, yearly")),
            num("OECD:ES_CLI", nt!("Leading indicator"), 2),
            num("OECD:ES_BCI", nt!("Business confidence"), 2),
            num("OECD:ES_CCI", nt!("Consumer confidence"), 2),
            yoy("ESTAT:IMPORTS_ES", nt!("Imports, yearly")),
            yoy("ESTAT:IP_ES", nt!("Industrial production, yearly")),
            yoy("ESTAT:RETAIL_ES", nt!("Retail trade, yearly")),
            yoy("ESTAT:CONSTR_ES", nt!("Construction, yearly")),
            yoy("ESTAT:SERVICES_ES", nt!("Services output, yearly")),
        ],
    },
    Group {
        name: nt!("Housing"),
        rows: &[
            yoy("INE:HPI", nt!("Home prices, yearly")),
            num("BIS:HOUSE_ES", nt!("Real home prices, 2010 = 100"), 1),
            big("INE:HOME_SALES", nt!("Home sales"), "", 1.0),
            big("INE:MORTGAGES", nt!("New mortgages"), "", 1.0),
        ],
    },
    Group {
        name: nt!("Confidence"),
        rows: &[
            num("ESTAT:ESI_ES", nt!("Economic sentiment (100 is average)"), 1),
            num("ESTAT:CONS_ES", nt!("Consumer confidence"), 1),
        ],
    },
    Group {
        name: nt!("Public accounts and trade"),
        rows: &[
            pct("ESTAT:GOVDEBT_ES", nt!("Debt to GDP")),
            pct("ESTAT:GOVBAL_ES", nt!("Budget balance to GDP")),
            pct("ESTAT:GOVREV_ES", nt!("Public revenue to GDP")),
            pct("ESTAT:GOVEXP_ES", nt!("Public spending to GDP")),
            pct("ESTAT:CA_ES", nt!("Current account to GDP")),
            pct("ESTAT:NIIP_ES", nt!("Net foreign position to GDP")),
        ],
    },
];

const WORLD: &[Group] = &[
    Group {
        name: nt!("Currencies (ECB reference)"),
        rows: &[
            num("ECB:EURUSD", "EUR/USD", 4),
            num("ECB:EURGBP", "EUR/GBP", 4),
            num("ECB:EURJPY", "EUR/JPY", 2),
            num("ECB:EURCHF", "EUR/CHF", 4),
            num("ECB:EURCNY", "EUR/CNY", 4),
            num("ECB:EURAUD", "EUR/AUD", 4),
            num("ECB:EURCAD", "EUR/CAD", 4),
            num("ECB:EURNZD", "EUR/NZD", 4),
            num("ECB:GBPUSD", "GBP/USD", 4),
            num("ECB:USDJPY", "USD/JPY", 2),
            num("ECB:USDCHF", "USD/CHF", 4),
            num("ECB:AUDUSD", "AUD/USD", 4),
            num("ECB:USDCAD", "USD/CAD", 4),
            num("ECB:NZDUSD", "NZD/USD", 4),
        ],
    },
    Group {
        name: nt!("Energy"),
        rows: &[
            num("EIA:RWTC", nt!("WTI crude, $"), 2),
            num("EIA:RBRTE", nt!("Brent crude, $"), 2),
            num("EIA:RNGWHHD", nt!("Natural gas (Henry Hub), $"), 2),
            big("EIA:WCESTUS1", nt!("US crude stocks, barrels"), "", 1e3),
            big("EIA:WGTSTUS1", nt!("US gasoline stocks, barrels"), "", 1e3),
            big("EIA:WDISTUS1", nt!("US distillate stocks, barrels"), "", 1e3),
        ],
    },
    Group {
        name: nt!("Metals (monthly average)"),
        rows: &[
            num("IMF:PGOLD", nt!("Gold, $ an ounce"), 0),
            num("IMF:PSILVER", nt!("Silver, $ an ounce"), 2),
            num("IMF:PCOPP", nt!("Copper, $ a tonne"), 0),
            num("IMF:PALUM", nt!("Aluminium, $ a tonne"), 0),
            num("IMF:PNICK", nt!("Nickel, $ a tonne"), 0),
            num("IMF:PZINC", nt!("Zinc, $ a tonne"), 0),
            num("IMF:PLEAD", nt!("Lead, $ a tonne"), 0),
            num("IMF:PTIN", nt!("Tin, $ a tonne"), 0),
            num("IMF:PIORECR", nt!("Iron ore, $ a tonne"), 2),
        ],
    },
    Group {
        name: nt!("Farming (monthly average)"),
        rows: &[
            num("IMF:PWHEAMT", nt!("Wheat, $ a tonne"), 1),
            num("IMF:PMAIZMT", nt!("Maize, $ a tonne"), 1),
            num("IMF:PSOYB", nt!("Soybeans, $ a tonne"), 1),
            num("IMF:PCOCO", nt!("Cocoa, $ a tonne"), 0),
            num("IMF:PPOIL", nt!("Palm oil, $ a tonne"), 0),
            num("IMF:PCOFFOTM", nt!("Coffee, cents a pound"), 1),
            num("IMF:PSUGAISA", nt!("Sugar, cents a pound"), 2),
            num("IMF:PCOTTIND", nt!("Cotton, cents a pound"), 1),
        ],
    },
    Group {
        name: nt!("Crop stocks, % of a year's use"),
        rows: &[
            pct("PSD:WHEAT_STOCKS_USE", nt!("Wheat, world")),
            pct("PSD:CORN_STOCKS_USE", nt!("Corn, world")),
            pct("PSD:RICE_STOCKS_USE", nt!("Rice, world")),
            pct("PSD:SOYBEANS_STOCKS_USE", nt!("Soybeans, world")),
            pct("PSD:PALM_OIL_STOCKS_USE", nt!("Palm oil, world")),
            pct("PSD:SUGAR_STOCKS_USE", nt!("Sugar, world")),
            pct("PSD:COFFEE_STOCKS_USE", nt!("Coffee, world")),
            pct("PSD:COTTON_STOCKS_USE", nt!("Cotton, world")),
            pct("PSD:US_WHEAT_STOCKS_USE", nt!("Wheat, US")),
            pct("PSD:US_CORN_STOCKS_USE", nt!("Corn, US")),
            pct("PSD:US_SOYBEANS_STOCKS_USE", nt!("Soybeans, US")),
            pct("PSD:US_COTTON_STOCKS_USE", nt!("Cotton, US")),
        ],
    },
    Group {
        name: nt!("Leading indicators"),
        rows: &[
            num("OECD:G20_CLI", nt!("G20"), 2),
            num("OECD:US_CLI", nt!("United States"), 2),
            num("OECD:CN_CLI", nt!("China"), 2),
            num("OECD:JP_CLI", nt!("Japan"), 2),
            num("OECD:DE_CLI", nt!("Germany"), 2),
            num("OECD:FR_CLI", nt!("France"), 2),
            num("OECD:IT_CLI", nt!("Italy"), 2),
            num("OECD:GB_CLI", nt!("United Kingdom"), 2),
            num("OECD:KR_CLI", nt!("South Korea"), 2),
            num("OECD:IN_CLI", nt!("India"), 2),
            num("OECD:BR_CLI", nt!("Brazil"), 2),
            num("OECD:MX_CLI", nt!("Mexico"), 2),
        ],
    },
    Group {
        name: nt!("Stock market to GDP"),
        rows: &[
            pct("WB:WORLD_MARKET_CAP", nt!("World")),
            pct("WB:US_MARKET_CAP", nt!("United States")),
            pct("WB:CN_MARKET_CAP", nt!("China")),
            pct("WB:JP_MARKET_CAP", nt!("Japan")),
            pct("WB:DE_MARKET_CAP", nt!("Germany")),
            pct("WB:ES_MARKET_CAP", nt!("Spain")),
            pct("WB:CA_MARKET_CAP", nt!("Canada")),
            pct("WB:KR_MARKET_CAP", nt!("South Korea")),
            pct("WB:IN_MARKET_CAP", nt!("India")),
        ],
    },
    Group {
        name: nt!("Stock factors, 12 months"),
        rows: &[
            yoy("FF:US_SIZE", nt!("Small companies, US")),
            yoy("FF:US_VALUE", nt!("Cheap companies, US")),
            yoy("FF:US_PROFIT", nt!("Profitable companies, US")),
            yoy("FF:US_INVEST", nt!("Frugal companies, US")),
            yoy("FF:US_MOMENTUM", nt!("Past winners, US")),
            yoy("FF:EU_SIZE", nt!("Small companies, Europe")),
            yoy("FF:EU_VALUE", nt!("Cheap companies, Europe")),
            yoy("FF:EU_PROFIT", nt!("Profitable companies, Europe")),
            yoy("FF:EU_INVEST", nt!("Frugal companies, Europe")),
            yoy("FF:EU_MOMENTUM", nt!("Past winners, Europe")),
        ],
    },
    Group {
        name: nt!("Risk and uncertainty"),
        rows: &[
            num("OFR:FSI", nt!("Financial stress (OFR)"), 2),
            num("OFR:FSI_CREDIT", nt!("Stress from credit"), 2),
            num("OFR:FSI_FUNDING", nt!("Stress from funding"), 2),
            num("OFR:FSI_VOL", nt!("Stress from volatility"), 2),
            num("OFR:FSI_EM", nt!("Stress from emerging markets"), 2),
            num("GPR:DAILY_30D", nt!("Geopolitical risk, 30 days"), 0),
            num("GPR:THREATS", nt!("Geopolitical threats"), 0),
            num("GPR:ACTS", nt!("Geopolitical acts"), 0),
            num("EPU:GLOBAL", nt!("Uncertainty, global"), 0),
            num("EPU:CN", nt!("Uncertainty, China"), 0),
            num("EPU:DE", nt!("Uncertainty, Germany"), 0),
            num("EPU:GB", nt!("Uncertainty, United Kingdom"), 0),
        ],
    },
    Group {
        name: nt!("Speculators' net position, % of contracts"),
        rows: &[
            num("COT:ES_NETPCT", nt!("S&P 500"), 1),
            num("COT:NQ_NETPCT", nt!("Nasdaq-100"), 1),
            num("COT:UST10_NETPCT", nt!("10-year Treasury"), 1),
            num("COT:VIX_NETPCT", nt!("VIX"), 1),
            num("COT:DXY_NETPCT", nt!("Dollar index"), 1),
            num("COT:EUR_NETPCT", nt!("Euro"), 1),
            num("COT:JPY_NETPCT", nt!("Yen"), 1),
            num("COT:GOLD_NETPCT", nt!("Gold"), 1),
            num("COT:SILVER_NETPCT", nt!("Silver"), 1),
            num("COT:WTI_NETPCT", nt!("WTI crude"), 1),
            num("COT:NATGAS_NETPCT", nt!("Natural gas"), 1),
            num("COT:BTC_NETPCT", nt!("Bitcoin"), 1),
        ],
    },
    Group {
        name: nt!("United Kingdom"),
        rows: &[
            pct("BOE:RATE", nt!("Policy rate")),
            pct("BOE:SONIA", nt!("Overnight rate (SONIA)")),
            pct("BOE:GILT5Y", nt!("5-year bond")),
            pct("BOE:GILT10Y", nt!("10-year bond")),
            pct("BOE:GILT20Y", nt!("20-year bond")),
            pct("BOE:REAL10Y", nt!("10-year real yield")),
            pct("BOE:INFL10Y", nt!("Expected inflation")),
            pct("BOE:MORTGAGE_2Y", nt!("2-year fixed mortgage")),
            big("BOE:APPROVALS", nt!("Mortgage approvals"), "", 1.0),
            pct("BOE:M4_YOY", nt!("M4 money, yearly")),
        ],
    },
    Group {
        name: nt!("Canada"),
        rows: &[
            pct("BOC:RATE", nt!("Policy rate")),
            pct("BOC:CORRA", nt!("Overnight rate (CORRA)")),
            pct("BOC:TBILL3M", nt!("3-month bill")),
            pct("BOC:MORTGAGE_5Y", nt!("5-year mortgage rate")),
            pct("BOC:CPI_YOY", nt!("CPI, yearly")),
            pct("BOC:CPI_TRIM", nt!("CPI-trim, yearly")),
            pct("BOC:CPI_MEDIAN", nt!("CPI-median, yearly")),
            num("BOC:BCPI", nt!("Commodity index"), 0),
        ],
    },
    Group {
        name: nt!("Japan"),
        rows: &[
            pct("BOJ:CALL", nt!("Overnight rate")),
            pct("JGB:2Y", nt!("2-year bond")),
            pct("JGB:10Y", nt!("10-year bond")),
            pct("JGB:30Y", nt!("30-year bond")),
            num("BOJ:YEN_REAL", nt!("Real effective yen"), 1),
            yoy("BOJ:PPI", nt!("PPI, yearly")),
            yoy("BOJ:SERVICES_PPI", nt!("Services PPI, yearly")),
            pct("BOJ:EXPECTED_CPI_1Y", nt!("Expected inflation")),
            num("BOJ:TANKAN_LARGE_MFG", nt!("Tankan, manufacturers"), 0),
            num("BOJ:TANKAN_LARGE_SVC", nt!("Tankan, services"), 0),
            big("BOJ:ASSETS", nt!("Bank of Japan assets"), "¥", 100_000_000.0),
            pct("BOJ:LENDING_YOY", nt!("Bank lending, yearly")),
        ],
    },
    Group {
        name: nt!("Rates and credit by country"),
        rows: &[
            pct("BIS:POLICY_JP", nt!("Japan, policy rate")),
            pct("BIS:POLICY_CN", nt!("China, policy rate")),
            pct("BIS:TC_CN", nt!("China, private credit to GDP")),
            num("BIS:GAP_CN", nt!("China, credit gap to its trend"), 1),
            pct("BIS:DSR_CN", nt!("China, private debt service")),
            pct("BIS:TC_JP", nt!("Japan, private credit to GDP")),
            pct("BIS:TC_DE", nt!("Germany, private credit to GDP")),
            num("BIS:REER_USD", nt!("Real effective dollar"), 1),
            num("BIS:REER_EUR", nt!("Real effective euro"), 1),
            num("BIS:REER_CNY", nt!("Real effective yuan"), 1),
        ],
    },
];

const CRYPTO: &[Group] = &[
    // The source's name stays next to the figure: its terms ask for it.
    Group {
        name: nt!("Sentiment (Alternative.me)"),
        rows: &[num("FNG:CRYPTO", nt!("Fear and greed, 0 to 100"), 0)],
    },
    Group {
        name: nt!("Bitcoin on-chain"),
        rows: &[
            num("CM:BTC_PRICE", nt!("Price, $"), 0),
            num("CM:BTC_REALIZED_PRICE", nt!("Average cost of holders, $"), 0),
            num("CM:BTC_MVRV", nt!("Price over that cost (MVRV)"), 2),
            num("CM:BTC_NUPL", nt!("Unrealized profit (NUPL)"), 2),
            big("CM:BTC_MKTCAP", nt!("Market cap"), "$", 1.0),
            big("CM:BTC_SUPPLY_EX", nt!("Held on exchanges"), "", 1.0),
            big("CM:BTC_FLOW_IN_EX", nt!("Sent to exchanges"), "", 1.0),
            big("CM:BTC_FLOW_OUT_EX", nt!("Taken from exchanges"), "", 1.0),
            big("CM:BTC_ADR_ACT", nt!("Active addresses"), "", 1.0),
            big("CM:BTC_TX_CNT", nt!("Transactions"), "", 1.0),
            big("CM:BTC_HASHRATE", nt!("Hash rate, EH/s"), "", 1e-6),
        ],
    },
    Group {
        name: nt!("Bitcoin derivatives"),
        rows: &[
            pct("DERIBIT:BTC_DVOL", nt!("Implied volatility (DVOL)")),
            row("CQ:BTC_FUNDING", nt!("Funding rate"), View::Level, Unit::Fine),
            big("CQ:BTC_OI", nt!("Open interest"), "$", 1.0),
            big("CQ:BTC_LIQ_LONG", nt!("Longs liquidated"), "$", 1.0),
            big("CQ:BTC_LIQ_SHORT", nt!("Shorts liquidated"), "$", 1.0),
            row("CQ:BTC_CB_PREMIUM", nt!("Coinbase premium"), View::Level, Unit::Fine),
            num("CQ:BTC_CB_GAP", nt!("Coinbase premium, $"), 2),
            num("CQ:BTC_TAKER_RATIO", nt!("Buyers over sellers (taker)"), 3),
            big("CQ:BTC_FUND_HOLDINGS", nt!("Held by funds"), "", 1.0),
            big("CQ:BTC_FUND_FLOW", nt!("Funds, daily change"), "", 1.0),
        ],
    },
    Group {
        name: nt!("Bitcoin cycle"),
        rows: &[
            num("BGEO:BTC_MVRV_ZSCORE", nt!("MVRV Z-score"), 2),
            num("BGEO:BTC_SOPR", nt!("Profit on coins spent (SOPR)"), 3),
            num("BGEO:BTC_STH_SOPR", nt!("SOPR, short-term holders"), 3),
            num("BGEO:BTC_LTH_SOPR", nt!("SOPR, long-term holders"), 3),
            num("BGEO:BTC_STH_MVRV", nt!("MVRV, short-term holders"), 2),
            num("BGEO:BTC_LTH_MVRV", nt!("MVRV, long-term holders"), 2),
            num("BGEO:BTC_PUELL", nt!("Puell multiple"), 2),
            pct("BGEO:BTC_SUPPLY_IN_PROFIT_PCT", nt!("Supply in profit")),
        ],
    },
    Group {
        name: nt!("Ethereum on-chain"),
        rows: &[
            num("CM:ETH_PRICE", nt!("Price, $"), 2),
            num("CM:ETH_REALIZED_PRICE", nt!("Average cost of holders, $"), 2),
            num("CM:ETH_MVRV", nt!("Price over that cost (MVRV)"), 2),
            num("CM:ETH_NUPL", nt!("Unrealized profit (NUPL)"), 2),
            big("CM:ETH_MKTCAP", nt!("Market cap"), "$", 1.0),
            big("CM:ETH_SUPPLY_EX", nt!("Held on exchanges"), "", 1.0),
            big("CM:ETH_FLOW_IN_EX", nt!("Sent to exchanges"), "", 1.0),
            big("CM:ETH_FLOW_OUT_EX", nt!("Taken from exchanges"), "", 1.0),
            big("CM:ETH_ADR_ACT", nt!("Active addresses"), "", 1.0),
            big("CM:ETH_TX_CNT", nt!("Transactions"), "", 1.0),
        ],
    },
    Group {
        name: nt!("Ethereum derivatives"),
        rows: &[
            pct("DERIBIT:ETH_DVOL", nt!("Implied volatility (DVOL)")),
            row("CQ:ETH_FUNDING", nt!("Funding rate"), View::Level, Unit::Fine),
            big("CQ:ETH_OI", nt!("Open interest"), "$", 1.0),
            big("CQ:ETH_LIQ_LONG", nt!("Longs liquidated"), "$", 1.0),
            big("CQ:ETH_LIQ_SHORT", nt!("Shorts liquidated"), "$", 1.0),
            row("CQ:ETH_CB_PREMIUM", nt!("Coinbase premium"), View::Level, Unit::Fine),
            num("CQ:ETH_CB_GAP", nt!("Coinbase premium, $"), 2),
        ],
    },
    Group {
        name: nt!("Networks (growthepie)"),
        rows: &[
            big("GTP:ETH_TX", nt!("Ethereum, transactions"), "", 1.0),
            big("GTP:BASE_TX", nt!("Base, transactions"), "", 1.0),
            big("GTP:ARB_TX", nt!("Arbitrum, transactions"), "", 1.0),
            big("GTP:OP_TX", nt!("Optimism, transactions"), "", 1.0),
            big("GTP:BASE_ADDRESSES", nt!("Base, active addresses"), "", 1.0),
            big("GTP:ARB_ADDRESSES", nt!("Arbitrum, active addresses"), "", 1.0),
            big("GTP:ETH_FEES", nt!("Ethereum, fees"), "$", 1.0),
            big("GTP:BASE_FEES", nt!("Base, fees"), "$", 1.0),
            big("GTP:ARB_FEES", nt!("Arbitrum, fees"), "$", 1.0),
            big("GTP:OP_FEES", nt!("Optimism, fees"), "$", 1.0),
        ],
    },
    Group {
        name: nt!("DeFi and stablecoins"),
        rows: &[
            big("LLAMA:TVL", nt!("Locked in DeFi"), "$", 1.0),
            big("LLAMA:TVL_ETH", nt!("Locked on Ethereum"), "$", 1.0),
            big("LLAMA:STABLE_MCAP", nt!("Dollar stablecoins"), "$", 1.0),
            big("LLAMA:STABLE_USDT", nt!("USDT"), "$", 1.0),
            big("LLAMA:STABLE_USDC", nt!("USDC"), "$", 1.0),
            big("LLAMA:FEE_CHAINS6_30D", nt!("Fees, six chains, 30-day mean"), "$", 1.0),
            big(
                "LLAMA:REV_CHAINS6_30D",
                nt!("Revenue, six chains, 30-day mean"),
                "$",
                1.0,
            ),
            pct("LLAMA:STABLE_USDT_DOM", nt!("USDT share of stablecoins")),
            pct("LLAMA:STABLE_USDC_DOM", nt!("USDC share of stablecoins")),
        ],
    },
];
/// A series' row, on whichever board lists it.
pub fn find(id: &str) -> Option<&'static Row> {
    Board::ALL
        .into_iter()
        .flat_map(|b| b.groups())
        .flat_map(|g| g.rows)
        .find(|r| r.id == id)
}
