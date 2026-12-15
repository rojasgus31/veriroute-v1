use app_config::BrandConfig;
use app_db::{Database, ProviderModelRow, ProviderRow};
use rusqlite::params;

use crate::ProviderError;

#[derive(Debug, Clone)]
pub struct SeedModelSpec {
    pub model_slug: &'static str,
    pub upstream_model_id: &'static str,
    pub price_micros_per_million: i64,
    pub avg_latency_ms: i64,
    pub supports_zero_retention: bool,
    pub is_free_demo: bool,
}

#[derive(Debug, Clone)]
pub struct SeedProviderSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub tls: bool,
    pub host: &'static str,
    pub base_path: &'static str,
    pub trust_score: i64,
    pub models: Vec<SeedModelSpec>,
}

impl SeedProviderSpec {
    pub fn endpoint_url(&self) -> String {
        let scheme = if self.tls { "https" } else { "http" };
        format!("{scheme}://{}{}", self.host, self.base_path)
    }
}

pub fn free_demo_catalog() -> Vec<SeedProviderSpec> {
    vec![
        SeedProviderSpec {
            id: "seed_sunroute_sandbox",
            name: "SunRoute Devnet Sandbox (Instant Demo — No Key Needed)",
            tls: true,
            host: "sandbox.sunroute.internal",
            base_path: "/v1",
            trust_score: 99,
            models: vec![
                SeedModelSpec {
                    model_slug: "sunroute-demo-free",
                    upstream_model_id: "sunroute-sandbox-v1-free",
                    price_micros_per_million: 0,
                    avg_latency_ms: 18,
                    supports_zero_retention: true,
                    is_free_demo: true,
                },
                SeedModelSpec {
                    model_slug: "sunroute-demo-paid",
                    upstream_model_id: "sunroute-sandbox-v1-paid",
                    price_micros_per_million: 50_000_000, // 1,000 tokens = $0.05 + 3% fee = $0.0515
                    avg_latency_ms: 22,
                    supports_zero_retention: true,
                    is_free_demo: false,
                },
            ],
        },
        SeedProviderSpec {
            id: "seed_gemini_free",
            name: "Google Gemini Free Tier",
            tls: true,
            host: "generativelanguage.googleapis.com",
            base_path: "/v1beta/openai",
            trust_score: 98,
            models: vec![SeedModelSpec {
                model_slug: "gemini-3.5-flash-lite",
                upstream_model_id: "gemini-3.5-flash-lite",
                price_micros_per_million: 0,
                avg_latency_ms: 160,
                supports_zero_retention: true,
                is_free_demo: true,
            }],
        },
        SeedProviderSpec {
            id: "seed_groq_free",
            name: "Groq LPU Developer Tier",
            tls: true,
            host: "api.groq.com",
            base_path: "/openai/v1",
            trust_score: 97,
            models: vec![
                SeedModelSpec {
                    model_slug: "gpt-oss-120b",
                    upstream_model_id: "openai/gpt-oss-120b",
                    price_micros_per_million: 0,
                    avg_latency_ms: 95,
                    supports_zero_retention: true,
                    is_free_demo: true,
                },
                SeedModelSpec {
                    model_slug: "llama-3.3-70b-versatile",
                    upstream_model_id: "llama-3.3-70b-versatile",
                    price_micros_per_million: 0,
                    avg_latency_ms: 110,
                    supports_zero_retention: true,
                    is_free_demo: true,
                },
            ],
        },
        SeedProviderSpec {
            id: "seed_openrouter_free",
            name: "OpenRouter Free Tier",
            tls: true,
            host: "openrouter.ai",
            base_path: "/api/v1",
            trust_score: 94,
            models: vec![
                SeedModelSpec {
                    model_slug: "glm-5.3-free",
                    upstream_model_id: "z-ai/glm-5.3:free",
                    price_micros_per_million: 0,
                    avg_latency_ms: 420,
                    supports_zero_retention: true,
                    is_free_demo: true,
                },
                SeedModelSpec {
                    model_slug: "gemma-4-31b-free",
                    upstream_model_id: "google/gemma-4-31b-it:free",
                    price_micros_per_million: 0,
                    avg_latency_ms: 310,
                    supports_zero_retention: true,
                    is_free_demo: true,
                },
                SeedModelSpec {
                    model_slug: "nemotron-3.5-lightning-free",
                    upstream_model_id: "nvidia/nemotron-3.5-lightning:free",
                    price_micros_per_million: 0,
                    avg_latency_ms: 290,
                    supports_zero_retention: true,
                    is_free_demo: true,
                },
            ],
        },
    ]
}

pub fn mainnet_paid_catalog() -> Vec<SeedProviderSpec> {
    vec![
        SeedProviderSpec {
            id: "seed_alibaba_dashscope",
            name: "Alibaba Cloud DashScope (Solana Payment Channels)",
            tls: true,
            host: "dashscope-intl.aliyuncs.com",
            base_path: "/compatible-mode/v1",
            trust_score: 95,
            models: vec![
                SeedModelSpec {
                    model_slug: "qwen-2.5-coder-32b",
                    upstream_model_id: "qwen2.5-coder-32b-instruct",
                    price_micros_per_million: 180_000,
                    avg_latency_ms: 190,
                    supports_zero_retention: true,
                    is_free_demo: false,
                },
                SeedModelSpec {
                    model_slug: "deepseek-r1",
                    upstream_model_id: "deepseek-r1",
                    price_micros_per_million: 550_000,
                    avg_latency_ms: 280,
                    supports_zero_retention: true,
                    is_free_demo: false,
                },
            ],
        },
        SeedProviderSpec {
            id: "seed_together",
            name: "Together AI",
            tls: true,
            host: "api.together.xyz",
            base_path: "/v1",
            trust_score: 96,
            models: vec![SeedModelSpec {
                model_slug: "llama-3.3-70b",
                upstream_model_id: "meta-llama/Llama-3.3-70B-Instruct-Turbo",
                price_micros_per_million: 880_000,
                avg_latency_ms: 175,
                supports_zero_retention: true,
                is_free_demo: false,
            }],
        },
        SeedProviderSpec {
            id: "seed_deepinfra",
            name: "DeepInfra",
            tls: true,
            host: "api.deepinfra.com",
            base_path: "/v1/openai",
            trust_score: 95,
            models: vec![SeedModelSpec {
                model_slug: "deepseek-r1",
                upstream_model_id: "deepseek-ai/DeepSeek-R1",
                price_micros_per_million: 500_000,
                avg_latency_ms: 240,
                supports_zero_retention: true,
                is_free_demo: false,
            }],
        },
        SeedProviderSpec {
            id: "seed_fireworks",
            name: "Fireworks AI",
            tls: true,
            host: "api.fireworks.ai",
            base_path: "/inference/v1",
            trust_score: 97,
            models: vec![SeedModelSpec {
                model_slug: "llama-3.3-70b",
                upstream_model_id: "accounts/fireworks/models/llama-v3p3-70b-instruct",
                price_micros_per_million: 900_000,
                avg_latency_ms: 130,
                supports_zero_retention: true,
                is_free_demo: false,
            }],
        },
        SeedProviderSpec {
            id: "seed_venice",
            name: "Venice Zero-Retention Inference",
            tls: true,
            host: "api.venice.ai",
            base_path: "/api/v1",
            trust_score: 96,
            models: vec![SeedModelSpec {
                model_slug: "llama-3.3-70b",
                upstream_model_id: "llama-3.3-70b",
                price_micros_per_million: 700_000,
                avg_latency_ms: 210,
                supports_zero_retention: true,
                is_free_demo: false,
            }],
        },
    ]
}

pub fn seed_database(db: &Database, cfg: &BrandConfig) -> Result<usize, ProviderError> {
    // Live mode starts empty: operators register their own providers.
    if !cfg.free_tier_demo_mode {
        return Ok(0);
    }
    let specs = free_demo_catalog();

    let mut inserted_models = 0usize;
    let now_ts = 1_764_800_000i64;

    for spec in specs {
        let exists: bool = db.connection().query_row(
            "SELECT EXISTS(SELECT 1 FROM providers WHERE id = ?1)",
            params![spec.id],
            |r| r.get(0),
        )?;

        if !exists {
            db.insert_provider(&ProviderRow {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                endpoint_url: spec.endpoint_url(),
                payout_wallet: None,
                model_creator_wallet: None,
                trust_score: spec.trust_score,
                canary_breached: false,
                is_seeded: true,
                created_at: now_ts,
            })?;
        }

        for m in spec.models {
            let model_row_id = format!("{}:{}", spec.id, m.model_slug);
            let model_exists: bool = db.connection().query_row(
                "SELECT EXISTS(SELECT 1 FROM provider_models WHERE id = ?1)",
                params![model_row_id],
                |r| r.get(0),
            )?;

            if !model_exists {
                db.insert_provider_model(&ProviderModelRow {
                    id: model_row_id,
                    provider_id: spec.id.to_string(),
                    model_slug: m.model_slug.to_string(),
                    upstream_model_id: m.upstream_model_id.to_string(),
                    price_micros_per_million: m.price_micros_per_million,
                    avg_latency_ms: m.avg_latency_ms,
                    supports_zero_retention: m.supports_zero_retention,
                    is_free_demo: m.is_free_demo,
                })?;
                inserted_models += 1;
            }
        }
    }

    Ok(inserted_models)
}

/// Upstream ids of seeded models that providers have retired. Removed from
/// existing databases so `seed_database` reruns and old installs stop offering
/// models that answer 404.
pub const RETIRED_SEED_UPSTREAM_IDS: &[&str] = &[
    "deepseek/deepseek-r1:free",
    "meta-llama/llama-3.3-70b-instruct:free",
    "qwen/qwen-2.5-coder-32b-instruct:free",
    "qwen-qwq-32b",
    "gemini-2.5-flash",
];

/// Deletes retired model rows of seeded providers, skipping rows a marketplace
/// listing references. Models users added that are not on the list stay.
pub fn retire_stale_seed_models(db: &Database) -> Result<usize, ProviderError> {
    let mut removed = 0usize;
    for upstream in RETIRED_SEED_UPSTREAM_IDS {
        removed += db.connection().execute(
            "DELETE FROM provider_models
             WHERE upstream_model_id = ?1
               AND provider_id IN (SELECT id FROM providers WHERE is_seeded != 0)
               AND id NOT IN (SELECT model_id FROM marketplace_listings)",
            params![upstream],
        )?;
    }
    Ok(removed)
}
