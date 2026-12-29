//! Fills a throwaway `history.db` with made-up random walks for every
//! catalogue series, to look at Research without a network or keys:
//!
//!   cargo run -p opentern-data --example seed_history -- /tmp/x/history.db
//!   OPENTERN_DATA_DIR=/tmp/x OPENTERN_STILL=macro opentern --demo --data-dir /tmp/x/ws
//!
//! The values are invented. It refuses a file that already exists, so it
//! can never write into a real database.

use opentern_data::fred::Observation;
use opentern_data::history::History;

fn main() {
    let path = std::path::PathBuf::from(std::env::args().nth(1).expect("the file to create"));
    assert!(!path.exists(), "{} already exists", path.display());
    let mut h = History::open_at(&path).expect("open");
    let registered = [
        h.register_catalog(),
        h.register_europe_catalog(),
        h.register_onchain_catalog(),
        h.register_defi_catalog(),
        h.register_eia_catalog(),
        h.register_treasury_catalog(),
        h.register_fiscaldata_catalog(),
        h.register_imf_catalog(),
        h.register_cryptoquant_catalog(),
        h.register_nyfed_catalog(),
        h.register_cot_catalog(),
        h.register_bis_catalog(),
        h.register_deribit_catalog(),
        h.register_risk_catalog(),
        h.register_central_banks_catalog(),
        h.register_bls_catalog(),
        h.register_oecd_catalog(),
        h.register_world_bank_catalog(),
        h.register_fear_greed_catalog(),
        h.register_factors_catalog(),
        h.register_growthepie_catalog(),
        h.register_japan_catalog(),
        h.register_psd_catalog(),
        h.register_ofr_catalog(),
    ];
    for r in registered {
        r.expect("register");
    }
    let now = jiff::Timestamp::now().as_millisecond();
    let today = jiff::Zoned::now().date();
    let ids = h.series_ids();
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 20_001) as f64 / 10_000.0 - 1.0
    };
    for (id, units) in ids {
        let step = match h.frequency(&id).as_str() {
            "daily" => 1,
            "weekly" => 7,
            "monthly" => 30,
            "quarterly" => 91,
            _ => 365,
        };
        let years = 26;
        let n = years * 365 / step;
        let percent = units.starts_with("percent");
        let start = match units.as_str() {
            _ if percent => 3.0 + rnd(),
            u if u.starts_with("million") => 2_000_000.0,
            u if u.contains("ollars") => 5_000.0,
            _ => 100.0 + 20.0 * rnd(),
        };
        let mut v = start;
        let speed = (step as f64 / 365.0).sqrt();
        let obs: Vec<Observation> = (0..n)
            .rev()
            .filter_map(|back| {
                if percent {
                    v += speed * 1.1 * rnd() + (start - v) * 0.4 * step as f64 / 365.0;
                } else {
                    v *= 1.0 + 0.10 * speed * rnd() + 0.03 * step as f64 / 365.0;
                }
                let d = today.checked_sub(jiff::Span::new().days(i64::from(back * step))).ok()?;
                let d = if step >= 30 { d.first_of_month() } else { d };
                // USREC: two made-up recessions.
                let value = match id.as_str() {
                    "USREC" => f64::from(matches!(d.year(), 2008) || (d.year() == 2020 && (2..5).contains(&d.month()))),
                    _ => v,
                };
                Some(Observation {
                    date: d.to_string(),
                    value,
                    published: None,
                })
            })
            .collect();
        h.store(&id, &obs, now).expect("store");
    }
    // Made-up dates for a few releases, before and after today.
    let releases = [
        ("Unemployment Insurance Weekly Claims Report", -5),
        ("Personal Income and Outlays", -6),
        ("Surveys of Consumers", -8),
        ("Gross Domestic Product", -10),
        ("New Residential Construction", -12),
        ("Consumer Price Index", -18),
        ("Employment Situation", -25),
        ("Unemployment Insurance Weekly Claims Report", 2),
        ("Job Openings and Labor Turnover Survey", 7),
        ("Advance Monthly Sales for Retail and Food Services", 16),
        ("G.17 Industrial Production and Capacity Utilization", 17),
        ("Gross Domestic Product", 30),
    ]
    .map(|(name, days)| opentern_data::fred::Release {
        name: name.into(),
        date: today
            .checked_add(jiff::Span::new().days(days))
            .expect("date")
            .to_string(),
    });
    h.store_releases("fred", &releases).expect("releases");
    println!("{} series in {}", h.series_count(), path.display());
}
