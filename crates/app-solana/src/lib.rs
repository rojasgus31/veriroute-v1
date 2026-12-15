pub mod attestation;
pub mod channel;
pub mod receipt;
pub mod rpc;
pub mod settlement;
pub mod signer;
pub mod tx_builder;

use app_db::DbError;
use thiserror::Error;

pub use attestation::{
    sign_audit_attestation, verify_audit_attestation, AuditAttestationPayload,
    SignedAuditAttestation, AUDIT_ATTESTATION_SCHEMA,
};
pub use channel::{verify_and_claim_channel_voucher, ChannelAccountState, SignedChannelVoucher};
pub use receipt::{
    commit, new_salt, receipt_checks, receipt_digest_hex, sign_receipt, verify_receipt,
    AuthorityKind, PrivacyLevel, ReceiptChecks, ReceiptFacts, ReceiptPayload, ReceiptPrivacy,
    ReceiptSource, SignedReceipt, RECEIPT_SCHEMA,
};
pub use rpc::{
    parse_get_balance, parse_get_recent_signatures, parse_get_token_balances,
    parse_json_parsed_burn_tx, parse_json_parsed_memo_tx, parse_json_parsed_usdc_transfer_tx,
    parse_simulate_transaction, token_accounts_params, AccountSnapshot, JsonRpcSolanaVerifier, MemoAnchor,
    MockSolanaVerifier, SignatureInfo, SimulationOutcome, SolanaRpcVerifier,
    SolanaSettlementConfig, TokenBalance, VerifiedBurnEvent, VerifiedTransferEvent,
    DEFAULT_DEVNET_CREDIT_MINT, DEFAULT_DEVNET_TREASURY_USDC_ATA, DEFAULT_DEVNET_TREASURY_WALLET,
    DEVNET_USDC_MINT, MAINNET_USDC_MINT, SPL_TOKEN_2022_PROGRAM_ID, SPL_TOKEN_PROGRAM_ID,
    SYSTEM_PROGRAM_ID,
};
pub use settlement::{
    activate_credit_burn, apply_verified_burn, apply_verified_x402_transfer, build_x402_challenge,
    settle_x402_payment, validate_tx_signature_shape, CreditActivationReceipt,
    X402PaymentChallenge,
};
pub use signer::{verify_ed25519_signature, AuthoritySigner, LocalKeypairSigner};
pub use tx_builder::{
    anchor_memo_text, build_create_token_account_wire_tx, build_memo_wire_tx,
    build_sol_transfer_wire_tx, build_usdc_topup_wire_tx, build_usdc_transfer_wire_tx,
    decode_pubkey_32, derive_associated_token_address, find_program_address, PreparedMemoTx,
    PreparedUsdcTopupTx, PreparedWalletTx, ASSOCIATED_TOKEN_PROGRAM_ID, MEMO_PROGRAM_ID,
    TOKEN_ACCOUNT_RENT_LAMPORTS,
};

#[derive(Debug, Error)]
pub enum SolanaError {
    #[error("replay detected for already-redeemed Solana signature: {0}")]
    ReplaySignature(String),

    #[error(
        "wallet ownership mismatch: API key belongs to {expected}, transaction signed by {actual}"
    )]
    WalletMismatch { expected: String, actual: String },

    #[error("invalid cryptographic signature or key encoding: {0}")]
    InvalidSignature(String),

    #[error("Solana transaction failed onchain: {0}")]
    TransactionFailed(String),

    #[error("confirmed Solana transaction not found: {0}")]
    TransactionNotFound(String),

    #[error("invalid or missing SPL token instruction: {0}")]
    InvalidInstruction(String),

    #[error(
        "insufficient x402 payment: required {required_micros} micros, paid {paid_micros} micros"
    )]
    InsufficientPayment {
        required_micros: i64,
        paid_micros: i64,
    },

    #[error("stale payment channel voucher (last nonce {last_nonce} / {claimed_micros} micros vs got nonce {got_nonce} / {got_cumulative_micros} micros)")]
    StaleChannelVoucher {
        last_nonce: u64,
        got_nonce: u64,
        claimed_micros: i64,
        got_cumulative_micros: i64,
    },

    #[error("payment channel cap exceeded: cap {escrow_cap_micros} micros, requested {requested_cumulative_micros} micros")]
    ChannelCapExceeded {
        escrow_cap_micros: i64,
        requested_cumulative_micros: i64,
    },

    #[error("payment channel expired: {0}")]
    ChannelExpired(String),

    #[error("unknown API key: {0}")]
    UnknownApiKey(String),

    #[error("Solana RPC error: {0}")]
    RpcError(String),

    #[error("database error: {0}")]
    Db(#[from] DbError),

    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}
