use rusqlite::{Connection, OptionalExtension};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum CreditError {
    #[error("Replay attack detected: signature already processed: {0}")]
    ReplaySignatureError(String),
    #[error("Database error: {0}")]
    DbError(#[from] rusqlite::Error),
}

pub fn activate_burned_credit(
    conn: &Connection,
    tx_signature: &str,
    account: &str,
    amount_micros: i64,
    api_key_id: &str,
) -> Result<i64, CreditError> {
    // Check if signature already processed
    let existing: Option<String> = conn.query_row(
        "SELECT tx_signature FROM processed_signatures WHERE tx_signature = ?1",
        [tx_signature],
        |row| row.get(0),
    ).optional()?;

    if existing.is_some() {
        return Err(CreditError::ReplaySignatureError(tx_signature.to_string()));
    }

    // Insert signature
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    conn.execute(
        "INSERT INTO processed_signatures (tx_signature, account, amount_micros, processed_at) VALUES (?1, ?2, ?3, ?4)",
        (tx_signature, account, amount_micros, now),
    )?;

    // Update api key balance
    conn.execute(
        "UPDATE api_keys SET balance_micros = balance_micros + ?1 WHERE id = ?2",
        (amount_micros, api_key_id),
    )?;

    let new_balance: i64 = conn.query_row(
        "SELECT balance_micros FROM api_keys WHERE id = ?1",
        [api_key_id],
        |row| row.get(0),
    )?;

    Ok(new_balance)
}
