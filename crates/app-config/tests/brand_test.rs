use app_config::brand::{get_brand_config, Cluster};

#[test]
fn test_brand_config_flow() {
    // Test env override
    std::env::set_var("APP_BRAND_NAME", "EnvRoute");
    std::env::set_var("MAIN_TOKEN_SYMBOL", "EVARI");
    std::env::set_var("SOLANA_CLUSTER", "mainnet-beta");

    let cfg = get_brand_config();
    assert_eq!(cfg.app_name, "EnvRoute");
    assert_eq!(cfg.main_token_symbol, "EVARI");
    assert_eq!(cfg.solana_cluster, Cluster::MainnetBeta);

    // Cleanup
    std::env::remove_var("APP_BRAND_NAME");
    std::env::remove_var("MAIN_TOKEN_SYMBOL");
    std::env::remove_var("SOLANA_CLUSTER");

    let default_cfg = get_brand_config();
    assert_eq!(default_cfg.app_name, "VeriRoute");
    assert_eq!(default_cfg.main_token_symbol, "VERI");
    assert_eq!(default_cfg.solana_cluster, Cluster::Devnet);
}
