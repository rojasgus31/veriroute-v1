use app_db::{
    ApiKeyRow, CanaryRunRow, Database, ProcessedSignatureRow, ProviderRow, SignaturePurpose,
};

#[test]
fn existing_models_have_no_implicit_marketplace_approval() {
    let db = Database::open_in_memory().expect("database opens");
    let count: i64 = db.connection().query_row(
        "SELECT count(*) FROM marketplace_listings",
        [],
        |row| row.get(0),
    ).expect("marketplace listing schema exists");
    assert_eq!(count, 0);
}

#[test]
fn initializes_all_seven_tables_and_enforces_replay_and_canary_uniqueness() {
    let db = Database::open_in_memory().expect("in-memory sqlite should open and initialize");

    db.insert_provider(&ProviderRow {
        id: "prov_openrouter_free".to_string(),
        name: "OpenRouter Free Tier".to_string(),
        endpoint_url: "https://openrouter.ai/api/v1".to_string(),
        payout_wallet: None,
        model_creator_wallet: None,
        trust_score: 96,
        canary_breached: false,
        is_seeded: true,
        created_at: 1_764_800_000,
    })
    .expect("provider insert should succeed");

    db.insert_api_key(&ApiKeyRow {
        id: "key_demo_1".to_string(),
        key_hash: "sha256_demo_hash_1".to_string(),
        owner_wallet: "DemoWallet11111111111111111111111111111111".to_string(),
        balance_micros: 5_000_000,
        created_at: 1_764_800_000,
    })
    .expect("api key insert should succeed");

    let sig_row = ProcessedSignatureRow {
        tx_signature: "5xUniqueSolanaBurnSig111".to_string(),
        purpose: SignaturePurpose::CreditBurn,
        wallet: "DemoWallet11111111111111111111111111111111".to_string(),
        amount_micros: 5_000_000,
        processed_at: 1_764_800_001,
    };

    db.record_processed_signature(&sig_row)
        .expect("first Solana burn signature should record cleanly");

    let replay_err = db
        .record_processed_signature(&sig_row)
        .expect_err("duplicate Solana tx_signature replay must fail");
    assert!(replay_err.is_replay());

    let canary_1 = CanaryRunRow {
        id: "run_1".to_string(),
        provider_id: "prov_openrouter_free".to_string(),
        model_slug: "deepseek/deepseek-r1:free".to_string(),
        canary_token: "canary_tok_unique_1".to_string(),
        fingerprint_passed: true,
        canary_triggered: false,
        attestation_signature: None,
        latency_ms: 280,
        triggered_ip: None,
        triggered_user_agent: None,
        created_at: 1_764_800_002,
        triggered_at: None,
    };

    db.insert_canary_run(&canary_1)
        .expect("first canary run should insert cleanly");

    let mut duplicate_token_run = canary_1.clone();
    duplicate_token_run.id = "run_2".to_string();
    assert!(
        db.insert_canary_run(&duplicate_token_run).is_err(),
        "reusing single-use canary_token must violate unique index"
    );

    // Foreign key check: inserting a canary run for a non-existent provider must fail
    let mut bad_fk_run = canary_1;
    bad_fk_run.id = "run_3".to_string();
    bad_fk_run.provider_id = "non_existent_provider".to_string();
    bad_fk_run.canary_token = "canary_tok_unique_3".to_string();
    assert!(
        db.insert_canary_run(&bad_fk_run).is_err(),
        "foreign_keys pragma must reject unknown provider_id"
    );
}

#[test]
fn evidence_rows_round_trip_in_order() {
    use app_db::{EvidenceKind, EvidenceRow};
    let db = Database::open_in_memory().unwrap();
    db.insert_provider(&ProviderRow {
        id: "p1".into(), name: "P".into(), endpoint_url: "https://p.test/v1".into(),
        payout_wallet: None, model_creator_wallet: None, trust_score: 50,
        canary_breached: false, is_seeded: false, created_at: 0,
    })
    .unwrap();
    for (id, at, kind) in [("e3", 30, EvidenceKind::Breach), ("e1", 10, EvidenceKind::RequestOk), ("e2", 20, EvidenceKind::ProbeFail)] {
        db.insert_evidence(&EvidenceRow {
            id: id.into(), provider_id: "p1".into(), model_slug: "m".into(), kind,
            tier: 1, latency_ms: 5, evidence_hash: None, created_at: at,
        })
        .unwrap();
    }
    let rows = db.list_evidence("p1").unwrap();
    let ids: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["e1", "e2", "e3"]);
    assert_eq!(rows[2].kind, EvidenceKind::Breach);
}
