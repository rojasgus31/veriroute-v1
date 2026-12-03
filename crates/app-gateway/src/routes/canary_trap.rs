use axum::{
    extract::{State, Path},
    response::IntoResponse,
};
use std::sync::Arc;
use crate::AppState;
use crate::verifier::canary::record_canary_hit;

pub async fn canary_hit_handler(
    State(state): State<Arc<AppState>>,
    Path(token): Path<String>,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    match record_canary_hit(&conn, &token) {
        Ok(true) => "CANARY_BREACH_RECORDED",
        Ok(false) => "CANARY_TOKEN_NOT_FOUND",
        Err(_) => "INTERNAL_ERROR",
    }
}
