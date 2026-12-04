use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

use crate::SolanaError;

/// Isolates protocol authority signing (for Solana Attestations and mint operations)
/// behind a trait compatible with external KMS or Solana Keychain backends.
pub trait AuthoritySigner: Send + Sync {
    fn pubkey_base58(&self) -> &str;
    fn sign_message(&self, message: &[u8]) -> Result<[u8; 64], SolanaError>;

    fn sign_base58(&self, message: &[u8]) -> Result<String, SolanaError> {
        let sig = self.sign_message(message)?;
        Ok(bs58::encode(sig).into_string())
    }
}

pub struct LocalKeypairSigner {
    signing_key: SigningKey,
    pubkey_b58: String,
}

impl LocalKeypairSigner {
    pub fn from_seed(seed: [u8; 32]) -> Self {
        let signing_key = SigningKey::from_bytes(&seed);
        let pubkey_b58 = bs58::encode(signing_key.verifying_key().as_bytes()).into_string();
        Self {
            signing_key,
            pubkey_b58,
        }
    }

    pub fn from_hex_seed(hex_str: &str) -> Result<Self, SolanaError> {
        let decoded = hex::decode(hex_str.trim())
            .map_err(|e| SolanaError::InvalidSignature(format!("invalid hex seed: {e}")))?;
        let seed: [u8; 32] = decoded.try_into().map_err(|_| {
            SolanaError::InvalidSignature("authority seed must be exactly 32 bytes".to_string())
        })?;
        Ok(Self::from_seed(seed))
    }

    pub fn from_env_or_dev_default() -> Result<Self, SolanaError> {
        if let Ok(seed_hex) = std::env::var("SOLANA_AUTHORITY_SEED_HEX") {
            if !seed_hex.trim().is_empty() {
                return Self::from_hex_seed(&seed_hex);
            }
        }
        Ok(Self::from_seed([0x56; 32]))
    }
}

impl AuthoritySigner for LocalKeypairSigner {
    fn pubkey_base58(&self) -> &str {
        &self.pubkey_b58
    }

    fn sign_message(&self, message: &[u8]) -> Result<[u8; 64], SolanaError> {
        let sig = self.signing_key.sign(message);
        Ok(sig.to_bytes())
    }
}

pub fn verify_ed25519_signature(
    pubkey_base58: &str,
    message: &[u8],
    signature_base58: &str,
) -> Result<(), SolanaError> {
    let pubkey_bytes_vec = bs58::decode(pubkey_base58.trim())
        .into_vec()
        .map_err(|e| SolanaError::InvalidSignature(format!("invalid base58 pubkey: {e}")))?;
    let pubkey_bytes: [u8; 32] = pubkey_bytes_vec.try_into().map_err(|_| {
        SolanaError::InvalidSignature("Solana public key must decode to 32 bytes".to_string())
    })?;

    let verifying_key = VerifyingKey::from_bytes(&pubkey_bytes)
        .map_err(|e| SolanaError::InvalidSignature(format!("invalid Ed25519 pubkey: {e}")))?;

    let sig_bytes_vec = bs58::decode(signature_base58.trim())
        .into_vec()
        .map_err(|e| SolanaError::InvalidSignature(format!("invalid base58 signature: {e}")))?;
    let sig_bytes: [u8; 64] = sig_bytes_vec.try_into().map_err(|_| {
        SolanaError::InvalidSignature("Ed25519 signature must decode to 64 bytes".to_string())
    })?;

    let sig = Signature::from_bytes(&sig_bytes);
    verifying_key
        .verify_strict(message, &sig)
        .map_err(|e| SolanaError::InvalidSignature(format!("Ed25519 verification failed: {e}")))
}
