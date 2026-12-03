use std::collections::HashMap;

use app_config::{
    get_brand_config_from_map, micros_to_usd, usd_to_micros, SolanaCluster, MICROS_PER_USD,
};

#[test]
fn defaults_to_veriroute_devnet_zero_cost_mode_with_300_bps_fee() {
    let env = HashMap::new();
    let cfg = get_brand_config_from_map(&env);

    assert_eq!(cfg.app_name, "VeriRoute");
    assert_eq!(cfg.main_token_symbol, "VERI");
    assert_eq!(cfg.credit_token_symbol, "CREDIT");
    assert_eq!(cfg.domain, "veriroute.so");
    assert_eq!(cfg.solana_cluster, SolanaCluster::Devnet);
    assert!(cfg.free_tier_demo_mode);
    assert_eq!(cfg.routing_fee_bps, 300);
    assert_eq!(cfg.micros_per_usd, MICROS_PER_USD);
    assert!(cfg
        .disclosures
        .credit_terms
        .to_lowercase()
        .contains("non-refundable compute credit"));
    assert!(cfg
        .disclosures
        .verification_terms
        .to_lowercase()
        .contains("offchain"));
}

#[test]
fn supports_single_point_rebranding_and_mainnet_flip() {
    let env = HashMap::from([
        ("APP_BRAND_NAME".to_string(), "ProofGrid".to_string()),
        ("APP_TOKEN_SYMBOL".to_string(), "PGRID".to_string()),
        ("APP_CREDIT_SYMBOL".to_string(), "PCRED".to_string()),
        ("APP_DOMAIN".to_string(), "proofgrid.so".to_string()),
        ("SOLANA_CLUSTER".to_string(), "mainnet-beta".to_string()),
        ("FREE_TIER_DEMO_MODE".to_string(), "false".to_string()),
        ("ROUTING_FEE_BPS".to_string(), "250".to_string()),
    ]);

    let cfg = get_brand_config_from_map(&env);

    assert_eq!(cfg.app_name, "ProofGrid");
    assert_eq!(cfg.main_token_symbol, "PGRID");
    assert_eq!(cfg.credit_token_symbol, "PCRED");
    assert_eq!(cfg.domain, "proofgrid.so");
    assert_eq!(cfg.solana_cluster, SolanaCluster::MainnetBeta);
    assert!(!cfg.free_tier_demo_mode);
    assert_eq!(cfg.routing_fee_bps, 250);
    assert!(cfg.disclosures.credit_terms.contains("ProofGrid"));
    assert!(cfg.disclosures.credit_terms.contains("PCRED"));
}

#[test]
fn converts_usd_and_micro_usd_without_float_drift() {
    assert_eq!(usd_to_micros(1.0).unwrap(), 1_000_000);
    assert_eq!(usd_to_micros(0.005).unwrap(), 5_000);
    assert!((micros_to_usd(25_500_000) - 25.5).abs() < f64::EPSILON);
    assert!(usd_to_micros(-0.01).is_err());
    assert!(usd_to_micros(f64::NAN).is_err());
}
