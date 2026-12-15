use std::collections::HashMap;

use app_config::get_brand_config_from_map;
use app_db::{Database, ProviderRow};
use app_providers::{
    add_models_to_provider, preset, provider_presets, prune_missing_models, seed_database,
    ModelListingInput,
};

fn seeded_db() -> Database {
    let db = Database::open_in_memory().unwrap();
    let cfg = get_brand_config_from_map(&HashMap::new());
    seed_database(&db, &cfg).unwrap();
    db
}

fn listing(slug: &str) -> ModelListingInput {
    ModelListingInput {
        model_slug: slug.to_string(),
        upstream_model_id: slug.to_string(),
        price_micros_per_million: 0,
        supports_zero_retention: false,
    }
}

fn count_models(db: &Database, provider_id: &str) -> i64 {
    db.connection()
        .query_row(
            "SELECT COUNT(*) FROM provider_models WHERE provider_id = ?1",
            [provider_id],
            |r| r.get(0),
        )
        .unwrap()
}

#[test]
fn presets_have_the_exact_urls_and_ids() {
    let rows: Vec<_> = provider_presets()
        .iter()
        .map(|p| (p.key, p.provider_id, p.endpoint_url))
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "openrouter",
                "seed_openrouter_free",
                "https://openrouter.ai/api/v1"
            ),
            ("groq", "seed_groq_free", "https://api.groq.com/openai/v1"),
            (
                "gemini",
                "seed_gemini_free",
                "https://generativelanguage.googleapis.com/v1beta/openai"
            ),
            ("openai", "preset_openai", "https://api.openai.com/v1"),
        ]
    );
    let openai = preset("openai").unwrap();
    assert_eq!(openai.name, "OpenAI");
    assert!(!openai.seeded);
    assert!(preset("groq").unwrap().seeded);
}

#[test]
fn unknown_preset_is_none() {
    assert!(preset("nope").is_none());
    assert!(preset("").is_none());
}

#[test]
fn add_models_inserts_new_and_skips_existing() {
    let db = seeded_db();
    let before = count_models(&db, "seed_groq_free");
    let added = add_models_to_provider(
        &db,
        "seed_groq_free",
        &[listing("gpt-oss-120b"), listing("brand-new")],
    )
    .unwrap();
    assert_eq!(added, 1);
    assert_eq!(count_models(&db, "seed_groq_free"), before + 1);
    let (latency, free): (i64, i64) = db
        .connection()
        .query_row(
            "SELECT avg_latency_ms, is_free_demo FROM provider_models WHERE id = 'seed_groq_free:brand-new'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((latency, free), (250, 1));
}

#[test]
fn add_models_to_missing_provider_errors() {
    let db = seeded_db();
    assert!(add_models_to_provider(&db, "ghost", &[listing("x")]).is_err());
    assert_eq!(count_models(&db, "ghost"), 0);
}

#[test]
fn prune_removes_only_unlisted_unreferenced_seeded_rows() {
    let db = seeded_db();
    // empty keep list deletes nothing
    let before = count_models(&db, "seed_groq_free");
    assert_eq!(prune_missing_models(&db, "seed_groq_free", &[]).unwrap(), 0);
    assert_eq!(count_models(&db, "seed_groq_free"), before);

    // non-seeded provider untouched
    db.insert_provider(&ProviderRow {
        id: "ext".into(),
        name: "Ext".into(),
        endpoint_url: "https://ext.example/v1".into(),
        payout_wallet: None,
        model_creator_wallet: None,
        trust_score: 50,
        canary_breached: false,
        is_seeded: false,
        created_at: 1,
    })
    .unwrap();
    add_models_to_provider(&db, "ext", &[listing("a"), listing("b")]).unwrap();
    assert_eq!(
        prune_missing_models(&db, "ext", &["zzz".to_string()]).unwrap(),
        0
    );
    assert_eq!(count_models(&db, "ext"), 2);

    // seeded: add extras, reference one, keep one
    add_models_to_provider(
        &db,
        "seed_groq_free",
        &[listing("extra1"), listing("extra2")],
    )
    .unwrap();
    db.connection()
        .execute(
            "INSERT INTO marketplace_listings (model_id, price_basis, enabled)
             VALUES ('seed_groq_free:extra2', 'provider_declared_free', 0)",
            [],
        )
        .unwrap();
    let removed =
        prune_missing_models(&db, "seed_groq_free", &["openai/gpt-oss-120b".to_string()]).unwrap();
    // seeded qwen-qwq-32b + extra1 removed; gpt-oss kept; extra2 referenced
    assert_eq!(removed, 2);
    assert_eq!(count_models(&db, "seed_groq_free"), 2);
}

#[test]
fn add_models_rejects_empty_and_overlong_slug_and_writes_nothing() {
    let db = seeded_db();
    let before = count_models(&db, "seed_groq_free");
    assert!(
        add_models_to_provider(&db, "seed_groq_free", &[listing("ok"), listing("  ")]).is_err()
    );
    let long = "x".repeat(201);
    assert!(
        add_models_to_provider(&db, "seed_groq_free", &[listing("ok2"), listing(&long)]).is_err()
    );
    assert_eq!(count_models(&db, "seed_groq_free"), before);
}

#[test]
fn retire_stale_seed_models_removes_retired_and_is_idempotent() {
    use app_providers::{retire_stale_seed_models, RETIRED_SEED_UPSTREAM_IDS};
    let db = seeded_db();
    let ids = |db: &Database| -> Vec<String> {
        let mut st = db
            .connection()
            .prepare("SELECT upstream_model_id FROM provider_models")
            .unwrap();
        st.query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    };
    // fresh seed has no retired ids and has the new ones
    let fresh = ids(&db);
    for r in RETIRED_SEED_UPSTREAM_IDS {
        assert!(!fresh.iter().any(|i| i == r), "seed still lists {r}");
    }
    for n in [
        "z-ai/glm-5.3:free",
        "google/gemma-4-31b-it:free",
        "nvidia/nemotron-3.5-lightning:free",
    ] {
        assert!(fresh.iter().any(|i| i == n), "missing {n}");
    }
    // old database rows get removed; a referenced one and a user model stay
    for (pid, slug, up) in [
        (
            "seed_openrouter_free",
            "deepseek-r1",
            "deepseek/deepseek-r1:free",
        ),
        (
            "seed_openrouter_free",
            "llama-3.3-70b",
            "meta-llama/llama-3.3-70b-instruct:free",
        ),
        (
            "seed_openrouter_free",
            "qwen-2.5-coder-32b",
            "qwen/qwen-2.5-coder-32b-instruct:free",
        ),
        ("seed_groq_free", "qwen-qwq-32b", "qwen-qwq-32b"),
        ("seed_gemini_free", "gemini-2.5-flash", "gemini-2.5-flash"),
    ] {
        db.connection()
            .execute(
                "INSERT INTO provider_models (id, provider_id, model_slug, upstream_model_id,
                 price_micros_per_million, avg_latency_ms, supports_zero_retention, is_free_demo)
                 VALUES (?1, ?2, ?3, ?4, 0, 100, 1, 1)",
                rusqlite::params![format!("{pid}:{slug}"), pid, slug, up],
            )
            .unwrap();
    }
    add_models_to_provider(&db, "seed_openrouter_free", &[listing("my-own")]).unwrap();
    db.connection()
        .execute(
            "INSERT INTO marketplace_listings (model_id, price_basis, enabled)
             VALUES ('seed_groq_free:qwen-qwq-32b', 'provider_declared_free', 0)",
            [],
        )
        .unwrap();
    assert_eq!(retire_stale_seed_models(&db).unwrap(), 3);
    assert_eq!(retire_stale_seed_models(&db).unwrap(), 0);
    let after = ids(&db);
    assert!(after.iter().any(|i| i == "my-own"));
    assert!(after.iter().any(|i| i == "qwen-qwq-32b")); // listed, skipped
    assert!(!after.iter().any(|i| i == "deepseek/deepseek-r1:free"));
    assert!(after.iter().any(|i| i == "gemini-2.5-flash")); // still answers upstream, never retired
}

#[test]
fn user_added_gemini_2_5_flash_survives_seed_and_retire() {
    use app_providers::retire_stale_seed_models;
    let db = seeded_db();
    add_models_to_provider(
        &db,
        "seed_gemini_free",
        &[ModelListingInput {
            model_slug: "gemini-2.5-flash".into(),
            upstream_model_id: "gemini-2.5-flash".into(),
            price_micros_per_million: 0,
            supports_zero_retention: false,
        }],
    )
    .unwrap();
    retire_stale_seed_models(&db).unwrap();
    assert_eq!(
        db.connection()
            .query_row(
                "SELECT COUNT(*) FROM provider_models WHERE id = 'seed_gemini_free:gemini-2.5-flash'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
}
