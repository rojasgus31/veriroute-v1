use std::collections::HashMap;
use std::path::Path;

use app_config::get_brand_config_from_map;
use app_db::Database;
use app_gateway::secrets::SecretVault;
use app_gateway::AppState;
use app_solana::{MockSolanaVerifier, SolanaSettlementConfig};
use axum::Router;
use std::sync::Arc;

fn gateway(db_path: &Path) -> AppState {
    let brand = get_brand_config_from_map(&HashMap::new());
    AppState::with_mock_upstream_and_solana(
        brand.clone(),
        SolanaSettlementConfig::default_for_brand(&brand),
        Arc::new(MockSolanaVerifier::new()),
        Database::open(db_path).unwrap(),
        Router::new(),
    )
    .with_secret_vault(SecretVault::open(db_path).unwrap())
}

#[test]
fn a_provider_key_survives_a_gateway_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("gateway.db");
    let first = gateway(&db);
    first.set_provider_key("seed_openrouter_free", "sk-or-entered-in-the-ui");
    assert!(first.is_provider_ready("seed_openrouter_free", true));
    drop(first);

    let restarted = gateway(&db);
    assert_eq!(
        restarted
            .resolve_operator_key("seed_openrouter_free")
            .as_deref(),
        Some("sk-or-entered-in-the-ui")
    );
    assert!(restarted.is_provider_ready("seed_openrouter_free", true));
}

#[test]
fn clearing_a_key_also_clears_it_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("gateway.db");
    let first = gateway(&db);
    first.set_provider_key("seed_groq_free", "gsk-secret");
    first.set_provider_key("seed_groq_free", "");
    drop(first);
    assert!(gateway(&db)
        .resolve_operator_key("seed_groq_free")
        .is_none());
}

#[test]
fn a_gateway_without_a_vault_still_keeps_keys_in_memory_only() {
    let brand = get_brand_config_from_map(&HashMap::new());
    let state = AppState::with_mock_upstream_and_solana(
        brand.clone(),
        SolanaSettlementConfig::default_for_brand(&brand),
        Arc::new(MockSolanaVerifier::new()),
        Database::open_in_memory().unwrap(),
        Router::new(),
    );
    state.set_provider_key("independent", "secret");
    assert_eq!(
        state.resolve_operator_key("independent").as_deref(),
        Some("secret")
    );
}
