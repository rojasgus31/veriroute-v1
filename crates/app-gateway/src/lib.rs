pub mod blinks_and_ui;
pub mod cache;
pub mod free_catalog;
pub mod landing_ui;
pub mod ledger;
mod marketplace;
mod openrouter;
mod provider_connect;
mod receipts;
pub mod wallet_actions;
pub mod secrets;
pub mod proxy;
pub mod studio_ui;
pub mod verification;

use app_db::DbError;
use app_providers::ProviderError;
use app_solana::SolanaError;
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use thiserror::Error;

pub use cache::{TtlCache, DEFAULT_CACHE_TTL_SECS};
pub use ledger::{
    apply_routing_fee_micros, compute_token_cost_micros, hash_api_key, reserve_credit,
    settle_reservation, settle_reservation_for_provider, SettlementOutcome,
    MODEL_CREATOR_ROYALTY_BPS,
};
pub use proxy::{
    build_router, dispatch_request, AppState, InProcessRouterUpstream, ReqwestUpstream,
    UpstreamHttpResponse, UpstreamPayload, UpstreamTransport,
};
pub use verification::{
    build_canary_and_fingerprint_probe, build_provider_aware_challenge_probe,
    evaluate_challenge_output, evaluate_fingerprint_output, execute_provider_audit,
    solve_challenge_from_prompt, AuditRunOutcome, RunAuditRequest, VerificationChallenge,
    FINGERPRINT_TRUST_PENALTY,
};

#[derive(Debug, Error)]
pub enum GatewayError {
    #[error("insufficient compute credit: available {available_micros} micros, requested {requested_micros} micros")]
    InsufficientCredit {
        available_micros: i64,
        requested_micros: i64,
    },

    #[error("unauthorized: {0}")]
    Unauthorized(String),

    #[error("{0}")]
    RateLimited(&'static str),

    #[error("{0}")]
    UpstreamRateLimited(String),

    #[error("invalid request: {0}")]
    InvalidRequest(String),

    #[error("reservation not found: {0}")]
    ReservationNotFound(String),

    #[error("reservation already settled or refunded: {0}")]
    AlreadySettled(String),

    #[error("upstream provider failure: {0}")]
    UpstreamFailure(String),

    #[error("{0}")]
    Rejected(String),

    #[error("provider routing error: {0}")]
    Provider(#[from] ProviderError),

    #[error("solana settlement error: {0}")]
    Solana(#[from] SolanaError),

    #[error("database error: {0}")]
    Db(#[from] DbError),

    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

impl IntoResponse for GatewayError {
    fn into_response(self) -> Response {
        let (status, code, extra) = match &self {
            Self::InsufficientCredit {
                available_micros,
                requested_micros,
            } => (
                StatusCode::PAYMENT_REQUIRED,
                "insufficient_credit",
                Some(json!({
                    "available_micros": available_micros,
                    "requested_micros": requested_micros,
                    "x402_supported": true,
                })),
            ),
            Self::Unauthorized(_) => (StatusCode::UNAUTHORIZED, "unauthorized", None),
            Self::RateLimited(_) => (StatusCode::TOO_MANY_REQUESTS, "rate_limited", None),
            Self::UpstreamRateLimited(_) => {
                (StatusCode::TOO_MANY_REQUESTS, "upstream_rate_limited", None)
            }
            Self::InvalidRequest(_) => (StatusCode::BAD_REQUEST, "invalid_request", None),
            Self::Rejected(_) => (StatusCode::BAD_REQUEST, "rejected", None),
            Self::ReservationNotFound(_) => (StatusCode::NOT_FOUND, "reservation_not_found", None),
            Self::AlreadySettled(_) => (StatusCode::CONFLICT, "already_settled", None),
            Self::UpstreamFailure(_) => (StatusCode::BAD_GATEWAY, "upstream_failure", None),
            Self::Provider(ProviderError::NoEligibleRoute(_)) => {
                (StatusCode::SERVICE_UNAVAILABLE, "no_eligible_route", None)
            }
            Self::Provider(_) => (StatusCode::BAD_REQUEST, "provider_error", None),
            Self::Solana(SolanaError::ReplaySignature(_)) => {
                (StatusCode::CONFLICT, "replay_signature", None)
            }
            Self::Solana(SolanaError::StaleChannelVoucher { .. }) => {
                (StatusCode::CONFLICT, "stale_channel_voucher", None)
            }
            Self::Solana(SolanaError::ChannelCapExceeded {
                escrow_cap_micros,
                requested_cumulative_micros,
            }) => (
                StatusCode::PAYMENT_REQUIRED,
                "channel_cap_exceeded",
                Some(json!({
                    "escrow_cap_micros": escrow_cap_micros,
                    "requested_cumulative_micros": requested_cumulative_micros,
                })),
            ),
            Self::Solana(SolanaError::WalletMismatch { .. }) => {
                (StatusCode::FORBIDDEN, "wallet_mismatch", None)
            }
            Self::Solana(SolanaError::InsufficientPayment {
                required_micros,
                paid_micros,
            }) => (
                StatusCode::PAYMENT_REQUIRED,
                "insufficient_x402_payment",
                Some(json!({
                    "required_micros": required_micros,
                    "paid_micros": paid_micros,
                })),
            ),
            Self::Solana(SolanaError::TransactionNotFound(_)) => {
                (StatusCode::NOT_FOUND, "transaction_not_found", None)
            }
            Self::Solana(SolanaError::RpcError(_)) => {
                (StatusCode::BAD_GATEWAY, "solana_rpc_error", None)
            }
            Self::Solana(_) => (StatusCode::BAD_REQUEST, "solana_validation_error", None),
            Self::Db(_) | Self::Sqlite(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "internal_db_error", None)
            }
        };

        let body = json!({
            "error": {
                "message": self.to_string(),
                "type": code,
                "details": extra,
            }
        });

        (status, Json(body)).into_response()
    }
}
