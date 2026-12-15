use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};

use app_config::get_brand_config_from_map;
use app_db::Database;
use app_providers::{
    register_external_provider, seed_database, select_best_route, select_best_route_from_db,
    validate_provider_endpoint, EndpointPolicy, ModelListingInput, RegisterProviderInput,
    RouteCandidate,
};

#[test]
fn blocks_loopback_private_ipv4_ipv6_and_non_https_urls() {
    let plain = format!("{}://provider-a.test/v1", "http");
    assert!(validate_provider_endpoint(&plain, EndpointPolicy::StrictHttps).is_err());

    let tls = "https";
    let blocked = vec![
        format!("{tls}://localhost/v1"),
        format!("{tls}://sub.localhost:8443/v1"),
        format!("{tls}://node.local/v1"),
        format!("{tls}://{}:8080/v1", Ipv4Addr::LOCALHOST),
        format!("{tls}://{}/v1", Ipv4Addr::UNSPECIFIED),
        format!("{tls}://{}/v1", Ipv4Addr::new(10, 0, 0, 5)),
        format!("{tls}://{}/v1", Ipv4Addr::new(172, 16, 12, 4)),
        format!("{tls}://{}/v1", Ipv4Addr::new(192, 168, 1, 10)),
        format!("{tls}://[{}]:8080/v1", Ipv6Addr::LOCALHOST),
        format!("{tls}://[{}]/v1", Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1)),
        format!("{tls}://[{}]/v1", Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 1)),
    ];

    for target in &blocked {
        assert!(
            validate_provider_endpoint(target, EndpointPolicy::StrictHttps).is_err(),
            "SSRF guard should reject {target}"
        );
    }

    let valid = validate_provider_endpoint(
        &format!("{tls}://provider-ok.test/api/v1/"),
        EndpointPolicy::StrictHttps,
    )
    .expect("public https endpoint should pass");
    assert_eq!(valid.normalized_url, format!("{tls}://provider-ok.test/api/v1"));
    assert_eq!(valid.host, "provider-ok.test");

    let ollama = validate_provider_endpoint(
        &format!("{}://{}:11434/v1/", "http", Ipv4Addr::LOCALHOST),
        EndpointPolicy::AllowLocalLoopbackHttp,
    )
    .expect("explicit local loopback policy should allow local Ollama");
    assert_eq!(
        ollama.normalized_url,
        format!("{}://{}:11434/v1", "http", Ipv4Addr::LOCALHOST)
    );
}

#[test]
fn excludes_canary_breached_or_low_trust_providers_even_when_free() {
    let tls = "https";
    let candidates = vec![
        RouteCandidate {
            provider_id: "prov_snooper".to_string(),
            provider_name: "Snooper GPU".to_string(),
            endpoint_url: format!("{tls}://snoop.test/v1"),
            model_slug: "deepseek-r1".to_string(),
            upstream_model_id: "deepseek/deepseek-r1".to_string(),
            price_micros_per_million: 0,
            avg_latency_ms: 80,
            trust_score: 0,
            canary_breached: true,
            supports_zero_retention: true,
        },
        RouteCandidate {
            provider_id: "prov_sketchy".to_string(),
            provider_name: "Low Trust Host".to_string(),
            endpoint_url: format!("{tls}://low.test/v1"),
            model_slug: "deepseek-r1".to_string(),
            upstream_model_id: "deepseek/deepseek-r1".to_string(),
            price_micros_per_million: 50_000,
            avg_latency_ms: 100,
            trust_score: 40,
            canary_breached: false,
            supports_zero_retention: true,
        },
        RouteCandidate {
            provider_id: "prov_honest".to_string(),
            provider_name: "Verified Node".to_string(),
            endpoint_url: format!("{tls}://honest.test/v1"),
            model_slug: "deepseek-r1".to_string(),
            upstream_model_id: "deepseek/deepseek-r1".to_string(),
            price_micros_per_million: 200_000,
            avg_latency_ms: 140,
            trust_score: 98,
            canary_breached: false,
            supports_zero_retention: true,
        },
    ];

    let winner = select_best_route(&candidates).expect("honest candidate should win");
    assert_eq!(winner.provider_id, "prov_honest");
}

#[test]
fn live_mode_seeds_nothing() {
    let db = Database::open_in_memory().unwrap();
    let env = HashMap::from([("FREE_TIER_DEMO_MODE".to_string(), "false".to_string())]);
    let cfg = get_brand_config_from_map(&env);
    assert_eq!(seed_database(&db, &cfg).unwrap(), 0);
    assert!(select_best_route_from_db(&db, "llama-3.3-70b", false).is_err());
}

#[test]
fn seeds_zero_cost_demo_catalog_and_onboards_external_provider_into_sqlite() {
    let db = Database::open_in_memory().unwrap();
    let cfg = get_brand_config_from_map(&HashMap::new());
    assert!(cfg.free_tier_demo_mode);

    let inserted_models = seed_database(&db, &cfg).expect("seeding free demo catalog should pass");
    assert!(inserted_models >= 6, "expected at least 6 seeded free demo model routes");
    assert_eq!(seed_database(&db, &cfg).unwrap(), 0);

    let route = select_best_route_from_db(&db, "glm-5.3-free", true)
        .expect("seeded glm-5.3-free route should resolve");
    assert_eq!(route.price_micros_per_million, 0);
    assert!(!route.canary_breached);

    let tls = "https";
    assert!(register_external_provider(
        &db,
        RegisterProviderInput {
            id: "prov_bad".to_string(),
            name: "Internal Probe".to_string(),
            endpoint_url: format!("{tls}://{}/v1", Ipv4Addr::new(10, 1, 2, 3)),
            payout_wallet: "11111111111111111111111111111111".to_string(),
            model_creator_wallet: None,
            models: vec![ModelListingInput {
                model_slug: "llama-3.3-70b".to_string(),
                upstream_model_id: "meta-llama/Llama-3.3-70B".to_string(),
                price_micros_per_million: 150_000,
                supports_zero_retention: true,
            }],
            created_at: 1_764_801_000,
        },
    )
    .is_err());

    let good_reg = register_external_provider(
        &db,
        RegisterProviderInput {
            id: "prov_indie_gpu_1".to_string(),
            name: "Indie H100 Cluster".to_string(),
            endpoint_url: format!("{tls}://indie-cluster.test/v1/"),
            payout_wallet: "11111111111111111111111111111111".to_string(),
            model_creator_wallet: Some(
                "22222222222222222222222222222222".to_string(),
            ),
            models: vec![ModelListingInput {
                model_slug: "custom-coder-32b".to_string(),
                upstream_model_id: "indie/custom-coder-32b".to_string(),
                price_micros_per_million: 180_000,
                supports_zero_retention: true,
            }],
            created_at: 1_764_801_000,
        },
    )
    .expect("valid external provider should onboard cleanly");

    assert_eq!(good_reg.endpoint_url, format!("{tls}://indie-cluster.test/v1"));
    // a new provider has no evidence yet, so it starts at the unrated prior
    assert_eq!(good_reg.trust_score, 50);

    let custom_route = select_best_route_from_db(&db, "custom-coder-32b", true)
        .expect("newly onboarded model route should resolve");
    assert_eq!(custom_route.provider_id, "prov_indie_gpu_1");
}
