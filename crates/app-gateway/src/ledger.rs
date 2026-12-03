use rusqlite::Connection;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum LedgerError {
    #[error("Insufficient balance or overdraft")]
    InsufficientBalance,
    #[error("Database error: {0}")]
    DbError(#[from] rusqlite::Error),
}

pub fn reserve_credit(conn: &Connection, api_key_id: &str, max_micros: i64) -> Result<String, LedgerError> {
    let balance: i64 = conn.query_row(
        "SELECT balance_micros FROM api_keys WHERE id = ?1",
        [api_key_id],
        |row| row.get(0),
    ).unwrap_or(0);

    if balance < max_micros {
        return Err(LedgerError::InsufficientBalance);
    }

    // Deduct hold from balance and create reservation
    conn.execute(
        "UPDATE api_keys SET balance_micros = balance_micros - ?1 WHERE id = ?2",
        (max_micros, api_key_id),
    )?;

    let reservation_id = uuid::Uuid::new_v4().to_string();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    conn.execute(
        "INSERT INTO credit_reservations (id, api_key_id, reserved_micros, status, created_at) VALUES (?1, ?2, ?3, 'pending', ?4)",
        (&reservation_id, api_key_id, max_micros, now),
    )?;

    Ok(reservation_id)
}

pub fn settle_reservation(
    conn: &Connection,
    reservation_id: &str,
    actual_micros: i64,
    fee_bps: u32,
) -> Result<(), LedgerError> {
    let (api_key_id, reserved_micros): (String, i64) = conn.query_row(
        "SELECT api_key_id, reserved_micros FROM credit_reservations WHERE id = ?1 AND status = 'pending'",
        [reservation_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;

    // Calculate refund if actual < reserved
    let fee = (actual_micros * fee_bps as i64) / 10000;
    let total_cost = actual_micros + fee;

    let refund = reserved_micros - total_cost;
    if refund > 0 {
        conn.execute(
            "UPDATE api_keys SET balance_micros = balance_micros + ?1 WHERE id = ?2",
            (refund, &api_key_id),
        )?;
    } else if refund < 0 {
        // If actual exceeded reservation (overdraft), deduct remaining
        conn.execute(
            "UPDATE api_keys SET balance_micros = balance_micros + ?1 WHERE id = ?2",
            (refund, &api_key_id), // refund is negative here
        )?;
    }

    conn.execute(
        "UPDATE credit_reservations SET status = 'settled' WHERE id = ?1",
        [reservation_id],
    )?;

    // Accrue TGE points
    let points = total_cost / 1000; // 1 point per 1,000 micro-USD ($0.001)
    if points > 0 {
        let pt_id = uuid::Uuid::new_v4().to_string();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        conn.execute(
            "INSERT INTO points_ledger (id, api_key_id, points, reason, created_at) VALUES (?1, ?2, ?3, 'inference_spend', ?4)",
            (&pt_id, &api_key_id, points, now),
        )?;
    }

    Ok(())
}
