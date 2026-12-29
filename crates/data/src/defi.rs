//! DeFi aggregates and live DEX pairs, from two free sources
//! (terms checked 2026-12-22):
//!
//! - DeFiLlama (`api.llama.fi`, `stablecoins.llama.fi`): the
//!   official public API is free with no key and citing
//!   DeFiLlama as the source is asked for; its Terms of Use
//!   (effective 2025-06-24) licence the site and data for
//!   personal, non-commercial use and forbid reselling,
//!   republishing, competitive or commercial exploitation.
//!   So the daily TVL and stablecoin series below are stored
//!   only in the owner's local `history.db`, personal only,
//!   with attribution, and never exported or redistributed.
//!   The free API publishes no numeric rate limit in its
//!   reference; the sync asks spaced requests, the original
//!   four series at most twice a day and the fees/revenue and
//!   stablecoin-by-chain series (checked 2026-12-28) at most
//!   once a day, well inside any fair-use reading. The big
//!   all-chains fees overview (tens of MB) is never asked for:
//!   chain overviews exclude the breakdown chart, protocols
//!   use their summary endpoint, and the six-chain aggregate,
//!   its 7/30-day means, the revenue/fees ratio and stablecoin
//!   dominance are derived locally and labelled as such.
//! - DexScreener (`api.dexscreener.com`): no key, pair search
//!   at 300 requests/minute. Its API Terms (2023-08-18) allow
//!   commercial and non-commercial use but forbid reselling or
//!   making the API available to third parties and building a
//!   product whose primary purpose competes directly with
//!   DexScreener, and grant no ownership of the data. Storage
//!   is not expressly granted, so pairs are shown live only
//!   and nothing is stored: no candles, no history, no chart.
//!
//! Privacy: DeFiLlama receives the user's IP and the series
//! asked for; DexScreener receives the user's IP and the
//! search text. Nothing else leaves the computer.

use crate::fred::Observation;
use crate::onchain::Series;
use crate::provider::{self, Result, Shared};

const LLAMA_LICENCE: &str = "DeFiLlama public API, personal non-commercial use with attribution; local personal storage only, no export or redistribution.";
const LLAMA_SOURCE: &str = "DeFiLlama";

const fn llama(id: &'static str, name: &'static str, note: &'static str, metric: &'static str) -> Series {
    llama_units(id, name, note, metric, "US dollars")
}

const fn llama_units(
    id: &'static str,
    name: &'static str,
    note: &'static str,
    metric: &'static str,
    units: &'static str,
) -> Series {
    Series {
        id,
        name,
        category: "Crypto DeFi",
        source: LLAMA_SOURCE,
        units,
        frequency: "daily",
        adjusted: false,
        licence: LLAMA_LICENCE,
        note,
        metric,
    }
}

/// DeFiLlama daily series. `metric` is the free endpoint path,
/// copied from the official API reference; the chain name in
/// the two Ethereum paths is the reference's own example.
/// TVL excludes liquid staking and double-counted TVL, as the
/// endpoint documents. Stablecoin market cap is the
/// USD-pegged circulating total (`peggedUSD`).
pub const LLAMA_CATALOG: &[Series] = &[
    llama(
        "LLAMA:TVL",
        "DeFi total value locked, all chains (DeFiLlama)",
        "Historical TVL of DeFi on all chains, excluding liquid staking and double-counted TVL (api.llama.fi/v2/historicalChainTvl). Updated hourly at the source; stored daily.",
        "https://api.llama.fi/v2/historicalChainTvl",
    ),
    llama(
        "LLAMA:TVL_ETH",
        "Ethereum DeFi total value locked (DeFiLlama)",
        "Historical TVL of DeFi on Ethereum, excluding liquid staking and double-counted TVL (api.llama.fi/v2/historicalChainTvl/Ethereum). Updated hourly at the source; stored daily.",
        "https://api.llama.fi/v2/historicalChainTvl/Ethereum",
    ),
    llama(
        "LLAMA:STABLE_MCAP",
        "Stablecoin market cap, USD-pegged, all chains (DeFiLlama)",
        "Historical market-cap sum of USD-pegged stablecoins on all chains (stablecoins.llama.fi/stablecoincharts/all, peggedUSD). Updated hourly at the source; stored daily.",
        "https://stablecoins.llama.fi/stablecoincharts/all",
    ),
    llama(
        "LLAMA:STABLE_ETH",
        "Stablecoin market cap on Ethereum, USD-pegged (DeFiLlama)",
        "Historical market-cap sum of USD-pegged stablecoins on Ethereum (stablecoins.llama.fi/stablecoincharts/Ethereum, peggedUSD). Updated hourly at the source; stored daily.",
        "https://stablecoins.llama.fi/stablecoincharts/Ethereum",
    ),
    llama(
        "LLAMA:FEE_ETH",
        "Ethereum DeFi protocol fees, daily (DeFiLlama)",
        "Daily fees of DeFi protocols on Ethereum (api.llama.fi/overview/fees/Ethereum, dataType=dailyFees, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/Ethereum?dataType=dailyFees&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:REV_ETH",
        "Ethereum DeFi protocol revenue, daily (DeFiLlama)",
        "Daily revenue of DeFi protocols on Ethereum (api.llama.fi/overview/fees/Ethereum, dataType=dailyRevenue, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/Ethereum?dataType=dailyRevenue&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:FEE_SOL",
        "Solana DeFi protocol fees, daily (DeFiLlama)",
        "Daily fees of DeFi protocols on Solana (api.llama.fi/overview/fees/Solana, dataType=dailyFees, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/Solana?dataType=dailyFees&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:REV_SOL",
        "Solana DeFi protocol revenue, daily (DeFiLlama)",
        "Daily revenue of DeFi protocols on Solana (api.llama.fi/overview/fees/Solana, dataType=dailyRevenue, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/Solana?dataType=dailyRevenue&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:FEE_BSC",
        "BSC DeFi protocol fees, daily (DeFiLlama)",
        "Daily fees of DeFi protocols on BSC (api.llama.fi/overview/fees/BSC, dataType=dailyFees, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/BSC?dataType=dailyFees&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:REV_BSC",
        "BSC DeFi protocol revenue, daily (DeFiLlama)",
        "Daily revenue of DeFi protocols on BSC (api.llama.fi/overview/fees/BSC, dataType=dailyRevenue, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/BSC?dataType=dailyRevenue&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:FEE_ARB",
        "Arbitrum DeFi protocol fees, daily (DeFiLlama)",
        "Daily fees of DeFi protocols on Arbitrum (api.llama.fi/overview/fees/Arbitrum, dataType=dailyFees, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/Arbitrum?dataType=dailyFees&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:REV_ARB",
        "Arbitrum DeFi protocol revenue, daily (DeFiLlama)",
        "Daily revenue of DeFi protocols on Arbitrum (api.llama.fi/overview/fees/Arbitrum, dataType=dailyRevenue, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/Arbitrum?dataType=dailyRevenue&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:FEE_BASE",
        "Base DeFi protocol fees, daily (DeFiLlama)",
        "Daily fees of DeFi protocols on Base (api.llama.fi/overview/fees/Base, dataType=dailyFees, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/Base?dataType=dailyFees&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:REV_BASE",
        "Base DeFi protocol revenue, daily (DeFiLlama)",
        "Daily revenue of DeFi protocols on Base (api.llama.fi/overview/fees/Base, dataType=dailyRevenue, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/Base?dataType=dailyRevenue&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:FEE_TRON",
        "Tron DeFi protocol fees, daily (DeFiLlama)",
        "Daily fees of DeFi protocols on Tron (api.llama.fi/overview/fees/Tron, dataType=dailyFees, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/Tron?dataType=dailyFees&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:REV_TRON",
        "Tron DeFi protocol revenue, daily (DeFiLlama)",
        "Daily revenue of DeFi protocols on Tron (api.llama.fi/overview/fees/Tron, dataType=dailyRevenue, breakdown chart excluded). Stored daily, personal only.",
        "https://api.llama.fi/overview/fees/Tron?dataType=dailyRevenue&excludeTotalDataChartBreakdown=true",
    ),
    llama(
        "LLAMA:FEE_TETHER",
        "Tether fees, daily (DeFiLlama)",
        "Daily fees of Tether as DeFiLlama models it (api.llama.fi/summary/fees/tether, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/tether?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_TETHER",
        "Tether revenue, daily (DeFiLlama)",
        "Daily revenue of Tether as DeFiLlama models it (api.llama.fi/summary/fees/tether, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/tether?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_TETHER",
        "Tether holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Tether as DeFiLlama models it (api.llama.fi/summary/fees/tether, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/tether?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_CIRCLE",
        "Circle USDC fees, daily (DeFiLlama)",
        "Daily fees of Circle USDC as DeFiLlama models it (api.llama.fi/summary/fees/circle-usdc, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/circle-usdc?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_CIRCLE",
        "Circle USDC revenue, daily (DeFiLlama)",
        "Daily revenue of Circle USDC as DeFiLlama models it (api.llama.fi/summary/fees/circle-usdc, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/circle-usdc?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_CIRCLE",
        "Circle USDC holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Circle USDC as DeFiLlama models it (api.llama.fi/summary/fees/circle-usdc, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/circle-usdc?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_HYPERLIQUID",
        "Hyperliquid Perps fees, daily (DeFiLlama)",
        "Daily fees of Hyperliquid Perps as DeFiLlama models it (api.llama.fi/summary/fees/hyperliquid-perps, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/hyperliquid-perps?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_HYPERLIQUID",
        "Hyperliquid Perps revenue, daily (DeFiLlama)",
        "Daily revenue of Hyperliquid Perps as DeFiLlama models it (api.llama.fi/summary/fees/hyperliquid-perps, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/hyperliquid-perps?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_HYPERLIQUID",
        "Hyperliquid Perps holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Hyperliquid Perps as DeFiLlama models it (api.llama.fi/summary/fees/hyperliquid-perps, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/hyperliquid-perps?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_AAVE",
        "Aave V3 fees, daily (DeFiLlama)",
        "Daily fees of Aave V3 as DeFiLlama models it (api.llama.fi/summary/fees/aave-v3, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/aave-v3?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_AAVE",
        "Aave V3 revenue, daily (DeFiLlama)",
        "Daily revenue of Aave V3 as DeFiLlama models it (api.llama.fi/summary/fees/aave-v3, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/aave-v3?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_AAVE",
        "Aave V3 holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Aave V3 as DeFiLlama models it (api.llama.fi/summary/fees/aave-v3, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/aave-v3?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_MORPHO",
        "Morpho Blue fees, daily (DeFiLlama)",
        "Daily fees of Morpho Blue as DeFiLlama models it (api.llama.fi/summary/fees/morpho-blue, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/morpho-blue?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_MORPHO",
        "Morpho Blue revenue, daily (DeFiLlama)",
        "Daily revenue of Morpho Blue as DeFiLlama models it (api.llama.fi/summary/fees/morpho-blue, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/morpho-blue?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_MORPHO",
        "Morpho Blue holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Morpho Blue as DeFiLlama models it (api.llama.fi/summary/fees/morpho-blue, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/morpho-blue?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_LIDO",
        "Lido Liquid Staking fees, daily (DeFiLlama)",
        "Daily fees of Lido Liquid Staking as DeFiLlama models it (api.llama.fi/summary/fees/lido-liquid-staking, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/lido-liquid-staking?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_LIDO",
        "Lido Liquid Staking revenue, daily (DeFiLlama)",
        "Daily revenue of Lido Liquid Staking as DeFiLlama models it (api.llama.fi/summary/fees/lido-liquid-staking, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/lido-liquid-staking?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_LIDO",
        "Lido Liquid Staking holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Lido Liquid Staking as DeFiLlama models it (api.llama.fi/summary/fees/lido-liquid-staking, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/lido-liquid-staking?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_SKY",
        "Sky Lending fees, daily (DeFiLlama)",
        "Daily fees of Sky Lending as DeFiLlama models it (api.llama.fi/summary/fees/sky-lending, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/sky-lending?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_SKY",
        "Sky Lending revenue, daily (DeFiLlama)",
        "Daily revenue of Sky Lending as DeFiLlama models it (api.llama.fi/summary/fees/sky-lending, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/sky-lending?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_SKY",
        "Sky Lending holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Sky Lending as DeFiLlama models it (api.llama.fi/summary/fees/sky-lending, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/sky-lending?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_UNIV3",
        "Uniswap V3 fees, daily (DeFiLlama)",
        "Daily fees of Uniswap V3 as DeFiLlama models it (api.llama.fi/summary/fees/uniswap-v3, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/uniswap-v3?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_UNIV3",
        "Uniswap V3 revenue, daily (DeFiLlama)",
        "Daily revenue of Uniswap V3 as DeFiLlama models it (api.llama.fi/summary/fees/uniswap-v3, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/uniswap-v3?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_UNIV3",
        "Uniswap V3 holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Uniswap V3 as DeFiLlama models it (api.llama.fi/summary/fees/uniswap-v3, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/uniswap-v3?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_UNIV4",
        "Uniswap V4 fees, daily (DeFiLlama)",
        "Daily fees of Uniswap V4 as DeFiLlama models it (api.llama.fi/summary/fees/uniswap-v4, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/uniswap-v4?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_UNIV4",
        "Uniswap V4 revenue, daily (DeFiLlama)",
        "Daily revenue of Uniswap V4 as DeFiLlama models it (api.llama.fi/summary/fees/uniswap-v4, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/uniswap-v4?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_UNIV4",
        "Uniswap V4 holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Uniswap V4 as DeFiLlama models it (api.llama.fi/summary/fees/uniswap-v4, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/uniswap-v4?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_ETHENA",
        "Ethena USDe fees, daily (DeFiLlama)",
        "Daily fees of Ethena USDe as DeFiLlama models it (api.llama.fi/summary/fees/ethena-usde, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/ethena-usde?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_ETHENA",
        "Ethena USDe revenue, daily (DeFiLlama)",
        "Daily revenue of Ethena USDe as DeFiLlama models it (api.llama.fi/summary/fees/ethena-usde, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/ethena-usde?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_ETHENA",
        "Ethena USDe holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Ethena USDe as DeFiLlama models it (api.llama.fi/summary/fees/ethena-usde, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/ethena-usde?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_JUPITER",
        "Jupiter Perpetual Exchange fees, daily (DeFiLlama)",
        "Daily fees of Jupiter Perpetual Exchange as DeFiLlama models it (api.llama.fi/summary/fees/jupiter-perpetual-exchange, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/jupiter-perpetual-exchange?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_JUPITER",
        "Jupiter Perpetual Exchange revenue, daily (DeFiLlama)",
        "Daily revenue of Jupiter Perpetual Exchange as DeFiLlama models it (api.llama.fi/summary/fees/jupiter-perpetual-exchange, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/jupiter-perpetual-exchange?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_JUPITER",
        "Jupiter Perpetual Exchange holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of Jupiter Perpetual Exchange as DeFiLlama models it (api.llama.fi/summary/fees/jupiter-perpetual-exchange, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/jupiter-perpetual-exchange?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:FEE_PUMP",
        "pump.fun fees, daily (DeFiLlama)",
        "Daily fees of pump.fun as DeFiLlama models it (api.llama.fi/summary/fees/pump.fun, dataType=dailyFees). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/pump.fun?dataType=dailyFees",
    ),
    llama(
        "LLAMA:REV_PUMP",
        "pump.fun revenue, daily (DeFiLlama)",
        "Daily revenue of pump.fun as DeFiLlama models it (api.llama.fi/summary/fees/pump.fun, dataType=dailyRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/pump.fun?dataType=dailyRevenue",
    ),
    llama(
        "LLAMA:HOLDER_PUMP",
        "pump.fun holders revenue, daily (DeFiLlama)",
        "Daily holders revenue of pump.fun as DeFiLlama models it (api.llama.fi/summary/fees/pump.fun, dataType=dailyHoldersRevenue). Stored daily, personal only; methodology is DeFiLlama's, not the protocol's accounts.",
        "https://api.llama.fi/summary/fees/pump.fun?dataType=dailyHoldersRevenue",
    ),
    llama(
        "LLAMA:STABLE_USDT",
        "USDT market cap, all chains (DeFiLlama)",
        "Historical USD-pegged circulating total of USDT on all chains (stablecoins.llama.fi/stablecoincharts/all?stablecoin=1, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/all?stablecoin=1",
    ),
    llama(
        "LLAMA:STABLE_USDT_ETH",
        "USDT market cap on Ethereum (DeFiLlama)",
        "Historical USD-pegged circulating total of USDT on Ethereum (stablecoins.llama.fi/stablecoincharts/Ethereum?stablecoin=1, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/Ethereum?stablecoin=1",
    ),
    llama(
        "LLAMA:STABLE_USDT_SOL",
        "USDT market cap on Solana (DeFiLlama)",
        "Historical USD-pegged circulating total of USDT on Solana (stablecoins.llama.fi/stablecoincharts/Solana?stablecoin=1, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/Solana?stablecoin=1",
    ),
    llama(
        "LLAMA:STABLE_USDT_BSC",
        "USDT market cap on BSC (DeFiLlama)",
        "Historical USD-pegged circulating total of USDT on BSC (stablecoins.llama.fi/stablecoincharts/BSC?stablecoin=1, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/BSC?stablecoin=1",
    ),
    llama(
        "LLAMA:STABLE_USDT_ARB",
        "USDT market cap on Arbitrum (DeFiLlama)",
        "Historical USD-pegged circulating total of USDT on Arbitrum (stablecoins.llama.fi/stablecoincharts/Arbitrum?stablecoin=1, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/Arbitrum?stablecoin=1",
    ),
    llama(
        "LLAMA:STABLE_USDT_BASE",
        "USDT market cap on Base (DeFiLlama)",
        "Historical USD-pegged circulating total of USDT on Base (stablecoins.llama.fi/stablecoincharts/Base?stablecoin=1, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/Base?stablecoin=1",
    ),
    llama(
        "LLAMA:STABLE_USDT_TRON",
        "USDT market cap on Tron (DeFiLlama)",
        "Historical USD-pegged circulating total of USDT on Tron (stablecoins.llama.fi/stablecoincharts/Tron?stablecoin=1, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/Tron?stablecoin=1",
    ),
    llama(
        "LLAMA:STABLE_USDC",
        "USDC market cap, all chains (DeFiLlama)",
        "Historical USD-pegged circulating total of USDC on all chains (stablecoins.llama.fi/stablecoincharts/all?stablecoin=2, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/all?stablecoin=2",
    ),
    llama(
        "LLAMA:STABLE_USDC_ETH",
        "USDC market cap on Ethereum (DeFiLlama)",
        "Historical USD-pegged circulating total of USDC on Ethereum (stablecoins.llama.fi/stablecoincharts/Ethereum?stablecoin=2, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/Ethereum?stablecoin=2",
    ),
    llama(
        "LLAMA:STABLE_USDC_SOL",
        "USDC market cap on Solana (DeFiLlama)",
        "Historical USD-pegged circulating total of USDC on Solana (stablecoins.llama.fi/stablecoincharts/Solana?stablecoin=2, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/Solana?stablecoin=2",
    ),
    llama(
        "LLAMA:STABLE_USDC_BSC",
        "USDC market cap on BSC (DeFiLlama)",
        "Historical USD-pegged circulating total of USDC on BSC (stablecoins.llama.fi/stablecoincharts/BSC?stablecoin=2, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/BSC?stablecoin=2",
    ),
    llama(
        "LLAMA:STABLE_USDC_ARB",
        "USDC market cap on Arbitrum (DeFiLlama)",
        "Historical USD-pegged circulating total of USDC on Arbitrum (stablecoins.llama.fi/stablecoincharts/Arbitrum?stablecoin=2, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/Arbitrum?stablecoin=2",
    ),
    llama(
        "LLAMA:STABLE_USDC_BASE",
        "USDC market cap on Base (DeFiLlama)",
        "Historical USD-pegged circulating total of USDC on Base (stablecoins.llama.fi/stablecoincharts/Base?stablecoin=2, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/Base?stablecoin=2",
    ),
    llama(
        "LLAMA:STABLE_USDC_TRON",
        "USDC market cap on Tron (DeFiLlama)",
        "Historical USD-pegged circulating total of USDC on Tron (stablecoins.llama.fi/stablecoincharts/Tron?stablecoin=2, peggedUSD). Stored daily, personal only.",
        "https://stablecoins.llama.fi/stablecoincharts/Tron?stablecoin=2",
    ),
    llama(
        "LLAMA:FEE_CHAINS6",
        "DeFi fees, six main chains, daily (derived locally)",
        "Sum of LLAMA:FEE_ETH/SOL/BSC/ARB/BASE/TRON for the same day, derived on this computer from DeFiLlama chain series. Partial aggregate of six chains, not all chains.",
        "derived:sum:FEE_ETH,FEE_SOL,FEE_BSC,FEE_ARB,FEE_BASE,FEE_TRON",
    ),
    llama(
        "LLAMA:REV_CHAINS6",
        "DeFi revenue, six main chains, daily (derived locally)",
        "Sum of LLAMA:REV_ETH/SOL/BSC/ARB/BASE/TRON for the same day, derived on this computer from DeFiLlama chain series. Partial aggregate of six chains, not all chains.",
        "derived:sum:REV_ETH,REV_SOL,REV_BSC,REV_ARB,REV_BASE,REV_TRON",
    ),
    llama_units(
        "LLAMA:REV_FEE_RATIO_CHAINS6",
        "DeFi revenue/fees ratio, six main chains (derived locally)",
        "LLAMA:REV_CHAINS6 as a percentage of LLAMA:FEE_CHAINS6 for the same day, derived on this computer.",
        "derived:ratio_pct:REV_CHAINS6,FEE_CHAINS6",
        "percent",
    ),
    llama(
        "LLAMA:FEE_CHAINS6_7D",
        "DeFi fees, six main chains, 7-day mean (derived locally)",
        "Trailing 7-day mean of LLAMA:FEE_CHAINS6, derived on this computer; needs all 7 days.",
        "derived:mean7:FEE_CHAINS6",
    ),
    llama(
        "LLAMA:FEE_CHAINS6_30D",
        "DeFi fees, six main chains, 30-day mean (derived locally)",
        "Trailing 30-day mean of LLAMA:FEE_CHAINS6, derived on this computer; needs all 30 days.",
        "derived:mean30:FEE_CHAINS6",
    ),
    llama(
        "LLAMA:REV_CHAINS6_7D",
        "DeFi revenue, six main chains, 7-day mean (derived locally)",
        "Trailing 7-day mean of LLAMA:REV_CHAINS6, derived on this computer; needs all 7 days.",
        "derived:mean7:REV_CHAINS6",
    ),
    llama(
        "LLAMA:REV_CHAINS6_30D",
        "DeFi revenue, six main chains, 30-day mean (derived locally)",
        "Trailing 30-day mean of LLAMA:REV_CHAINS6, derived on this computer; needs all 30 days.",
        "derived:mean30:REV_CHAINS6",
    ),
    llama_units(
        "LLAMA:STABLE_USDT_DOM",
        "USDT dominance of USD stablecoins (derived locally)",
        "LLAMA:STABLE_USDT as a percentage of LLAMA:STABLE_MCAP for the same day, derived on this computer from DeFiLlama series.",
        "derived:ratio_pct:STABLE_USDT,STABLE_MCAP",
        "percent",
    ),
    llama_units(
        "LLAMA:STABLE_USDC_DOM",
        "USDC dominance of USD stablecoins (derived locally)",
        "LLAMA:STABLE_USDC as a percentage of LLAMA:STABLE_MCAP for the same day, derived on this computer from DeFiLlama series.",
        "derived:ratio_pct:STABLE_USDC,STABLE_MCAP",
        "percent",
    ),
];

pub fn llama_series(id: &str) -> Option<&'static Series> {
    LLAMA_CATALOG.iter().find(|s| s.id == id)
}

/// A DeFiLlama `date` field (unix seconds, number or numeric
/// string) as a UTC `YYYY-MM-DD` period.
fn period_date(v: &serde_json::Value) -> Option<String> {
    let secs = provider::num(v)?;
    if !secs.is_finite() || secs <= 0.0 {
        return None;
    }
    Some(crate::history::today_utc((secs as i64).saturating_mul(1_000)))
}

/// One observation per day, oldest first: the source updates
/// hourly, so when a reply carries several points for one day
/// the last one wins and nothing is averaged or invented.
fn daily(mut rows: Vec<Observation>) -> Vec<Observation> {
    rows.sort_by(|a, b| a.date.cmp(&b.date));
    let mut out: Vec<Observation> = Vec::with_capacity(rows.len());
    for row in rows {
        match out.last_mut() {
            Some(last) if last.date == row.date => last.value = row.value,
            _ => out.push(row),
        }
    }
    out
}

/// Parses a `historicalChainTvl` reply: an array of
/// `{date, tvl}`. Nulls and non-positive values are skipped,
/// never stored as zero.
pub fn parse_tvl(v: &serde_json::Value) -> Vec<Observation> {
    let Some(rows) = v.as_array() else {
        return Vec::new();
    };
    daily(
        rows.iter()
            .filter_map(|row| {
                let date = period_date(&row["date"])?;
                let value = provider::num(&row["tvl"]).filter(|n| n.is_finite() && *n > 0.0)?;
                Some(Observation {
                    date,
                    value,
                    published: None,
                })
            })
            .collect(),
    )
}

/// Parses a `stablecoincharts` reply: an array of
/// `{date, totalCirculating: {peggedUSD}}` (some replies also
/// carry the USD-valued twin `totalCirculatingUSD`, preferred
/// when present). Only the USD-pegged total is stored, in US
/// dollars; other pegs are never mixed in.
pub fn parse_stablecoins(v: &serde_json::Value) -> Vec<Observation> {
    let Some(rows) = v.as_array() else {
        return Vec::new();
    };
    daily(
        rows.iter()
            .filter_map(|row| {
                let date = period_date(&row["date"])?;
                let value = provider::num(&row["totalCirculatingUSD"]["peggedUSD"])
                    .or_else(|| provider::num(&row["totalCirculating"]["peggedUSD"]))
                    .or_else(|| provider::num(&row["totalCirculating"]))
                    .filter(|n| n.is_finite() && *n > 0.0)?;
                Some(Observation {
                    date,
                    value,
                    published: None,
                })
            })
            .collect(),
    )
}

/// Parses a fees/revenue reply (`overview/fees` or
/// `summary/fees`): `totalDataChart` is `[[unix, value], …]`.
/// Nulls and non-finite values are skipped, never stored as
/// zero; a genuine zero or negative revenue day is kept.
pub fn parse_fees(v: &serde_json::Value) -> Vec<Observation> {
    let Some(rows) = v["totalDataChart"].as_array() else {
        return Vec::new();
    };
    daily(
        rows.iter()
            .filter_map(|row| {
                let pair = row.as_array()?;
                let date = period_date(pair.first()?)?;
                let value = provider::num(pair.get(1)?).filter(|n| n.is_finite())?;
                Some(Observation {
                    date,
                    value,
                    published: None,
                })
            })
            .collect(),
    )
}

/// Whether a catalogue series is derived on this computer
/// (its `metric` is a `derived:` recipe, never a URL).
pub fn is_derived(s: &Series) -> bool {
    s.metric.starts_with("derived:")
}

/// Fetches one DeFiLlama series' whole daily history (a few
/// thousand points; the upsert deduplicates by period, so
/// re-downloading is also how revisions land). Derived series
/// are never fetched: `history` computes them from the stored
/// legs after a sync.
pub fn fetch_defillama(s: &Series) -> Result<Vec<Observation>> {
    if is_derived(s) {
        return Ok(Vec::new());
    }
    let v = provider::get_json(&Shared, s.metric)?;
    Ok(if s.id.starts_with("LLAMA:STABLE") {
        parse_stablecoins(&v)
    } else if s.metric.contains("/overview/fees") || s.metric.contains("/summary/fees") {
        parse_fees(&v)
    } else {
        parse_tvl(&v)
    })
}

/// Derives one `derived:` series from its legs' stored
/// observations (each leg oldest first, one value per day):
/// `sum:` needs every leg that day, `ratio_pct:` is
/// `100 * a / b` with a non-zero denominator, and
/// `mean7:`/`mean30:` are trailing means needing the full
/// window of consecutive stored days. Nothing is invented
/// for a missing day.
pub fn derive(metric: &str, legs: &[Vec<Observation>]) -> Vec<Observation> {
    let Some(recipe) = metric.strip_prefix("derived:") else {
        return Vec::new();
    };
    let Some((kind, _)) = recipe.split_once(':') else {
        return Vec::new();
    };
    match kind {
        "sum" | "ratio_pct" => {
            if legs.is_empty() || (kind == "ratio_pct" && legs.len() != 2) {
                return Vec::new();
            }
            legs[0]
                .iter()
                .filter_map(|first| {
                    let mut values = vec![first.value];
                    for leg in &legs[1..] {
                        values.push(leg.iter().find(|o| o.date == first.date).map(|o| o.value)?);
                    }
                    let value = if kind == "sum" {
                        values.iter().sum()
                    } else if values[1] != 0.0 {
                        100.0 * values[0] / values[1]
                    } else {
                        return None;
                    };
                    value.is_finite().then(|| Observation {
                        date: first.date.clone(),
                        value,
                        published: None,
                    })
                })
                .collect()
        }
        "mean7" | "mean30" => {
            let window = if kind == "mean7" { 7 } else { 30 };
            let Some(leg) = legs.first() else {
                return Vec::new();
            };
            if leg.len() < window {
                return Vec::new();
            }
            leg.windows(window)
                .filter_map(|w| {
                    // Consecutive calendar days only: a gap
                    // breaks the mean instead of stretching it.
                    let consecutive = w
                        .windows(2)
                        .all(|pair| crate::history::add_days(&pair[0].date, 1) == pair[1].date);
                    consecutive.then(|| Observation {
                        date: w[window - 1].date.clone(),
                        value: w.iter().map(|o| o.value).sum::<f64>() / window as f64,
                        published: None,
                    })
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The leg series ids of a `derived:` recipe, in order.
pub fn derived_legs(metric: &str) -> Vec<String> {
    metric
        .strip_prefix("derived:")
        .and_then(|r| r.split_once(':'))
        .map(|(_, legs)| legs.split(',').map(|leg| format!("LLAMA:{leg}")).collect())
        .unwrap_or_default()
}

/// Blockworks dashboards to open in the system browser with
/// the owner's own free account. Links only: Blockworks'
/// terms (checked 2026-12-28) licence data for internal
/// business use, with no free API data and deletion on
/// termination, so nothing is scraped, downloaded or stored
/// from Blockworks; the free account is read on its own site.
/// The list is editable in Settings; these are the defaults.
pub const BLOCKWORKS_LINKS: &[(&str, &str)] = &[
    ("Blockworks Intel", "https://app.blockworks.com/"),
    ("ETF dashboards", "https://app.blockworks.com/analytics/etf"),
    ("Stablecoins", "https://app.blockworks.com/analytics/stablecoins"),
    ("Protocol revenue", "https://app.blockworks.com/analytics/dashboards"),
    ("Lending", "https://app.blockworks.com/analytics/lending"),
];

/// Parses the editable Blockworks link list (`Label | URL`
/// per line). Only `https://app.blockworks.com/` or
/// `https://blockworks.com/` URLs survive, so an edited list
/// can never turn the button into an arbitrary launcher.
pub fn parse_blockworks_links(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (label, url) = line.split_once('|')?;
            let (label, url) = (label.trim(), url.trim());
            (!label.is_empty()
                && (url.starts_with("https://app.blockworks.com/") || url.starts_with("https://blockworks.com/")))
            .then(|| (label.to_string(), url.to_string()))
        })
        .collect()
}

/// One manually recorded observation (`BW:…`): a value the
/// owner transcribed or imported from their own CSV. Stored
/// locally only, personal only, never exported.
#[derive(Clone, Debug, PartialEq)]
pub struct ManualRow {
    pub series_id: String,
    pub date: String,
    pub value: f64,
    pub note: String,
}

/// Parses manual CSV (`series,date,value[,note]` per line, an
/// optional header row is skipped). Series must be `BW:NAME`
/// (upper-case letters, digits and `_`), dates `YYYY-MM-DD`.
/// Bad lines are reported by number, never guessed; duplicate
/// (series, date) lines keep the last one.
pub fn parse_manual_csv(text: &str) -> (Vec<ManualRow>, Vec<usize>) {
    let mut out: Vec<ManualRow> = Vec::new();
    let mut bad: Vec<usize> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.to_lowercase().starts_with("series,") {
            continue;
        }
        let fields: Vec<&str> = line.splitn(4, ',').map(str::trim).collect();
        let parsed = (fields.len() >= 3).then(|| {
            let id = fields[0].to_uppercase();
            let name = id.strip_prefix("BW:")?;
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            {
                return None;
            }
            let date = fields[1];
            if date.len() != 10 || crate::history::add_days(date, 0) != date {
                return None;
            }
            let value: f64 = fields[2].parse().ok()?;
            if !value.is_finite() {
                return None;
            }
            Some(ManualRow {
                series_id: id,
                date: date.to_string(),
                value,
                note: fields.get(3).unwrap_or(&"").to_string(),
            })
        });
        match parsed.flatten() {
            Some(row) => {
                out.retain(|r| !(r.series_id == row.series_id && r.date == row.date));
                out.push(row);
            }
            None => bad.push(i + 1),
        }
    }
    out.sort_by(|a, b| (&a.series_id, &a.date).cmp(&(&b.series_id, &b.date)));
    (out, bad)
}

/// One live DEX pair as DexScreener reports it right now.
/// Shown, never stored.
#[derive(Clone, Debug, PartialEq)]
pub struct DexPair {
    pub chain_id: String,
    pub dex_id: String,
    pub pair_address: String,
    pub base_symbol: String,
    pub quote_symbol: String,
    /// Price of the base token in US dollars, when quoted.
    pub price_usd: Option<f64>,
    pub liquidity_usd: Option<f64>,
    pub volume_h24_usd: Option<f64>,
    pub price_change_h24_pct: Option<f64>,
    pub market_cap_usd: Option<f64>,
    /// The pair's page on dexscreener.com (attribution link);
    /// empty when the reply's URL is not on that host.
    pub url: String,
}

/// Percent-encodes a search query for the URL (unreserved
/// characters pass through, everything else is `%XX`).
fn encode_query(q: &str) -> String {
    let mut out = String::with_capacity(q.len());
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The DexScreener pair-search URL for a token, pair or
/// address query (300 requests/minute, no key).
pub fn dex_search_url(query: &str) -> String {
    format!(
        "https://api.dexscreener.com/latest/dex/search?q={}",
        encode_query(query.trim())
    )
}

/// Parses a pair-search reply (`{schemaVersion, pairs: […]}`),
/// most liquid first. Rows without both token symbols are
/// skipped rather than guessed; missing numbers stay missing.
pub fn parse_dex_pairs(v: &serde_json::Value) -> Vec<DexPair> {
    let rows = v["pairs"].as_array().cloned().unwrap_or_default();
    let text = |row: &serde_json::Value, key: &str| row[key].as_str().unwrap_or_default().to_string();
    let num = |v: &serde_json::Value| provider::num(v).filter(|n| n.is_finite());
    let mut out: Vec<DexPair> = rows
        .iter()
        .filter_map(|row| {
            let base_symbol = text(&row["baseToken"], "symbol");
            let quote_symbol = text(&row["quoteToken"], "symbol");
            if base_symbol.is_empty() || quote_symbol.is_empty() {
                return None;
            }
            let url = text(row, "url");
            Some(DexPair {
                chain_id: text(row, "chainId"),
                dex_id: text(row, "dexId"),
                pair_address: text(row, "pairAddress"),
                base_symbol,
                quote_symbol,
                price_usd: num(&row["priceUsd"]),
                liquidity_usd: num(&row["liquidity"]["usd"]),
                volume_h24_usd: num(&row["volume"]["h24"]),
                price_change_h24_pct: num(&row["priceChange"]["h24"]),
                market_cap_usd: num(&row["marketCap"]).or_else(|| num(&row["fdv"])),
                url: if url.starts_with("https://dexscreener.com/") {
                    url
                } else {
                    String::new()
                },
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.liquidity_usd
            .unwrap_or(0.0)
            .partial_cmp(&a.liquidity_usd.unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out.truncate(20);
    out
}

/// Searches DexScreener pairs live. Returns the pairs and
/// when they were fetched (ms), for the provenance line; the
/// result is for display only and is never stored.
pub fn search_dex_pairs(query: &str) -> Result<(Vec<DexPair>, i64)> {
    if query.trim().is_empty() {
        return Ok((Vec::new(), provider::now_ms()));
    }
    let v = provider::get_json(&Shared, &dex_search_url(query))?;
    Ok((parse_dex_pairs(&v), provider::now_ms()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_small_honest_and_keyless() {
        assert_eq!(LLAMA_CATALOG.len(), 75);
        for s in LLAMA_CATALOG {
            assert!(s.id.starts_with("LLAMA:"), "{}", s.id);
            assert!(matches!(s.units, "US dollars" | "percent"), "{}", s.id);
            assert_eq!(s.frequency, "daily");
            assert!(s.licence.contains("personal non-commercial"), "{}", s.id);
            assert!(s.licence.contains("no export"), "{}", s.id);
            // Only the official free hosts, no key in any URL;
            // derived series carry a recipe, never a URL.
            assert!(
                s.metric.starts_with("https://api.llama.fi/")
                    || s.metric.starts_with("https://stablecoins.llama.fi/")
                    || is_derived(s),
                "{}",
                s.metric
            );
            assert!(!s.metric.contains("pro-api"), "{}", s.metric);
        }
        assert!(llama_series("LLAMA:TVL").is_some());
        assert!(llama_series("LLAMA:FEE_ETH").is_some());
        assert!(llama_series("LLAMA:REV_UNIV3").is_some());
        assert!(llama_series("LLAMA:HOLDER_AAVE").is_some());
        assert!(llama_series("LLAMA:STABLE_USDT_TRON").is_some());
        assert!(is_derived(llama_series("LLAMA:FEE_CHAINS6").unwrap()));
        assert_eq!(
            derived_legs("derived:ratio_pct:STABLE_USDT,STABLE_MCAP"),
            ["LLAMA:STABLE_USDT", "LLAMA:STABLE_MCAP"]
        );
        assert!(llama_series("LLAMA:NOPE").is_none());
    }

    #[test]
    fn parses_tvl_days_last_point_wins() {
        // 2026-12-20 and 2026-12-21 UTC, the second day twice
        // (hourly updates): the last point of the day is kept.
        let v: serde_json::Value = serde_json::from_str(
            r#"[
              {"date": 1797724800, "tvl": 100.0},
              {"date": "1797811200", "tvl": 110.0},
              {"date": 1797822000, "tvl": 120.0},
              {"date": 1797897600, "tvl": null},
              {"date": 1797897600, "tvl": 0},
              {"tvl": 5}
            ]"#,
        )
        .unwrap();
        let obs = parse_tvl(&v);
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].date, "2026-12-20");
        assert_eq!(obs[0].value, 100.0);
        assert_eq!(obs[1].date, "2026-12-21");
        assert_eq!(obs[1].value, 120.0);
        assert_eq!(obs[1].published, None);
        assert!(parse_tvl(&serde_json::json!({"error": "x"})).is_empty());
    }

    #[test]
    fn parses_stablecoin_usd_pegged_total_only() {
        let v: serde_json::Value = serde_json::from_str(
            r#"[
              {"date": 1797724800,
               "totalCirculating": {"peggedUSD": 1000, "peggedEUR": 50}},
              {"date": 1797811200,
               "totalCirculating": {"peggedUSD": 1100},
               "totalCirculatingUSD": {"peggedUSD": 1095}},
              {"date": 1797897600, "totalCirculating": {"peggedEUR": 60}}
            ]"#,
        )
        .unwrap();
        let obs = parse_stablecoins(&v);
        assert_eq!(obs.len(), 2);
        assert_eq!(obs[0].value, 1000.0);
        // The USD-valued twin wins when both arrive; the euro
        // peg is never mixed into a dollar series.
        assert_eq!(obs[1].value, 1095.0);
        assert!(parse_stablecoins(&serde_json::json!([])).is_empty());
    }

    #[test]
    fn parses_fees_chart_and_derives_locally() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"totalDataChart": [[1797724800, 100.0], [1797811200, null],
                [1797897600, -5.0], [1797984000, 0]]}"#,
        )
        .unwrap();
        let obs = parse_fees(&v);
        assert_eq!(obs.len(), 3);
        assert_eq!(obs[1].value, -5.0);
        assert!(parse_fees(&serde_json::json!({})).is_empty());
        let leg = |vals: &[f64]| {
            vals.iter()
                .enumerate()
                .map(|(i, v)| Observation {
                    date: crate::history::add_days("2026-12-20", i as i64),
                    value: *v,
                    published: None,
                })
                .collect::<Vec<_>>()
        };
        let sum = derive("derived:sum:A,B", &[leg(&[1.0, 2.0]), leg(&[10.0, 20.0])]);
        assert_eq!(sum.iter().map(|o| o.value).collect::<Vec<_>>(), [11.0, 22.0]);
        let ratio = derive("derived:ratio_pct:A,B", &[leg(&[1.0, 1.0]), leg(&[4.0, 0.0])]);
        assert_eq!(ratio.len(), 1);
        assert_eq!(ratio[0].value, 25.0);
        let mean = derive("derived:mean7:A", &[leg(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0])]);
        assert_eq!(mean.len(), 2);
        assert_eq!(mean[0].value, 4.0);
        // A missing leg day derives nothing for that day.
        assert!(derive("derived:sum:A,B", &[leg(&[1.0]), Vec::new()]).is_empty());
    }

    #[test]
    fn blockworks_links_and_manual_csv_are_strict() {
        let links = parse_blockworks_links(
            "ETF | https://app.blockworks.com/analytics/etf\nEvil | https://example.com/x\nno separator\n",
        );
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].0, "ETF");
        assert!(!BLOCKWORKS_LINKS.is_empty());
        let (rows, bad) = parse_manual_csv(
            "series,date,value,note\nBW:ETF_FLOW,2026-12-27,100,Source: Blockworks\nbw:etf_flow,2026-12-27,200,last wins\nBW:BAD,2026-02-31,1\nXX:NO,2026-12-27,1\nBW:OK,2026-12-28,1.5\n",
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].value, 200.0);
        assert_eq!(bad, [4, 5]);
    }

    #[test]
    fn parses_dex_pairs_most_liquid_first() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"schemaVersion": "1.0.0", "pairs": [
              {"chainId": "solana", "dexId": "raydium",
               "url": "https://dexscreener.com/solana/abc",
               "pairAddress": "abc",
               "baseToken": {"symbol": "SOL"}, "quoteToken": {"symbol": "USDC"},
               "priceUsd": "123.45", "volume": {"h24": 1000},
               "priceChange": {"h24": -2.5},
               "liquidity": {"usd": 5000}, "fdv": 999},
              {"chainId": "ethereum", "dexId": "uniswap",
               "url": "https://example.com/not-dexscreener",
               "pairAddress": "0x1",
               "baseToken": {"symbol": "WETH"}, "quoteToken": {"symbol": "USDC"},
               "priceUsd": "3000", "liquidity": {"usd": 9000},
               "marketCap": 123456},
              {"chainId": "base", "dexId": "aerodrome",
               "baseToken": {"symbol": ""}, "quoteToken": {"symbol": "USDC"}}
            ]}"#,
        )
        .unwrap();
        let pairs = parse_dex_pairs(&v);
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0].base_symbol, "WETH");
        assert_eq!(pairs[0].liquidity_usd, Some(9000.0));
        // A foreign URL is dropped, never linked.
        assert_eq!(pairs[0].url, "");
        assert_eq!(pairs[1].price_usd, Some(123.45));
        assert_eq!(pairs[1].price_change_h24_pct, Some(-2.5));
        assert_eq!(pairs[1].market_cap_usd, Some(999.0));
        assert!(parse_dex_pairs(&serde_json::json!({"pairs": null})).is_empty());
        // The query is encoded, the host is the official one.
        assert_eq!(
            dex_search_url("SOL / USDC"),
            "https://api.dexscreener.com/latest/dex/search?q=SOL%20%2F%20USDC"
        );
    }
}
