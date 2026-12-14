use std::net::SocketAddr;
use std::sync::Arc;

use app_config::get_brand_config;
use app_db::Database;
use app_gateway::{build_router, AppState};
use app_providers::{free_demo_catalog, seed_database};
use rusqlite::params;
use tokio::net::TcpListener;

/// Loads `KEY=value` lines from `.env` into the process, without overriding real environment variables.
fn load_dotenv() {
    let Ok(text) = std::fs::read_to_string(".env") else { return };
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            if std::env::var_os(key).is_none() {
                std::env::set_var(key, value.trim().trim_matches('"'));
            }
        }
    }
}

// Env is loaded before the runtime starts so no thread can read it while it is written.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    load_dotenv();
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(run())
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let brand = get_brand_config();
    let live_mode = !brand.free_tier_demo_mode;
    let default_db = if brand.free_tier_demo_mode { "solroute.db" } else { "live.db" };
    let db_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| default_db.to_string());
    let db = Database::open(&db_path)?;
    seed_database(&db, &brand)?;
    app_gateway::reputation::recompute_all(&db, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() as i64)?;

    if brand.free_tier_demo_mode {
        for spec in free_demo_catalog() {
            let _ = db.connection().execute(
                "UPDATE providers SET name = ?1 WHERE id = ?2 AND is_seeded = 1",
                params![spec.name, spec.id],
            );
        }
    }

    let port: u16 = std::env::var("GATEWAY_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8080);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let app_name = brand.app_name.clone();
    let cluster = brand.solana_cluster.as_str();

    let state = Arc::new(AppState::new(brand, db));
    let router = build_router(state);

    let listener = TcpListener::bind(addr).await?;
    println!("{app_name} gateway listening on {addr} (cluster: {cluster})");
    app_gateway::log_info!(
        "mode={} db={db_path} operator_token={} cluster={cluster}",
        if live_mode { "live" } else { "demo" },
        if std::env::var("SOLROUTE_OPERATOR_TOKEN").map_or(false, |t| !t.trim().is_empty()) { "set" } else { "MISSING" }
    );
    axum::serve(listener, router).await?;
    Ok(())
}
