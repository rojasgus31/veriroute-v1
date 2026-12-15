//! Airdrop rate limiting: one request per wallet per rolling hour, five per source IP per day.
//! Subjects are stored as SHA-256 hashes so the raw wallet/IP is never written to the database.
//! Checks fail closed: a storage error refuses the request instead of silently allowing it.

use app_db::Database;
use rusqlite::params;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectReasonLimit {
    WalletHourly,
    IpDaily,
    StorageError,
}

const WALLET_WINDOW_SECS: i64 = 3600;
const IP_WINDOW_SECS: i64 = 86400;
const WALLET_LIMIT: i64 = 1;
const IP_LIMIT: i64 = 5;
const RETENTION_SECS: i64 = 172800; // 2 days

fn subject(kind: &str, value: &str) -> String {
    let input = format!("sunroute:airdrop:v1|{kind}|{value}");
    hex::encode(Sha256::digest(input.as_bytes()))
}

fn count_in_window(
    db: &Database,
    subject: &str,
    kind: &str,
    since: i64,
) -> Result<i64, RejectReasonLimit> {
    db.connection()
        .query_row(
            "SELECT COUNT(*) FROM airdrop_requests WHERE kind = ?1 AND subject = ?2 AND requested_at > ?3",
            params![kind, subject, since],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|_| RejectReasonLimit::StorageError)
}

/// Check limits without recording anything. Call `record_airdrop` only after the faucet succeeds.
pub fn check_airdrop_limits(
    db: &Database,
    wallet: &str,
    ip: Option<&str>,
    now: i64,
) -> Result<(), RejectReasonLimit> {
    if count_in_window(
        db,
        &subject("wallet", wallet),
        "wallet",
        now - WALLET_WINDOW_SECS,
    )? >= WALLET_LIMIT
    {
        return Err(RejectReasonLimit::WalletHourly);
    }
    if let Some(ip) = ip {
        if count_in_window(db, &subject("ip", ip), "ip", now - IP_WINDOW_SECS)? >= IP_LIMIT {
            return Err(RejectReasonLimit::IpDaily);
        }
    }
    Ok(())
}

/// Record a successful airdrop (wallet + IP counters in one transaction) and prune old rows.
/// The caller holds no lock across RPC calls; this takes the database lock only for the write.
pub fn record_airdrop(
    db: &Database,
    wallet: &str,
    ip: Option<&str>,
    now: i64,
) -> Result<(), RejectReasonLimit> {
    let wallet_subject = subject("wallet", wallet);
    let tx = db
        .connection()
        .unchecked_transaction()
        .map_err(|_| RejectReasonLimit::StorageError)?;
    tx.execute(
        "INSERT INTO airdrop_requests (kind, subject, requested_at) VALUES ('wallet', ?1, ?2)",
        params![wallet_subject, now],
    )
    .map_err(|_| RejectReasonLimit::StorageError)?;
    if let Some(ip) = ip {
        let ip_subject = subject("ip", ip);
        tx.execute(
            "INSERT INTO airdrop_requests (kind, subject, requested_at) VALUES ('ip', ?1, ?2)",
            params![ip_subject, now],
        )
        .map_err(|_| RejectReasonLimit::StorageError)?;
    }
    let _ = tx.execute(
        "DELETE FROM airdrop_requests WHERE requested_at < ?1",
        params![now - RETENTION_SECS],
    );
    tx.commit().map_err(|_| RejectReasonLimit::StorageError)?;
    Ok(())
}
