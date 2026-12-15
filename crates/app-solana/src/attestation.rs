use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    signer::{verify_ed25519_signature, AuthoritySigner},
    SolanaError,
};

pub const AUDIT_ATTESTATION_SCHEMA: &str = "sunroute.provider_audit.v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditAttestationPayload {
    pub schema: String,
    pub cluster: String,
    pub provider_id: String,
    pub model_slug: String,
    pub canary_run_id: String,
    pub fingerprint_passed: bool,
    pub canary_breached: bool,
    pub tee_receipt_present: bool,
    pub latency_ms: i64,
    pub timestamp: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedAuditAttestation {
    pub payload: AuditAttestationPayload,
    pub payload_sha256_hex: String,
    pub authority_pubkey: String,
    pub signature_base58: String,
}

fn compute_payload_digest_hex(payload: &AuditAttestationPayload) -> Result<String, SolanaError> {
    let canonical_bytes = serde_json::to_vec(payload).map_err(|e| {
        SolanaError::InvalidInstruction(format!("attestation serialize error: {e}"))
    })?;
    let mut hasher = Sha256::new();
    hasher.update(&canonical_bytes);
    Ok(hex::encode(hasher.finalize()))
}

fn signing_domain_message(payload_sha256_hex: &str) -> Vec<u8> {
    format!("sunroute:attestation:v1|{payload_sha256_hex}").into_bytes()
}

pub fn sign_audit_attestation(
    signer: &dyn AuthoritySigner,
    payload: AuditAttestationPayload,
) -> Result<SignedAuditAttestation, SolanaError> {
    let payload_sha256_hex = compute_payload_digest_hex(&payload)?;
    let msg = signing_domain_message(&payload_sha256_hex);
    let signature_base58 = signer.sign_base58(&msg)?;

    Ok(SignedAuditAttestation {
        payload,
        payload_sha256_hex,
        authority_pubkey: signer.pubkey_base58().to_string(),
        signature_base58,
    })
}

pub fn verify_audit_attestation(attestation: &SignedAuditAttestation) -> Result<(), SolanaError> {
    if attestation.payload.schema != AUDIT_ATTESTATION_SCHEMA {
        return Err(SolanaError::InvalidInstruction(format!(
            "unsupported attestation schema: {}",
            attestation.payload.schema
        )));
    }

    let expected_hex = compute_payload_digest_hex(&attestation.payload)?;
    if expected_hex != attestation.payload_sha256_hex {
        return Err(SolanaError::InvalidSignature(
            "attestation SHA-256 digest mismatch".to_string(),
        ));
    }

    let msg = signing_domain_message(&expected_hex);
    verify_ed25519_signature(
        &attestation.authority_pubkey,
        &msg,
        &attestation.signature_base58,
    )
}
