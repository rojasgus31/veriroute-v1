//! Signed receipts for model replies. The gateway signs what it observed; it stores nothing.

use app_solana::{
    commit, decode_pubkey_32, new_salt, sign_receipt, AuthorityKind, PrivacyLevel, ReceiptFacts,
    ReceiptPayload, ReceiptPrivacy, ReceiptSource, SignedReceipt, RECEIPT_SCHEMA,
};
use serde::Serialize;
use uuid::Uuid;

use crate::{openrouter::CatalogModel, proxy::now_unix_ts, AppState, GatewayError};

pub(crate) struct ReceiptInput<'a> {
    pub source: ReceiptSource,
    pub requested_model: &'a str,
    pub reported_model: Option<String>,
    pub reported_provider: Option<String>,
    pub generation_id: Option<String>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub latency_ms: u64,
    pub privacy: ReceiptPrivacy,
    pub wallet: Option<&'a str>,
    pub prompt: &'a str,
    pub reply: &'a str,
}

/// The receipt plus the two salts that open its commitments. Returned once, never stored.
#[derive(Serialize)]
pub(crate) struct IssuedReceipt {
    pub receipt: SignedReceipt,
    pub prompt_salt_hex: String,
    pub reply_salt_hex: String,
}

/// A wallet the client reports must be a real 32-byte base58 address. Checked before any model
/// call so a bad value can't waste a request.
pub(crate) fn validate_wallet(wallet: Option<&str>) -> Result<Option<String>, GatewayError> {
    let Some(wallet) = wallet else {
        return Ok(None);
    };
    let wallet = wallet.trim();
    decode_pubkey_32(wallet, "wallet")
        .map_err(|_| GatewayError::InvalidRequest("Enter a valid Solana wallet address".into()))?;
    Ok(Some(wallet.to_string()))
}

pub(crate) fn issue_receipt(
    state: &AppState,
    input: ReceiptInput<'_>,
) -> Result<IssuedReceipt, GatewayError> {
    let wallet = validate_wallet(input.wallet)?;
    let prompt_salt = new_salt();
    let reply_salt = new_salt();
    let signer = state.authority_signer();
    let payload = ReceiptPayload {
        schema: RECEIPT_SCHEMA.to_string(),
        receipt_id: format!("rcpt_{}", Uuid::new_v4().simple()),
        cluster: state.brand().solana_cluster.as_str().to_string(),
        issued_at: now_unix_ts(),
        source: input.source,
        requested_model: input.requested_model.to_string(),
        reported_model: input.reported_model,
        reported_provider: input.reported_provider,
        generation_id: input.generation_id,
        prompt_tokens: input.prompt_tokens,
        completion_tokens: input.completion_tokens,
        latency_ms: input.latency_ms,
        privacy: input.privacy,
        wallet,
        authority: if signer.is_dev_key() {
            AuthorityKind::Dev
        } else {
            AuthorityKind::Configured
        },
        prompt_commitment: commit(&prompt_salt, input.prompt),
        reply_commitment: commit(&reply_salt, input.reply),
    };
    Ok(IssuedReceipt {
        receipt: sign_receipt(signer, payload)?,
        prompt_salt_hex: hex::encode(prompt_salt),
        reply_salt_hex: hex::encode(reply_salt),
    })
}

/// The privacy level for a marketplace reply: `canary_checked` when this provider and model have
/// a passed, untriggered SunRoute check from the last 24 hours, otherwise `unverified`. A canary
/// is a tripwire for one kind of leak, so this is evidence and not a retention guarantee.
pub(crate) fn marketplace_privacy(
    db: &app_db::Database,
    provider_id: &str,
    model_slug: &str,
    now: i64,
) -> Result<ReceiptPrivacy, GatewayError> {
    const FRESH_SECS: i64 = 24 * 60 * 60;
    let checked_at: Option<i64> = db.connection().query_row(
        "SELECT MAX(created_at) FROM canary_runs
         WHERE provider_id = ?1 AND model_slug = ?2
           AND fingerprint_passed = 1 AND canary_triggered = 0 AND created_at > ?3
           AND NOT EXISTS (SELECT 1 FROM canary_runs t
                           WHERE t.provider_id = ?1 AND t.canary_triggered = 1)",
        rusqlite::params![provider_id, model_slug, now - FRESH_SECS],
        |row| row.get(0),
    )?;
    Ok(ReceiptPrivacy {
        level: if checked_at.is_some() {
            PrivacyLevel::CanaryChecked
        } else {
            PrivacyLevel::Unverified
        },
        facts: ReceiptFacts {
            zdr_requested: false,
            zero_retention_route_listed: None,
            safety_retention: None,
            canary_checked_at: checked_at,
        },
    })
}

/// The privacy level for an OpenRouter reply, from what the server asked for and what
/// OpenRouter's zero-retention list said about this exact model at request time.
pub(crate) fn openrouter_privacy(
    zdr_requested: bool,
    model: Option<&CatalogModel>,
) -> ReceiptPrivacy {
    let route = model.map_or("unknown", |model| model.retention_route);
    let listed = match route {
        "listed" => Some(true),
        "degraded" | "none" => Some(false),
        _ => None,
    };
    let level = match (zdr_requested, route) {
        (false, _) => PrivacyLevel::RetentionRoutingNotRequested,
        (true, "listed") => PrivacyLevel::RetentionRoutingRequestedRouteListed,
        // Strict mode refuses models without a listed route, so this is a defensive fallback.
        (true, _) => PrivacyLevel::Unverified,
    };
    ReceiptPrivacy {
        level,
        facts: ReceiptFacts {
            zdr_requested,
            zero_retention_route_listed: listed,
            safety_retention: model.and_then(|model| model.safety_retention),
            canary_checked_at: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use app_config::get_brand_config_from_map;
    use app_db::Database;
    use app_solana::{commit, verify_receipt, AuthorityKind, PrivacyLevel, ReceiptSource};
    use axum::Router;

    use super::*;
    use crate::{openrouter::CatalogModel, AppState};

    const WALLET: &str = "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg";

    fn state() -> AppState {
        AppState::with_mock_upstream(
            get_brand_config_from_map(&HashMap::new()),
            Database::open_in_memory().unwrap(),
            Router::new(),
        )
    }

    fn input<'a>(prompt: &'a str, reply: &'a str, privacy: ReceiptPrivacy) -> ReceiptInput<'a> {
        ReceiptInput {
            source: ReceiptSource::OpenrouterPersonal,
            requested_model: "t/model:free",
            reported_model: Some("t/model:free".into()),
            reported_provider: None,
            generation_id: Some("gen-1".into()),
            prompt_tokens: Some(2),
            completion_tokens: Some(5),
            latency_ms: 40,
            privacy,
            wallet: None,
            prompt,
            reply,
        }
    }

    fn model(route: &'static str, safety: Option<bool>) -> CatalogModel {
        CatalogModel::for_test("t/model:free", route, safety)
    }

    #[test]
    fn receipt_never_contains_prompt_or_reply_text() {
        let state = state();
        let privacy = openrouter_privacy(false, None);
        let issued = issue_receipt(
            &state,
            input("PROMPT-SECRET-XYZ", "REPLY-SECRET-ABC", privacy),
        )
        .unwrap();
        let text = serde_json::to_string(&issued.receipt).unwrap();
        assert!(!text.contains("PROMPT-SECRET-XYZ"));
        assert!(!text.contains("REPLY-SECRET-ABC"));
        verify_receipt(&issued.receipt).unwrap();
        // The returned salts open the commitments, and only they do.
        let salt: [u8; 32] = hex::decode(&issued.prompt_salt_hex)
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(
            issued.receipt.payload.prompt_commitment,
            commit(&salt, "PROMPT-SECRET-XYZ")
        );
        let reply_salt: [u8; 32] = hex::decode(&issued.reply_salt_hex)
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(
            issued.receipt.payload.reply_commitment,
            commit(&reply_salt, "REPLY-SECRET-ABC")
        );
        assert_ne!(issued.prompt_salt_hex, issued.reply_salt_hex);
    }

    #[test]
    fn invalid_wallet_is_rejected_before_signing() {
        assert!(validate_wallet(Some("not-a-wallet")).is_err());
        assert!(validate_wallet(Some("")).is_err());
        assert!(validate_wallet(Some(&"1".repeat(100))).is_err());
        assert!(validate_wallet(None).unwrap().is_none());
        assert_eq!(
            validate_wallet(Some(WALLET)).unwrap(),
            Some(WALLET.to_string())
        );
        let mut bad = input("p", "r", openrouter_privacy(false, None));
        bad.wallet = Some("garbage");
        assert!(issue_receipt(&state(), bad).is_err());
    }

    #[test]
    fn authority_label_follows_the_signer() {
        let state = state();
        let issued =
            issue_receipt(&state, input("p", "r", openrouter_privacy(false, None))).unwrap();
        let expected = if state.authority_signer().is_dev_key() {
            AuthorityKind::Dev
        } else {
            AuthorityKind::Configured
        };
        assert_eq!(issued.receipt.payload.authority, expected);
    }

    #[test]
    fn standard_mode_records_not_requested_even_when_a_route_exists() {
        let privacy = openrouter_privacy(false, Some(&model("listed", Some(false))));
        assert_eq!(privacy.level, PrivacyLevel::RetentionRoutingNotRequested);
        assert!(!privacy.facts.zdr_requested);
        assert_eq!(privacy.facts.zero_retention_route_listed, Some(true));
    }

    #[test]
    fn strict_mode_records_route_listed_only_for_a_listed_route() {
        let listed = openrouter_privacy(true, Some(&model("listed", Some(true))));
        assert_eq!(
            listed.level,
            PrivacyLevel::RetentionRoutingRequestedRouteListed
        );
        assert!(listed.facts.zdr_requested);
        assert_eq!(listed.facts.safety_retention, Some(true));
    }

    #[test]
    fn look_alike_model_whose_free_endpoint_is_not_zero_retention_is_not_listed() {
        for route in ["none", "degraded", "unknown"] {
            let privacy = openrouter_privacy(true, Some(&model(route, None)));
            assert_eq!(privacy.level, PrivacyLevel::Unverified, "{route}");
            assert_ne!(
                privacy.facts.zero_retention_route_listed,
                Some(true),
                "{route}"
            );
        }
        assert_eq!(
            openrouter_privacy(true, None).level,
            PrivacyLevel::Unverified
        );
    }
}
