pub mod ssrf_guard;
pub mod seed_catalog;
pub mod registry;

use rusqlite::{Connection, Result};
use seed_catalog::{FREE_DEMO_PROVIDERS, MAINNET_PAID_PROVIDERS};

pub fn seed_providers_catalog(conn: &Connection) -> Result<()> {
    let all_providers = [FREE_DEMO_PROVIDERS, MAINNET_PAID_PROVIDERS];
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    for group in &all_providers {
        for p in *group {
            conn.execute(
                "INSERT OR IGNORE INTO providers (id, name, endpoint_url, trust_score, canary_breached, created_at) VALUES (?1, ?2, ?3, 1.0, 0, ?4)",
                (p.id, p.name, p.endpoint_url, now),
            )?;

            for (slug, cost) in p.models {
                conn.execute(
                    "INSERT OR IGNORE INTO provider_models (provider_id, model_slug, cost_per_million_micros) VALUES (?1, ?2, ?3)",
                    (p.id, slug, cost),
                )?;
            }
        }
    }
    Ok(())
}
