use rusqlite::{Connection, Result};

pub fn run_migrations(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS providers (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            endpoint_url TEXT NOT NULL,
            api_key_hash TEXT,
            trust_score REAL NOT NULL DEFAULT 1.0,
            canary_breached BOOLEAN NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS provider_models (
            provider_id TEXT NOT NULL,
            model_slug TEXT NOT NULL,
            cost_per_million_micros INTEGER NOT NULL, -- micro-USD per 1M tokens
            PRIMARY KEY (provider_id, model_slug),
            FOREIGN KEY (provider_id) REFERENCES providers(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS api_keys (
            id TEXT PRIMARY KEY,
            key_hash TEXT NOT NULL UNIQUE,
            balance_micros INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS credit_reservations (
            id TEXT PRIMARY KEY,
            api_key_id TEXT NOT NULL,
            reserved_micros INTEGER NOT NULL,
            status TEXT NOT NULL, -- 'pending', 'settled', 'refunded'
            created_at INTEGER NOT NULL,
            FOREIGN KEY (api_key_id) REFERENCES api_keys(id)
        );

        CREATE TABLE IF NOT EXISTS processed_signatures (
            tx_signature TEXT PRIMARY KEY,
            account TEXT NOT NULL,
            amount_micros INTEGER NOT NULL,
            processed_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS canary_runs (
            id TEXT PRIMARY KEY,
            provider_id TEXT NOT NULL,
            canary_token TEXT NOT NULL UNIQUE,
            triggered INTEGER NOT NULL DEFAULT 0,
            triggered_at INTEGER,
            FOREIGN KEY (provider_id) REFERENCES providers(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS points_ledger (
            id TEXT PRIMARY KEY,
            api_key_id TEXT NOT NULL,
            points INTEGER NOT NULL,
            reason TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            FOREIGN KEY (api_key_id) REFERENCES api_keys(id)
        );
        "#,
    )?;
    Ok(())
}
