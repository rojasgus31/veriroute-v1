use app_db::Database;
use rusqlite::params;

use crate::{ModelListingInput, ProviderError};

const MAX_SLUG_LEN: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderPreset {
    pub key: &'static str,
    pub name: &'static str,
    pub provider_id: &'static str,
    pub endpoint_url: &'static str,
    pub seeded: bool,
}

static PRESETS: [ProviderPreset; 4] = [
    ProviderPreset {
        key: "openrouter",
        name: "OpenRouter",
        provider_id: "seed_openrouter_free",
        endpoint_url: "https://openrouter.ai/api/v1",
        seeded: true,
    },
    ProviderPreset {
        key: "groq",
        name: "Groq",
        provider_id: "seed_groq_free",
        endpoint_url: "https://api.groq.com/openai/v1",
        seeded: true,
    },
    ProviderPreset {
        key: "gemini",
        name: "Google Gemini",
        provider_id: "seed_gemini_free",
        endpoint_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        seeded: true,
    },
    ProviderPreset {
        key: "openai",
        name: "OpenAI",
        provider_id: "preset_openai",
        endpoint_url: "https://api.openai.com/v1",
        seeded: false,
    },
];

pub fn provider_presets() -> &'static [ProviderPreset] {
    &PRESETS
}

pub fn preset(key: &str) -> Option<&'static ProviderPreset> {
    PRESETS.iter().find(|p| p.key == key)
}

/// Inserts models for an existing provider; existing ids are skipped.
/// Everything is validated first and written in one transaction.
pub fn add_models_to_provider(
    db: &Database,
    provider_id: &str,
    models: &[ModelListingInput],
) -> Result<usize, ProviderError> {
    for m in models {
        let slug = m.model_slug.trim();
        if slug.is_empty() || slug.chars().count() > MAX_SLUG_LEN {
            return Err(ProviderError::Validation(format!(
                "model slug must be 1-{MAX_SLUG_LEN} characters"
            )));
        }
        if m.price_micros_per_million < 0 {
            return Err(ProviderError::Validation(
                "model price must not be negative".to_string(),
            ));
        }
    }

    let tx = db.connection().unchecked_transaction()?;
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM providers WHERE id = ?1)",
        params![provider_id],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(ProviderError::Validation(format!(
            "provider not found: {provider_id}"
        )));
    }

    let mut inserted = 0usize;
    for m in models {
        let slug = m.model_slug.trim();
        inserted += tx.execute(
            "INSERT OR IGNORE INTO provider_models (
                id, provider_id, model_slug, upstream_model_id,
                price_micros_per_million, avg_latency_ms, supports_zero_retention, is_free_demo
             ) VALUES (?1, ?2, ?3, ?4, ?5, 250, ?6, ?7)",
            params![
                format!("{provider_id}:{slug}"),
                provider_id,
                slug,
                m.upstream_model_id.trim(),
                m.price_micros_per_million,
                i64::from(m.supports_zero_retention),
                i64::from(m.price_micros_per_million == 0),
            ],
        )?;
    }
    tx.commit()?;
    Ok(inserted)
}

/// Removes a seeded provider's models that upstream no longer lists and that
/// no marketplace listing references. Never deletes on an empty keep list.
pub fn prune_missing_models(
    db: &Database,
    provider_id: &str,
    keep_upstream_ids: &[String],
) -> Result<usize, ProviderError> {
    if keep_upstream_ids.is_empty() {
        return Ok(0);
    }
    let tx = db.connection().unchecked_transaction()?;
    let seeded: bool = tx
        .query_row(
            "SELECT is_seeded != 0 FROM providers WHERE id = ?1",
            params![provider_id],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if !seeded {
        return Ok(0);
    }

    let rows: Vec<(String, String)> = {
        let mut stmt = tx.prepare(
            "SELECT id, upstream_model_id FROM provider_models
             WHERE provider_id = ?1
               AND id NOT IN (SELECT model_id FROM marketplace_listings)",
        )?;
        let mapped = stmt.query_map(params![provider_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        mapped.collect::<Result<_, _>>()?
    };

    let mut removed = 0usize;
    for (id, upstream) in rows {
        if !keep_upstream_ids.contains(&upstream) {
            removed += tx.execute("DELETE FROM provider_models WHERE id = ?1", params![id])?;
        }
    }
    tx.commit()?;
    Ok(removed)
}
