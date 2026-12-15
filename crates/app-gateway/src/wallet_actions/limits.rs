//! Airdrop rate limiting: one request per wallet per rolling hour, five per source IP per day.
//! Subjects are stored as SHA-256 hashes so the raw wallet/IP is never written to the database.

use app_db::Database;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectReasonLimit {
    WalletHourly,
    IpDaily,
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

/// Check and record an airdrop request. Returns `Err(RejectReasonLimit)` when a cap would be
/// exceeded; otherwise records the request and returns `Ok(())`. Old rows (older than two days)
/// are deleted on every write.
pub fn check_and_record_airdrop(
    db: &Database,
    wallet: &str,
    ip: Option<&str>,
    now: i64,
) -> Result<(), RejectReasonLimit> {
    let conn = db.connection();
    let wallet_subject = subject("wallet", wallet);

    let wallet_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM airdrop_requests WHERE kind = 'wallet' AND subject = ?1 AND requested_at > ?2",
            (&wallet_subject, &(now - WALLET_WINDOW_SECS)),
            |row| row.get(0),
        )
        .unwrap_or(0);
    if wallet_count >= WALLET_LIMIT {
        return Err(RejectReasonLimit::WalletHourly);
    }

    if let Some(ip) = ip {
        let ip_subject = subject("ip", ip);
        let ip_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM airdrop_requests WHERE kind = 'ip' AND subject = ?1 AND requested_at > ?2",
                (&ip_subject, &(now - IP_WINDOW_SECS)),
                |row| row.get(0),
            )
            .unwrap_or(0);
        if ip_count >= IP_LIMIT {
            return Err(RejectReasonLimit::IpDaily);
        }
    }

    // Record only after the check passes.
    let _ = conn.execute(
        "INSERT INTO airdrop_requests (kind, subject, requested_at) VALUES ('wallet', ?1, ?2)",
        (&wallet_subject, now),
    );
    if let Some(ip) = ip {
        let ip_subject = subject("ip", ip);
        let _ = conn.execute(
            "INSERT INTO airdrop_requests (kind, subject, requested_at) VALUES ('ip', ?1, ?2)",
            (&ip_subject, now),
        );
    }

    // Retention: drop anything older than two days.
    let _ = conn.execute(
        "DELETE FROM airdrop_requests WHERE requested_at < ?1",
        (&(now - RETENTION_SECS),),
    );

    Ok(())
}
