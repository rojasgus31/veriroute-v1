//! Provider reputation. The score is computed from recorded evidence and nothing else.

use app_db::{Database, EvidenceKind, EvidenceRow};
use rusqlite::params;

use crate::GatewayError;

/// Same constant the registry uses for a provider with no history.
pub const PRIOR_SCORE: i64 = app_providers::INITIAL_EXTERNAL_TRUST_SCORE;
/// Audits closer together than this add no evidence, so spamming the endpoint moves nothing.
pub const AUDIT_EVIDENCE_WINDOW_SECS: i64 = 600;
pub const MIN_WEIGHT_FOR_RATING: f64 = 5.0;
pub const HALF_LIFE_SECS: i64 = 14 * 86_400;
/// Older events weigh under 1/64 and are not loaded. Breaches are always loaded.
pub const EVIDENCE_WINDOW_SECS: i64 = 6 * HALF_LIFE_SECS;
const WILSON_Z: f64 = 1.64;

#[derive(Debug, Clone, PartialEq)]
pub struct Reputation {
    pub score: i64,
    pub samples: i64,
    pub success_rate: Option<f64>,
    pub p50_latency_ms: Option<i64>,
    pub unrated: bool,
}

fn wilson_lower(success: f64, total: f64) -> f64 {
    if total <= 0.0 {
        return 0.0;
    }
    let p = success / total;
    let z2 = WILSON_Z * WILSON_Z;
    let centre = p + z2 / (2.0 * total);
    let margin = WILSON_Z * ((p * (1.0 - p) + z2 / (4.0 * total)) / total).sqrt();
    ((centre - margin) / (1.0 + z2 / total)).clamp(0.0, 1.0)
}

pub fn compute(events: &[EvidenceRow], now: i64) -> Reputation {
    let mut success_w = 0.0;
    let mut total_w = 0.0;
    let (mut samples, mut ok_count) = (0i64, 0i64);
    let mut latencies = Vec::new();
    let mut breached = false;

    for e in events {
        let ok = match e.kind {
            EvidenceKind::Breach => {
                breached = true;
                continue;
            }
            EvidenceKind::ProbePass | EvidenceKind::RequestOk => true,
            EvidenceKind::ProbeFail | EvidenceKind::RequestError => false,
        };
        let age = (now - e.created_at).max(0) as f64;
        let weight = e.tier.max(1) as f64 * 0.5f64.powf(age / HALF_LIFE_SECS as f64);
        total_w += weight;
        samples += 1;
        if ok {
            success_w += weight;
            ok_count += 1;
        }
        if e.kind == EvidenceKind::RequestOk {
            latencies.push(e.latency_ms);
        }
    }

    latencies.sort_unstable();
    let p50_latency_ms = latencies.get(latencies.len() / 2).copied();
    let success_rate = (samples > 0).then(|| ok_count as f64 / samples as f64);

    if breached {
        return Reputation { score: 0, samples, success_rate, p50_latency_ms, unrated: false };
    }
    if total_w < MIN_WEIGHT_FOR_RATING {
        return Reputation { score: PRIOR_SCORE, samples, success_rate, p50_latency_ms, unrated: true };
    }
    let score = (100.0 * wilson_lower(success_w, total_w)).round() as i64;
    Reputation { score, samples, success_rate, p50_latency_ms, unrated: false }
}

pub fn reputation_of(db: &Database, provider_id: &str, now: i64) -> Result<Reputation, GatewayError> {
    Ok(compute(&db.list_evidence_since(provider_id, now - EVIDENCE_WINDOW_SECS)?, now))
}

pub fn evidence(
    provider_id: &str,
    model_slug: &str,
    kind: EvidenceKind,
    tier: i64,
    latency_ms: i64,
    evidence_hash: Option<String>,
    now: i64,
) -> EvidenceRow {
    EvidenceRow {
        id: format!("ev_{}", uuid::Uuid::new_v4().simple()),
        provider_id: provider_id.to_string(),
        model_slug: model_slug.to_string(),
        kind,
        tier,
        latency_ms,
        evidence_hash,
        created_at: now,
    }
}

/// Recomputes and caches the score from the stored evidence.
pub fn recompute_cached(db: &Database, provider_id: &str, now: i64) -> Result<Reputation, GatewayError> {
    let rep = reputation_of(db, provider_id, now)?;
    db.connection().execute(
        "UPDATE providers SET trust_score = ?1 WHERE id = ?2",
        params![rep.score, provider_id],
    )?;
    Ok(rep)
}

/// Scores below the routing floor drop a provider out of routing, so they would never see new
/// evidence. Recomputing lets old failures fade and the provider return to the prior.
pub fn refresh_low_scores(db: &Database, now: i64) -> Result<(), GatewayError> {
    refresh_where(db, "trust_score < ?1 AND canary_breached = 0", now)
}

/// Replaces every cached score with the computed one, e.g. rows saved before scores were derived.
pub fn recompute_all(db: &Database, now: i64) -> Result<(), GatewayError> {
    refresh_where(db, "?1 = ?1", now)
}

fn refresh_where(db: &Database, condition: &str, now: i64) -> Result<(), GatewayError> {
    let ids: Vec<String> = {
        let mut stmt = db.connection().prepare(&format!("SELECT id FROM providers WHERE {condition}"))?;
        let rows = stmt.query_map(params![PRIOR_SCORE], |r| r.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    for id in ids {
        recompute_cached(db, &id, now)?;
    }
    Ok(())
}

/// Stores one observation, recomputes the provider's score and caches it in `providers.trust_score`.
/// This is the only writer of that column. It opens no transaction; callers may hold one.
pub fn record_evidence(db: &Database, row: EvidenceRow, now: i64) -> Result<Reputation, GatewayError> {
    let provider_id = row.provider_id.clone();
    let row_kind = row.kind;
    let breach = row.kind == EvidenceKind::Breach;
    db.insert_evidence(&row)?;
    if breach {
        db.connection().execute("UPDATE providers SET canary_breached = 1 WHERE id = ?1", params![provider_id])?;
    }
    let rep = recompute_cached(db, &provider_id, now)?;
    crate::log_info!(
        "evidence provider={provider_id} kind={} score={} samples={}{}",
        row_kind.as_str(), rep.score, rep.samples, if rep.unrated { " (unrated)" } else { "" }
    );
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 10_000_000;

    fn ev(kind: EvidenceKind, tier: i64, at: i64) -> EvidenceRow {
        EvidenceRow {
            id: format!("e{at}{tier}{}", kind.as_str()),
            provider_id: "p".into(),
            model_slug: "m".into(),
            kind,
            tier,
            latency_ms: 100,
            evidence_hash: None,
            created_at: at,
        }
    }

    fn many(kind: EvidenceKind, tier: i64, at: i64, n: usize) -> Vec<EvidenceRow> {
        (0..n).map(|i| EvidenceRow { id: format!("{i}-{at}-{tier}-{}", kind.as_str()), ..ev(kind, tier, at) }).collect()
    }

    #[test]
    fn no_events_is_unrated_prior() {
        let r = compute(&[], NOW);
        assert_eq!((r.score, r.unrated, r.samples), (PRIOR_SCORE, true, 0));
        assert_eq!(r.success_rate, None);
    }

    #[test]
    fn ten_passes_scores_between_70_and_85() {
        let r = compute(&many(EvidenceKind::RequestOk, 1, NOW, 10), NOW);
        assert!((70..=85).contains(&r.score), "score {}", r.score);
        assert!(!r.unrated);
    }

    #[test]
    fn fifty_passes_beats_ten_passes() {
        let ten = compute(&many(EvidenceKind::RequestOk, 1, NOW, 10), NOW).score;
        let fifty = compute(&many(EvidenceKind::RequestOk, 1, NOW, 50), NOW).score;
        assert!(fifty > ten);
    }

    #[test]
    fn three_failures_stay_unrated() {
        let r = compute(&many(EvidenceKind::RequestError, 1, NOW, 3), NOW);
        assert_eq!((r.score, r.unrated), (PRIOR_SCORE, true));
    }

    #[test]
    fn many_failures_drop_below_50() {
        let r = compute(&many(EvidenceKind::RequestError, 1, NOW, 10), NOW);
        assert!(r.score < 50, "score {}", r.score);
    }

    #[test]
    fn old_failures_fade() {
        let mut events = many(EvidenceKind::ProbeFail, 1, NOW - 90 * 86_400, 20);
        events.extend(many(EvidenceKind::RequestOk, 1, NOW, 10));
        assert!(compute(&events, NOW).score > 70);
    }

    #[test]
    fn future_timestamps_count_as_now() {
        let future = compute(&many(EvidenceKind::RequestOk, 1, NOW + 1_000_000, 10), NOW);
        let present = compute(&many(EvidenceKind::RequestOk, 1, NOW, 10), NOW);
        assert_eq!(future.score, present.score);
    }

    #[test]
    fn breach_is_permanent() {
        let mut events = vec![ev(EvidenceKind::Breach, 1, NOW - 10)];
        events.extend(many(EvidenceKind::RequestOk, 1, NOW, 100));
        let r = compute(&events, NOW);
        assert_eq!((r.score, r.unrated), (0, false));
    }

    #[test]
    fn heavier_tier_counts_more() {
        let light = compute(&many(EvidenceKind::ProbePass, 1, NOW, 3), NOW);
        let heavy = compute(&many(EvidenceKind::ProbePass, 3, NOW, 3), NOW);
        assert!(light.unrated && !heavy.unrated && heavy.score > light.score);
    }
}
