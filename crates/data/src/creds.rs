//! Keys for the data providers that need an account. They come from the OS
//! keychain (the app reads them and hands them to the hub); `Debug` never
//! prints them.

#[derive(Clone, Default, PartialEq)]
pub struct Credentials {
    /// Alpaca market data: key id, secret, and whether the account has the
    /// paid SIP feed (else the free IEX feed).
    pub alpaca: Option<(String, String, bool)>,
    /// OANDA: API token, account id, and whether it's a live account (else
    /// practice).
    pub oanda: Option<(String, String, bool)>,
    /// Upstox access token (valid for a day).
    pub upstox: Option<String>,
    /// Interactive Brokers Client Portal gateway URL.
    pub ibkr: Option<String>,
    /// FRED (US macro series): the user's free API key.
    pub fred: Option<String>,
    /// CoinGecko Demo key (aggregate crypto breadth; adapter not
    /// wired yet, the key is only validated and kept).
    pub coingecko: Option<String>,
    /// Twelve Data Basic key (stocks/forex; adapter not wired yet).
    pub twelvedata: Option<String>,
    /// BGeometrics free key (Bitcoin on-chain cycle indicators).
    pub bgeometrics: Option<String>,
    /// EODHD Free key (European end-of-day bars, 20 calls/day).
    pub eodhd: Option<String>,
    /// EIA free key (energy spot prices and weekly inventories).
    pub eia: Option<String>,
    /// CryptoQuant Basic free key (daily derivatives series).
    pub cryptoquant: Option<String>,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let set = |b: bool| if b { "set" } else { "not set" };
        f.debug_struct("Credentials")
            .field("alpaca", &set(self.alpaca.is_some()))
            .field("oanda", &set(self.oanda.is_some()))
            .field("upstox", &set(self.upstox.is_some()))
            .field("ibkr", &self.ibkr)
            .field("fred", &set(self.fred.is_some()))
            .field("coingecko", &set(self.coingecko.is_some()))
            .field("twelvedata", &set(self.twelvedata.is_some()))
            .field("bgeometrics", &set(self.bgeometrics.is_some()))
            .field("eodhd", &set(self.eodhd.is_some()))
            .field("eia", &set(self.eia.is_some()))
            .field("cryptoquant", &set(self.cryptoquant.is_some()))
            .finish()
    }
}

/// Keychain entry names.
pub mod keys {
    pub const ALPACA_KEY: &str = "alpaca-key-id";
    pub const ALPACA_SECRET: &str = "alpaca-secret";
    pub const OANDA_TOKEN: &str = "oanda-token";
    pub const UPSTOX_TOKEN: &str = "upstox-token";
    pub const FRED_KEY: &str = "fred-api-key";
    pub const COINGECKO_KEY: &str = "coingecko-api-key";
    pub const TWELVEDATA_KEY: &str = "twelvedata-api-key";
    pub const BGEOMETRICS_KEY: &str = "bgeometrics-api-key";
    pub const EODHD_KEY: &str = "eodhd-api-key";
    pub const EIA_KEY: &str = "eia-api-key";
    pub const CRYPTOQUANT_KEY: &str = "cryptoquant-api-key";
    /// The proxy's password, when it has one (its address is a setting).
    pub const PROXY_PASSWORD: &str = "proxy-password";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_secrets() {
        let c = Credentials {
            alpaca: Some(("KEYID".into(), "SECRETXYZ".into(), false)),
            upstox: Some("TOKEN123".into()),
            ..Default::default()
        };
        let s = format!("{c:?}");
        assert!(!s.contains("SECRETXYZ") && !s.contains("TOKEN123") && !s.contains("KEYID"));
        assert!(s.contains("alpaca: \"set\""));
    }
}
