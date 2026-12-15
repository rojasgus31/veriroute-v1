//! Signed inference receipts. A receipt states what SunRoute asked for and what the provider
//! reported. It is tamper-evident, not a guarantee about how a provider handled a prompt.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    signer::{verify_ed25519_signature, AuthoritySigner},
    SolanaError,
};

pub const RECEIPT_SCHEMA: &str = "sunroute.inference_receipt.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyLevel {
    RetentionRoutingNotRequested,
    RetentionRoutingRequestedRouteListed,
    CanaryChecked,
    Unverified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptSource {
    OpenrouterPersonal,
    MarketplaceDeclared,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorityKind {
    Configured,
    Dev,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptFacts {
    pub zdr_requested: bool,
    pub zero_retention_route_listed: Option<bool>,
    pub safety_retention: Option<bool>,
    pub canary_checked_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptPrivacy {
    pub level: PrivacyLevel,
    pub facts: ReceiptFacts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptPayload {
    pub schema: String,
    pub receipt_id: String,
    pub cluster: String,
    pub issued_at: i64,
    pub source: ReceiptSource,
    pub requested_model: String,
    pub reported_model: Option<String>,
    pub reported_provider: Option<String>,
    pub generation_id: Option<String>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub latency_ms: u64,
    pub privacy: ReceiptPrivacy,
    /// The wallet the client reported when asking. A claim; the gateway does not prove control.
    pub wallet: Option<String>,
    pub authority: AuthorityKind,
    pub prompt_commitment: String,
    pub reply_commitment: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedReceipt {
    pub payload: ReceiptPayload,
    pub payload_sha256_hex: String,
    pub authority_pubkey: String,
    pub signature_base58: String,
    /// Added by the client after anchoring. Not covered by the signature.
    #[serde(default)]
    pub anchor_signature: Option<String>,
    /// Signature of an approved wallet action linked to this receipt by the client.
    /// Not covered by the signature.
    #[serde(default)]
    pub action_signature: Option<String>,
}

/// 32 random bytes, returned to the requester once and never stored.
pub fn new_salt() -> [u8; 32] {
    let mut salt = [0u8; 32];
    salt[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    salt[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    salt
}

/// Hex of `sha256(salt || text)`. Without the salt the text can't be guessed from the receipt.
pub fn commit(salt: &[u8; 32], text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(text.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn receipt_digest_hex(payload: &ReceiptPayload) -> Result<String, SolanaError> {
    let bytes = serde_json::to_vec(payload)
        .map_err(|e| SolanaError::InvalidInstruction(format!("receipt serialize error: {e}")))?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

fn signing_message(digest_hex: &str) -> Vec<u8> {
    format!("sunroute:receipt:v1|{digest_hex}").into_bytes()
}

pub fn sign_receipt(
    signer: &dyn AuthoritySigner,
    payload: ReceiptPayload,
) -> Result<SignedReceipt, SolanaError> {
    let payload_sha256_hex = receipt_digest_hex(&payload)?;
    let signature_base58 = signer.sign_base58(&signing_message(&payload_sha256_hex))?;
    Ok(SignedReceipt {
        payload,
        payload_sha256_hex,
        authority_pubkey: signer.pubkey_base58().to_string(),
        signature_base58,
        anchor_signature: None,
        action_signature: None,
    })
}

/// Each integrity check on its own, so a verifier can say exactly what failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptChecks {
    pub schema_ok: bool,
    /// The claimed digest equals the digest of the payload as presented.
    pub digest_ok: bool,
    /// The signature is valid, for the claimed key, over the digest of the payload as presented.
    pub signature_ok: bool,
}

pub fn receipt_checks(receipt: &SignedReceipt) -> ReceiptChecks {
    let actual = receipt_digest_hex(&receipt.payload).ok();
    ReceiptChecks {
        schema_ok: receipt.payload.schema == RECEIPT_SCHEMA,
        digest_ok: actual.as_deref() == Some(receipt.payload_sha256_hex.as_str()),
        signature_ok: actual.is_some_and(|digest| {
            verify_ed25519_signature(
                &receipt.authority_pubkey,
                &signing_message(&digest),
                &receipt.signature_base58,
            )
            .is_ok()
        }),
    }
}

pub fn verify_receipt(receipt: &SignedReceipt) -> Result<(), SolanaError> {
    if receipt.payload.schema != RECEIPT_SCHEMA {
        return Err(SolanaError::InvalidInstruction(format!(
            "unsupported receipt schema: {}",
            receipt.payload.schema
        )));
    }
    let expected = receipt_digest_hex(&receipt.payload)?;
    if expected != receipt.payload_sha256_hex {
        return Err(SolanaError::InvalidSignature(
            "receipt SHA-256 digest mismatch".to_string(),
        ));
    }
    verify_ed25519_signature(
        &receipt.authority_pubkey,
        &signing_message(&expected),
        &receipt.signature_base58,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signer::LocalKeypairSigner;

    fn payload() -> ReceiptPayload {
        let salt = [7u8; 32];
        ReceiptPayload {
            schema: RECEIPT_SCHEMA.to_string(),
            receipt_id: "rcpt_test".into(),
            cluster: "devnet".into(),
            issued_at: 1_800_000_000,
            source: ReceiptSource::OpenrouterPersonal,
            requested_model: "meta/muse-ember-1.1:free".into(),
            reported_model: Some("meta/muse-ember-1.1:free".into()),
            reported_provider: None,
            generation_id: Some("gen-1".into()),
            prompt_tokens: Some(3),
            completion_tokens: Some(9),
            latency_ms: 812,
            privacy: ReceiptPrivacy {
                level: PrivacyLevel::RetentionRoutingRequestedRouteListed,
                facts: ReceiptFacts {
                    zdr_requested: true,
                    zero_retention_route_listed: Some(true),
                    safety_retention: Some(false),
                    canary_checked_at: None,
                },
            },
            wallet: None,
            authority: AuthorityKind::Configured,
            prompt_commitment: commit(&salt, "hello"),
            reply_commitment: commit(&salt, "world"),
        }
    }

    fn signer() -> LocalKeypairSigner {
        LocalKeypairSigner::from_seed([9u8; 32])
    }

    #[test]
    fn receipt_round_trips_and_verifies() {
        let signed = sign_receipt(&signer(), payload()).unwrap();
        assert_eq!(signed.authority_pubkey, signer().pubkey_base58());
        verify_receipt(&signed).unwrap();
        let json = serde_json::to_string(&signed).unwrap();
        let back: SignedReceipt = serde_json::from_str(&json).unwrap();
        verify_receipt(&back).unwrap();
    }

    #[test]
    fn changing_any_signed_field_fails_verification() {
        let signed = sign_receipt(&signer(), payload()).unwrap();
        let mutations: Vec<(&str, Box<dyn Fn(&mut ReceiptPayload)>)> = vec![
            (
                "requested_model",
                Box::new(|p| p.requested_model = "other".into()),
            ),
            (
                "privacy.level",
                Box::new(|p| p.privacy.level = PrivacyLevel::Unverified),
            ),
            (
                "wallet none->some",
                Box::new(|p| p.wallet = Some("w".into())),
            ),
            (
                "reported_provider none->some",
                Box::new(|p| p.reported_provider = Some("Google".into())),
            ),
            ("latency_ms", Box::new(|p| p.latency_ms += 1)),
            ("authority", Box::new(|p| p.authority = AuthorityKind::Dev)),
            (
                "reply_commitment",
                Box::new(|p| p.reply_commitment = "00".into()),
            ),
        ];
        for (name, mutate) in mutations {
            let mut tampered = signed.clone();
            mutate(&mut tampered.payload);
            assert!(
                verify_receipt(&tampered).is_err(),
                "{name} was not detected"
            );
        }
    }

    #[test]
    fn anchor_signature_is_not_part_of_the_digest() {
        let mut signed = sign_receipt(&signer(), payload()).unwrap();
        signed.anchor_signature = Some("5xAnchorSignature".into());
        verify_receipt(&signed).unwrap();
    }

    #[test]
    fn action_signature_does_not_change_the_digest_or_verification() {
        let mut signed = sign_receipt(&signer(), payload()).unwrap();
        let digest_before = signed.payload_sha256_hex.clone();
        signed.action_signature = Some("5xActionSignature".into());
        verify_receipt(&signed).unwrap();
        assert_eq!(signed.payload_sha256_hex, digest_before);
        let checks = receipt_checks(&signed);
        assert!(checks.digest_ok && checks.signature_ok);
    }

    #[test]
    fn commitments_differ_by_salt_and_hide_text() {
        let a = commit(&[1u8; 32], "secret prompt");
        let b = commit(&[2u8; 32], "secret prompt");
        assert_ne!(a, b);
        assert!(!a.contains("secret"));
        assert_eq!(a.len(), 64);
        assert_ne!(new_salt(), new_salt());
    }

    #[test]
    fn checks_report_schema_digest_and_signature_separately() {
        let signed = sign_receipt(&signer(), payload()).unwrap();
        let ok = receipt_checks(&signed);
        assert!(ok.schema_ok && ok.digest_ok && ok.signature_ok);

        // Editing the payload breaks the digest and the signature over what is actually claimed.
        let mut edited = signed.clone();
        edited.payload.latency_ms += 1;
        let checks = receipt_checks(&edited);
        assert!(checks.schema_ok && !checks.digest_ok && !checks.signature_ok);

        // A signature from another key over the same digest is not a valid signature.
        let mut resigned = signed.clone();
        resigned.signature_base58 =
            sign_receipt(&LocalKeypairSigner::from_seed([5u8; 32]), payload())
                .unwrap()
                .signature_base58;
        let checks = receipt_checks(&resigned);
        assert!(checks.digest_ok && !checks.signature_ok);
    }

    #[test]
    fn wrong_schema_is_rejected() {
        let mut p = payload();
        p.schema = "something.else".into();
        let signed = sign_receipt(&signer(), p).unwrap();
        assert!(verify_receipt(&signed).is_err());
    }
}
