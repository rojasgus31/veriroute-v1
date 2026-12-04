use std::sync::Arc;

use app_config::get_brand_config;
use app_db::Database;
use app_gateway::AppState;
use app_mcp::McpServer;
use app_providers::seed_database;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let brand = get_brand_config();
    let db = match std::env::var("DATABASE_PATH") {
        Ok(p) if !p.trim().is_empty() => Database::open(p.trim())?,
        _ => Database::open_in_memory()?,
    };
    seed_database(&db, &brand)?;

    let state = Arc::new(AppState::new(brand, db));
    let server = McpServer::new_with_demo_session(state).await?;
    server.serve_stdio().await?;
    Ok(())
}
