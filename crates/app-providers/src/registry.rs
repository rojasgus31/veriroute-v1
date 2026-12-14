use app_db::{Database, ProviderModelRow, ProviderRow};
use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::{
    ssrf_guard::{validate_provider_endpoint, EndpointPolicy},
    ProviderError,
};

pub const MIN_ROUTABLE_TRUST_SCORE: i64 = 50;
/// Score of a provider with no evidence yet. Every later score is computed from evidence.
pub const INITIAL_EXTERNAL_TRUST_SCORE: i64 = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteCandidate {
    pub provider_id: String,
    pub provider_name: String,
    pub endpoint_url: String,
    pub model_slug: String,
    pub upstream_model_id: String,
    pub price_micros_per_million: i64,
    pub avg_latency_ms: i64,
    pub trust_score: i64,
    pub canary_breached: bool,
    pub supports_zero_retention: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelListingInput {
    pub model_slug: String,
    pub upstream_model_id: String,
    pub price_micros_per_million: i64,
    pub supports_zero_retention: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterProviderInput {
    pub id: String,
    pub name: String,
    pub endpoint_url: String,
    pub payout_wallet: String,
    pub model_creator_wallet: Option<String>,
    pub models: Vec<ModelListingInput>,
    pub created_at: i64,
}

fn validate_solana_address_shape(addr: &str) -> Result<(), ProviderError> {
    let trimmed = addr.trim();
    let valid_len = (32..=44).contains(&trimmed.len());
    let valid_base58 = trimmed
        .chars()
        .all(|c| matches!(c, '1'..='9' | 'A'..='H' | 'J'..='N' | 'P'..='Z' | 'a'..='k' | 'm'..='z'));
    if !valid_len || !valid_base58 {
        return Err(ProviderError::Validation(format!(
            "invalid Solana base58 wallet address: {trimmed}"
        )));
    }
    Ok(())
}

pub fn register_external_provider(
    db: &Database,
    input: RegisterProviderInput,
) -> Result<ProviderRow, ProviderError> {
    if input.id.trim().is_empty() || input.name.trim().is_empty() {
        return Err(ProviderError::Validation(
            "provider id and name must be non-empty".to_string(),
        ));
    }
    if input.models.is_empty() {
        return Err(ProviderError::Validation(
            "external provider must declare at least one model".to_string(),
        ));
    }

    let validated = validate_provider_endpoint(&input.endpoint_url, EndpointPolicy::StrictHttps)?;
    validate_solana_address_shape(&input.payout_wallet)?;
    if let Some(ref creator_wallet) = input.model_creator_wallet {
        validate_solana_address_shape(creator_wallet)?;
    }

    let provider_row = ProviderRow {
        id: input.id.trim().to_string(),
        name: input.name.trim().to_string(),
        endpoint_url: validated.normalized_url,
        payout_wallet: Some(input.payout_wallet.trim().to_string()),
        model_creator_wallet: input.model_creator_wallet.map(|w| w.trim().to_string()),
        trust_score: INITIAL_EXTERNAL_TRUST_SCORE,
        canary_breached: false,
        is_seeded: false,
        created_at: input.created_at,
    };

    let tx = db.connection().unchecked_transaction()?;
    tx.execute(
        "INSERT INTO providers (
            id, name, endpoint_url, payout_wallet, model_creator_wallet,
            trust_score, canary_breached, is_seeded, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            provider_row.id,
            provider_row.name,
            provider_row.endpoint_url,
            provider_row.payout_wallet,
            provider_row.model_creator_wallet,
            provider_row.trust_score,
            i64::from(provider_row.canary_breached),
            i64::from(provider_row.is_seeded),
            provider_row.created_at,
        ],
    )?;

    for m in input.models {
        if m.model_slug.trim().is_empty() || m.price_micros_per_million < 0 {
            return Err(ProviderError::Validation(
                "invalid model slug or negative price".to_string(),
            ));
        }
        let model_row = ProviderModelRow {
            id: format!("{}:{}", provider_row.id, m.model_slug.trim()),
            provider_id: provider_row.id.clone(),
            model_slug: m.model_slug.trim().to_string(),
            upstream_model_id: m.upstream_model_id.trim().to_string(),
            price_micros_per_million: m.price_micros_per_million,
            avg_latency_ms: 250,
            supports_zero_retention: m.supports_zero_retention,
            is_free_demo: m.price_micros_per_million == 0,
        };
        tx.execute(
            "INSERT INTO provider_models (
                id, provider_id, model_slug, upstream_model_id,
                price_micros_per_million, avg_latency_ms, supports_zero_retention, is_free_demo
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                model_row.id,
                model_row.provider_id,
                model_row.model_slug,
                model_row.upstream_model_id,
                model_row.price_micros_per_million,
                model_row.avg_latency_ms,
                i64::from(model_row.supports_zero_retention),
                i64::from(model_row.is_free_demo),
            ],
        )?;
    }

    tx.commit()?;
    Ok(provider_row)
}

pub fn select_best_route(candidates: &[RouteCandidate]) -> Result<RouteCandidate, ProviderError> {
    let eligible: Vec<&RouteCandidate> = candidates
        .iter()
        .filter(|c| !c.canary_breached && c.trust_score >= MIN_ROUTABLE_TRUST_SCORE)
        .collect();

    if eligible.is_empty() {
        return Err(ProviderError::NoEligibleRoute(
            "all candidate providers are breached, below minimum trust score, or unavailable"
                .to_string(),
        ));
    }

    let score_candidate = |c: &RouteCandidate| -> f64 {
        let trust_norm = (c.trust_score.clamp(0, 100) as f64) / 100.0;
        let latency_norm = 1.0 / (1.0 + ((c.avg_latency_ms.max(1) as f64) / 300.0));
        let price_norm = 1.0 / (1.0 + ((c.price_micros_per_million.max(0) as f64) / 500_000.0));
        (trust_norm * 0.55) + (latency_norm * 0.25) + (price_norm * 0.20)
    };

    eligible
        .into_iter()
        .max_by(|a, b| {
            score_candidate(a)
                .partial_cmp(&score_candidate(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .cloned()
        .ok_or_else(|| ProviderError::NoEligibleRoute("no route selected".to_string()))
}

pub fn select_best_route_from_db(
    db: &Database,
    model_slug: &str,
    require_zero_retention: bool,
) -> Result<RouteCandidate, ProviderError> {
    select_route_from_db(db, model_slug, require_zero_retention, false)
}

/// Looks up an explicitly enabled provider-declared free listing by its ID.
pub fn select_declared_free_listing(
    db: &Database,
    listing_id: &str,
    require_zero_retention: bool,
) -> Result<RouteCandidate, ProviderError> {
    select_route_from_db(db, listing_id, require_zero_retention, true)
}

fn select_route_from_db(
    db: &Database,
    identifier: &str,
    require_zero_retention: bool,
    marketplace: bool,
) -> Result<RouteCandidate, ProviderError> {
    let mut stmt = db.connection().prepare(
        "SELECT
            p.id,
            p.name,
            p.endpoint_url,
            pm.model_slug,
            pm.upstream_model_id,
            pm.price_micros_per_million,
            pm.avg_latency_ms,
            p.trust_score,
            p.canary_breached,
            pm.supports_zero_retention
         FROM provider_models pm
         INNER JOIN providers p ON p.id = pm.provider_id
         WHERE (?2 = 0 AND pm.model_slug = ?1 AND NOT EXISTS (
                    SELECT 1 FROM marketplace_provider_owners WHERE provider_id = p.id
                ))
            OR (?2 = 1 AND pm.id = ?1 AND EXISTS (
                    SELECT 1 FROM declared_free_listings WHERE listing_id = pm.id
                ))",
    )?;

    let rows = stmt.query_map(params![identifier, marketplace], |r| {
        Ok(RouteCandidate {
            provider_id: r.get(0)?,
            provider_name: r.get(1)?,
            endpoint_url: r.get(2)?,
            model_slug: r.get(3)?,
            upstream_model_id: r.get(4)?,
            price_micros_per_million: r.get(5)?,
            avg_latency_ms: r.get(6)?,
            trust_score: r.get(7)?,
            canary_breached: r.get::<_, i64>(8)? != 0,
            supports_zero_retention: r.get::<_, i64>(9)? != 0,
        })
    })?;

    let mut candidates = Vec::new();
    for row in rows {
        let candidate = row?;
        if !require_zero_retention || candidate.supports_zero_retention {
            candidates.push(candidate);
        }
    }

    select_best_route(&candidates)
}
