use axum::{
    extract::{State, Json},
    response::IntoResponse,
};
use std::sync::Arc;
use crate::AppState;
use app_solana::credit_token::activate_burned_credit;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ActivateRequest {
    pub tx_signature: String,
    pub account: String,
    pub amount_micros: i64,
    pub api_key_id: String,
}

pub async fn activate_handler(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ActivateRequest>,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    match activate_burned_credit(&conn, &payload.tx_signature, &payload.account, payload.amount_micros, &payload.api_key_id) {
        Ok(new_balance) => (axum::http::StatusCode::OK, format!("{{\"new_balance_micros\": {}}}", new_balance)).into_response(),
        Err(app_solana::credit_token::CreditError::ReplaySignatureError(sig)) => {
            (axum::http::StatusCode::CONFLICT, format!("{{\"error\": \"ReplaySignatureError: {}\"}}", sig)).into_response()
        }
        Err(_) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "Error activating credit").into_response(),
    }
}
