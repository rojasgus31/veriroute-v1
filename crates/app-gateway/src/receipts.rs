//! Signed receipts for model replies. The gateway signs what it observed; it stores nothing.

use std::{sync::Arc, time::Duration};

use app_solana::{
    anchor_memo_text, build_memo_wire_tx, commit, decode_pubkey_32, new_salt, receipt_checks,
    receipt_digest_hex, sign_receipt, validate_tx_signature_shape, AuthorityKind, PrivacyLevel,
    ReceiptFacts, ReceiptPayload, ReceiptPrivacy, ReceiptSource, SignedReceipt, SolanaError,
    RECEIPT_SCHEMA,
};
use axum::{extract::State, Json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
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

/// Receipt request bodies are small; anything larger is not a receipt.
pub(crate) const MAX_BODY_BYTES: usize = 16 * 1024;
const RPC_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
pub(crate) struct AnchorRequest {
    receipt: SignedReceipt,
    wallet: String,
}

#[derive(Deserialize)]
pub(crate) struct VerifyRequest {
    receipt: SignedReceipt,
}

fn bad_request(message: &str) -> GatewayError {
    GatewayError::InvalidRequest(message.to_string())
}

/// An unsigned Memo transaction that writes the receipt digest on devnet. The wallet signs it.
pub(crate) async fn anchor(
    State(state): State<Arc<AppState>>,
    Json(request): Json<AnchorRequest>,
) -> Result<Json<Value>, GatewayError> {
    if state.brand().solana_cluster.as_str() != "devnet" {
        return Err(bad_request("Anchoring is available on devnet only"));
    }
    let receipt = request.receipt;
    let checks = receipt_checks(&receipt);
    if !(checks.schema_ok && checks.digest_ok && checks.signature_ok)
        || receipt.authority_pubkey != state.authority_signer().pubkey_base58()
    {
        return Err(bad_request(
            "This receipt does not verify as issued by this gateway",
        ));
    }
    if receipt.payload.cluster != "devnet" {
        return Err(bad_request("Only devnet receipts can be anchored"));
    }
    let wallet = validate_wallet(Some(&request.wallet))?
        .ok_or_else(|| bad_request("Enter a valid Solana wallet address"))?;
    if receipt
        .payload
        .wallet
        .as_deref()
        .is_some_and(|named| named != wallet)
    {
        return Err(bad_request("This receipt names a different wallet"));
    }
    let _permit = state
        .receipt_slots
        .try_acquire()
        .map_err(|_| GatewayError::RateLimited("Too many requests; try again shortly"))?;
    let blockhash = tokio::time::timeout(
        RPC_TIMEOUT,
        state.solana_verifier().fetch_latest_blockhash(),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .ok_or_else(|| GatewayError::UpstreamFailure("Could not reach Solana devnet".into()))?;
    let prepared = build_memo_wire_tx(
        &wallet,
        &anchor_memo_text(&receipt.payload_sha256_hex),
        &blockhash,
    )?;
    Ok(Json(json!({
        "transaction_base64": prepared.transaction_base64,
        "message_base58": prepared.message_base58,
        "memo": prepared.memo,
        "caip2_chain": "solana:devnet",
        "cluster": "devnet",
    })))
}

/// What the chain says about a receipt's anchor, or why that couldn't be checked.
async fn anchor_state(state: &AppState, receipt: &SignedReceipt) -> Result<Value, GatewayError> {
    let unbound = receipt.payload.wallet.is_none();
    let report = |name: &str, signer: Option<String>, slot: Option<u64>| json!({"state": name, "signer": signer, "slot": slot, "unbound": unbound});
    let Some(signature) = receipt.anchor_signature.as_deref() else {
        return Ok(report("not_anchored", None, None));
    };
    validate_tx_signature_shape(signature).map_err(|_| bad_request("Invalid anchor signature"))?;
    // Only the on-chain lookup needs a permit; the pure checks above and in `verify` do not.
    let _permit = state
        .receipt_slots
        .try_acquire()
        .map_err(|_| GatewayError::RateLimited("Too many requests; try again shortly"))?;
    let fetched = tokio::time::timeout(
        RPC_TIMEOUT,
        state.solana_verifier().fetch_memo_anchor(signature),
    )
    .await;
    let anchor = match fetched {
        Err(_) | Ok(Err(SolanaError::RpcError(_))) => {
            return Ok(report("rpc_unavailable", None, None))
        }
        Ok(Err(SolanaError::TransactionNotFound(_))) => return Ok(report("not_found", None, None)),
        // The transaction was read but holds no Memo instruction.
        Ok(Err(SolanaError::InvalidInstruction(_))) => {
            return Ok(report("memo_mismatch", None, None))
        }
        Ok(Err(_)) => return Ok(report("unreadable_transaction", None, None)),
        Ok(Ok(anchor)) => anchor,
    };
    let actual_digest = receipt_digest_hex(&receipt.payload)?;
    let name = if !anchor.succeeded {
        "failed_transaction"
    } else if anchor.memo != anchor_memo_text(&actual_digest) {
        "memo_mismatch"
    } else if receipt
        .payload
        .wallet
        .as_deref()
        .is_some_and(|named| named != anchor.signer)
    {
        "signer_mismatch"
    } else {
        "verified"
    };
    Ok(report(name, Some(anchor.signer), Some(anchor.slot)))
}

/// Stateless verification. Each check is reported on its own, never as one "verified" flag.
pub(crate) async fn verify(
    State(state): State<Arc<AppState>>,
    Json(request): Json<VerifyRequest>,
) -> Result<Json<Value>, GatewayError> {
    let receipt = request.receipt;
    if receipt.payload.schema != RECEIPT_SCHEMA {
        return Err(bad_request("Unsupported receipt schema"));
    }
    let checks = receipt_checks(&receipt);
    let is_this_gateway = receipt.authority_pubkey == state.authority_signer().pubkey_base58();
    // The receipt's own `authority` field is the signer's claim and can't be trusted. Report what
    // this gateway's key really is, and "unknown" for a receipt another key signed.
    let authority = if !is_this_gateway {
        "unknown"
    } else if state.authority_signer().is_dev_key() {
        "dev"
    } else {
        "configured"
    };
    let anchor = anchor_state(&state, &receipt).await?;
    Ok(Json(json!({
        "checks": {
            "digest": checks.digest_ok,
            "signature": checks.signature_ok,
            "authority": authority,
            // A receipt carries its own signer key, so a valid signature alone only proves the
            // receipt is intact. This says whether the signer is this gateway's key.
            "issuer": {
                "pubkey": receipt.authority_pubkey,
                "is_this_gateway": is_this_gateway,
            },
            "anchor": anchor,
        }
    })))
}

/// The privacy level for a marketplace reply: `canary_checked` when this provider and model have
/// a passed, untriggered SunRoute check from the last 24 hours, otherwise `unverified`. A canary
/// is a tripwire for one kind of leak, so this is evidence and not a retention guarantee.
pub(crate) fn marketplace_privacy(
    db: &app_db::Database,
    provider_id: &str,
    model_slug: &str,
    require_zero_retention: bool,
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
            // For a marketplace reply this records that the request asked for a listing that
            // declares zero retention (`require_zero_retention`), not an OpenRouter ZDR route.
            zdr_requested: require_zero_retention,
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
    fn marketplace_receipt_records_the_zero_retention_request_flag() {
        let db = Database::open_in_memory().unwrap();
        let asked = marketplace_privacy(&db, "p", "m", true, 1_800_000_000).unwrap();
        let not_asked = marketplace_privacy(&db, "p", "m", false, 1_800_000_000).unwrap();
        assert!(asked.facts.zdr_requested);
        assert!(!not_asked.facts.zdr_requested);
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
