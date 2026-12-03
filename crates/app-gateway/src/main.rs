use axum::{routing::{get, post}, Router};
use std::sync::Arc;
use tokio::sync::Mutex;

pub mod cache;
pub mod ledger;
pub mod proxy;
pub mod verifier {
    pub mod canary;
    pub mod fingerprint;
}
pub mod routes {
    pub mod credits;
    pub mod canary_trap;
}

pub struct AppState {
    pub db: Mutex<rusqlite::Connection>,
}

#[tokio::main]
async fn main() {
    let conn = match app_db::establish_connection("local.db") {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to establish db connection: {}", e);
            std::process::exit(1);
        }
    };
    
    let state = Arc::new(AppState {
        db: Mutex::new(conn),
    });

    let app = Router::new()
        .route("/v1/chat/completions", post(proxy::chat_completions_handler))
        .route("/v1/credits/activate", post(routes::credits::activate_handler))
        .route("/canary/:token", get(routes::canary_trap::canary_hit_handler))
        .with_state(state);

    let listener = match tokio::net::TcpListener::bind("127.0.0.1:3000").await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Failed to bind port 3000: {}", e);
            std::process::exit(1);
        }
    };

    println!("VeriRoute Gateway running on http://127.0.0.1:3000");
    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("Server error: {}", e);
    }
}
