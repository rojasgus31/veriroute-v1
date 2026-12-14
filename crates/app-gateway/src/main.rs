use std::net::SocketAddr;
use std::sync::Arc;

use app_config::get_brand_config;
use app_db::Database;
use app_gateway::{build_router, AppState};
use app_providers::{free_demo_catalog, seed_database};
use rusqlite::params;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let brand = get_brand_config();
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
    axum::serve(listener, router).await?;
    Ok(())
}
