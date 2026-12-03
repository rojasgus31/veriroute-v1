use serde::Deserialize;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cluster {
    Devnet,
    MainnetBeta,
}

impl FromStr for Cluster {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "devnet" => Ok(Cluster::Devnet),
            "mainnet-beta" | "mainnet" => Ok(Cluster::MainnetBeta),
            other => Err(format!("Unknown cluster: {}", other)),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct BrandConfig {
    pub app_name: String,
    pub main_token_symbol: String,
    pub credit_token_symbol: String,
    pub routing_fee_bps: u32,
    pub solana_cluster: Cluster,
    pub free_tier_demo_mode: bool,
    pub credit_usd_peg: f64,
}

impl Default for BrandConfig {
    fn default() -> Self {
        Self {
            app_name: "VeriRoute".to_string(),
            main_token_symbol: "VERI".to_string(),
            credit_token_symbol: "CREDIT".to_string(),
            routing_fee_bps: 300,
            solana_cluster: Cluster::Devnet,
            free_tier_demo_mode: true,
            credit_usd_peg: 1.0,
        }
    }
}

pub fn get_brand_config() -> BrandConfig {
    let mut config = BrandConfig::default();

    if let Ok(val) = std::env::var("APP_BRAND_NAME") {
        config.app_name = val;
    }
    if let Ok(val) = std::env::var("MAIN_TOKEN_SYMBOL") {
        config.main_token_symbol = val;
    }
    if let Ok(val) = std::env::var("CREDIT_TOKEN_SYMBOL") {
        config.credit_token_symbol = val;
    }
    if let Ok(val) = std::env::var("ROUTING_FEE_BPS") {
        if let Ok(parsed) = val.parse::<u32>() {
            config.routing_fee_bps = parsed;
        }
    }
    if let Ok(val) = std::env::var("SOLANA_CLUSTER") {
        if let Ok(parsed) = val.parse::<Cluster>() {
            config.solana_cluster = parsed;
        }
    }
    if let Ok(val) = std::env::var("FREE_TIER_DEMO_MODE") {
        if let Ok(parsed) = val.parse::<bool>() {
            config.free_tier_demo_mode = parsed;
        }
    }
    if let Ok(val) = std::env::var("CREDIT_USD_PEG") {
        if let Ok(parsed) = val.parse::<f64>() {
            config.credit_usd_peg = parsed;
        }
    }

    config
}
