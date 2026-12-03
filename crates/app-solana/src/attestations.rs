pub fn publish_audit_attestation(provider_id: &str, breached: bool) -> String {
    format!("solana-attestation:provider:{}:breached:{}", provider_id, breached)
}
