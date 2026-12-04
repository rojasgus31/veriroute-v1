use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MICROS_PER_USD: i64 = 1_000_000;

#[derive(Debug, Error, PartialEq)]
pub enum ConfigError {
    #[error("invalid USD amount: {0}")]
    InvalidUsdAmount(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SolanaCluster {
    Devnet,
    MainnetBeta,
}

impl SolanaCluster {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Devnet => "devnet",
            Self::MainnetBeta => "mainnet-beta",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrandDisclosures {
    pub credit_terms: String,
    pub verification_terms: String,
    pub regulatory_terms: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrandConfig {
    pub app_name: String,
    pub tagline: String,
    pub main_token_symbol: String,
    pub credit_token_symbol: String,
    pub domain: String,
    pub solana_cluster: SolanaCluster,
    pub free_tier_demo_mode: bool,
    pub routing_fee_bps: u16,
    pub credit_usd_peg: f64,
    pub micros_per_usd: i64,
    pub disclosures: BrandDisclosures,
}

pub fn usd_to_micros(usd: f64) -> Result<i64, ConfigError> {
    if !usd.is_finite() || usd < 0.0 {
        return Err(ConfigError::InvalidUsdAmount(usd));
    }
    Ok((usd * (MICROS_PER_USD as f64)).round() as i64)
}

pub fn micros_to_usd(micros: i64) -> f64 {
    (micros as f64) / (MICROS_PER_USD as f64)
}

pub fn get_brand_config() -> BrandConfig {
    let env_map: HashMap<String, String> = std::env::vars().collect();
    get_brand_config_from_map(&env_map)
}

pub fn get_brand_config_from_map(env: &HashMap<String, String>) -> BrandConfig {
    let non_empty = |key: &str, default: &str| -> String {
        env.get(key)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
            .unwrap_or(default)
            .to_string()
    };

    let app_name = non_empty("APP_BRAND_NAME", "VeriRoute");
    let main_token_symbol = non_empty("APP_TOKEN_SYMBOL", "VERI");
    let credit_token_symbol = non_empty("APP_CREDIT_SYMBOL", "CREDIT");
    let domain = non_empty("APP_DOMAIN", "veriroute.so");

    let solana_cluster = match env.get("SOLANA_CLUSTER").map(|s| s.trim()) {
        Some("mainnet-beta") => SolanaCluster::MainnetBeta,
        _ => SolanaCluster::Devnet,
    };

    let free_tier_demo_mode = match env.get("FREE_TIER_DEMO_MODE").map(|s| s.trim().to_ascii_lowercase()) {
        Some(val) => val != "false" && val != "0",
        None => solana_cluster == SolanaCluster::Devnet,
    };

    let routing_fee_bps = env
        .get("ROUTING_FEE_BPS")
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|&bps| bps <= 10_000)
        .unwrap_or(300);

    let disclosures = BrandDisclosures {
        credit_terms: format!(
            "{credit_token_symbol} activated into {app_name} API balance is a non-transferable, non-refundable compute credit (1 {credit_token_symbol} = $1.00 of model and tool inference) and is not redeemable for cash or stablecoins."
        ),
        verification_terms: format!(
            "{app_name} executes offchain zero-retention canary probes, deterministic model-fingerprint checks, and optional hardware TEE receipt inspection, anchoring timestamped audit attestations on Solana. Solana L1 consensus does not natively execute or verify LLM weights."
        ),
        regulatory_terms: "Provided as technical software infrastructure without legal, custody, or investment representations.".to_string(),
    };

    BrandConfig {
        app_name,
        tagline: "Open Verifiable AI Inference Marketplace on Solana".to_string(),
        main_token_symbol,
        credit_token_symbol,
        domain,
        solana_cluster,
        free_tier_demo_mode,
        routing_fee_bps,
        credit_usd_peg: 1.0,
        micros_per_usd: MICROS_PER_USD,
        disclosures,
    }
}
