use std::net::SocketAddr;
use std::sync::Arc;

use app_config::get_brand_config;
use app_db::Database;
use app_gateway::{build_router, AppState};
use app_providers::{free_demo_catalog, retire_stale_seed_models, seed_database};
use rusqlite::params;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let brand = get_brand_config();
    let db_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "sunroute.db".to_string());
    let db = Database::open(&db_path)?;
    seed_database(&db, &brand)?;
    retire_stale_seed_models(&db)?;

    if brand.free_tier_demo_mode {
        for spec in free_demo_catalog() {
            let _ = db.connection().execute(
                "UPDATE providers
                 SET trust_score = ?1, name = ?2
                 WHERE id = ?3 AND is_seeded = 1 AND canary_breached = 0 AND trust_score < ?1",
                params![spec.trust_score, spec.name, spec.id],
            );
        }
    }

    let cloud_port_env = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok());
    let port: u16 = std::env::var("GATEWAY_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(cloud_port_env)
        .unwrap_or(8080);

    let default_host = if cloud_port_env.is_some() {
        "0.0.0.0"
    } else {
        "127.0.0.1"
    };
    let host_str = std::env::var("GATEWAY_HOST").unwrap_or_else(|_| default_host.to_string());
    let ip: std::net::IpAddr = host_str
        .parse()
        .unwrap_or_else(|_| std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));

    let addr = SocketAddr::new(ip, port);
    let app_name = brand.app_name.clone();
    let cluster = brand.solana_cluster.as_str();

    let mut state = AppState::new(brand, db);
    match app_gateway::secrets::SecretVault::open(std::path::Path::new(&db_path)) {
        Ok(vault) => state = state.with_secret_vault(vault),
        Err(error) => eprintln!("WARNING: provider keys will not survive a restart: {error}"),
    }
    let state = Arc::new(state);
    let router = build_router(state);

    let listener = TcpListener::bind(addr).await?;
    println!("{app_name} gateway listening on {addr} (cluster: {cluster})");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
