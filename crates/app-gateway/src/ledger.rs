use app_db::{CreditReservationRow, Database, PointsReason, ReservationStatus};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::GatewayError;

/// Default open-source model creator royalty share: 5% (500 bps) of upstream compute spend
/// when a provider route has an attributed `model_creator_wallet`.
pub const MODEL_CREATOR_ROYALTY_BPS: u16 = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettlementOutcome {
    pub reservation_id: String,
    pub charged_micros: i64,
    pub refunded_micros: i64,
    pub points_awarded: i64,
    pub provider_payout_micros: i64,
    pub creator_royalty_micros: i64,
    pub protocol_fee_micros: i64,
}

struct ImmediateTx<'a> {
    conn: &'a rusqlite::Connection,
    committed: bool,
}

impl<'a> ImmediateTx<'a> {
    fn begin(conn: &'a rusqlite::Connection) -> Result<Self, GatewayError> {
        conn.execute_batch("BEGIN IMMEDIATE")?;
        Ok(Self {
            conn,
            committed: false,
        })
    }

    fn commit(mut self) -> Result<(), GatewayError> {
        self.conn.execute_batch("COMMIT")?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for ImmediateTx<'_> {
    fn drop(&mut self) {
        if !self.committed {
            let _ = self.conn.execute_batch("ROLLBACK");
        }
    }
}

pub fn hash_api_key(raw_key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_key.trim().as_bytes());
    hex::encode(hasher.finalize())
}

pub fn compute_token_cost_micros(total_tokens: i64, price_micros_per_million: i64) -> i64 {
    if total_tokens <= 0 || price_micros_per_million <= 0 {
        return 0;
    }
    let numerator = (total_tokens as i128) * (price_micros_per_million as i128);
    ((numerator + 999_999) / 1_000_000) as i64
}

pub fn apply_routing_fee_micros(upstream_micros: i64, fee_bps: u16) -> i64 {
    if upstream_micros <= 0 {
        return 0;
    }
    let fee = (((upstream_micros as i128) * (fee_bps as i128)) + 9_999) / 10_000;
    upstream_micros.saturating_add(fee as i64)
}

pub fn reserve_credit(
    db: &Database,
    reservation_id: &str,
    api_key_id: &str,
    max_micros: i64,
    now_ts: i64,
) -> Result<CreditReservationRow, GatewayError> {
    if max_micros < 0 {
        return Err(GatewayError::InvalidRequest(
            "reservation amount cannot be negative".to_string(),
        ));
    }

    let conn = db.connection();
    let tx = ImmediateTx::begin(conn)?;

    let updated = conn.execute(
        "UPDATE api_keys
         SET balance_micros = balance_micros - ?1
         WHERE id = ?2 AND balance_micros >= ?1",
        params![max_micros, api_key_id],
    )?;

    if updated == 0 {
        let existing_balance: Option<i64> = conn
            .query_row(
                "SELECT balance_micros FROM api_keys WHERE id = ?1",
                params![api_key_id],
                |r| r.get(0),
            )
            .optional()?;

        return match existing_balance {
            Some(available_micros) => Err(GatewayError::InsufficientCredit {
                available_micros,
                requested_micros: max_micros,
            }),
            None => Err(GatewayError::Unauthorized(format!(
                "unknown API key id: {api_key_id}"
            ))),
        };
    }

    let row = CreditReservationRow {
        id: reservation_id.to_string(),
        api_key_id: api_key_id.to_string(),
        reserved_micros: max_micros,
        charged_micros: None,
        status: ReservationStatus::Held,
        created_at: now_ts,
        settled_at: None,
    };

    conn.execute(
        "INSERT INTO credit_reservations (
            id, api_key_id, reserved_micros, charged_micros, status, created_at, settled_at
         ) VALUES (?1, ?2, ?3, NULL, ?4, ?5, NULL)",
        params![
            row.id,
            row.api_key_id,
            row.reserved_micros,
            row.status.as_str(),
            row.created_at,
        ],
    )?;

    tx.commit()?;
    Ok(row)
}

fn credit_wallet_in_tx(
    conn: &rusqlite::Connection,
    wallet: &str,
    role: &str,
    delta_micros: i64,
    now_ts: i64,
) -> Result<(), rusqlite::Error> {
    let trimmed = wallet.trim();
    if trimmed.is_empty() || delta_micros <= 0 {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO wallet_earnings (wallet, role, earned_micros, settled_requests, updated_at)
         VALUES (?1, ?2, ?3, 1, ?4)
         ON CONFLICT(wallet, role) DO UPDATE SET
             earned_micros = wallet_earnings.earned_micros + excluded.earned_micros,
             settled_requests = wallet_earnings.settled_requests + 1,
             updated_at = excluded.updated_at",
        params![trimmed, role, delta_micros, now_ts],
    )?;
    Ok(())
}

pub fn settle_reservation(
    db: &Database,
    reservation_id: &str,
    actual_upstream_micros: i64,
    fee_bps: u16,
    now_ts: i64,
) -> Result<SettlementOutcome, GatewayError> {
    settle_reservation_for_provider(
        db,
        reservation_id,
        actual_upstream_micros,
        fee_bps,
        None,
        None,
        now_ts,
    )
}

pub fn settle_reservation_for_provider(
    db: &Database,
    reservation_id: &str,
    actual_upstream_micros: i64,
    fee_bps: u16,
    provider_id: Option<&str>,
    treasury_wallet: Option<&str>,
    now_ts: i64,
) -> Result<SettlementOutcome, GatewayError> {
    if actual_upstream_micros < 0 {
        return Err(GatewayError::InvalidRequest(
            "actual upstream micros cannot be negative".to_string(),
        ));
    }

    let conn = db.connection();
    let tx = ImmediateTx::begin(conn)?;

    let existing: Option<(String, i64, String)> = conn
        .query_row(
            "SELECT api_key_id, reserved_micros, status
             FROM credit_reservations
             WHERE id = ?1",
            params![reservation_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    let (api_key_id, reserved_micros, status_str) =
        existing.ok_or_else(|| GatewayError::ReservationNotFound(reservation_id.to_string()))?;

    if status_str != ReservationStatus::Held.as_str() {
        return Err(GatewayError::AlreadySettled(reservation_id.to_string()));
    }

    let (
        charged_micros,
        refunded_micros,
        final_status,
        points_awarded,
        provider_payout_micros,
        creator_royalty_micros,
        protocol_fee_micros,
    ) = if actual_upstream_micros == 0 {
        (0, reserved_micros, ReservationStatus::Refunded, 0, 0, 0, 0)
    } else {
        let gross = apply_routing_fee_micros(actual_upstream_micros, fee_bps);
        let charged = gross.min(reserved_micros);
        let refunded = reserved_micros - charged;
        let points = if charged > 0 {
            (charged / 10_000).max(1)
        } else {
            0
        };

        let effective_upstream = actual_upstream_micros.min(charged);
        let proto_fee = (charged - effective_upstream).max(0);

        let (payout_wallet, creator_wallet): (Option<String>, Option<String>) =
            if let Some(pid) = provider_id {
                conn.query_row(
                    "SELECT payout_wallet, model_creator_wallet FROM providers WHERE id = ?1",
                    params![pid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .unwrap_or((None, None))
            } else {
                (None, None)
            };

        let has_creator = creator_wallet
            .as_deref()
            .map(|w| !w.trim().is_empty())
            .unwrap_or(false);

        let creator_cut = if has_creator && effective_upstream > 0 {
            (((effective_upstream as i128) * (MODEL_CREATOR_ROYALTY_BPS as i128)) / 10_000) as i64
        } else {
            0
        };
        let provider_cut = effective_upstream - creator_cut;

        if let Some(ref pw) = payout_wallet {
            credit_wallet_in_tx(conn, pw, "gpu_provider", provider_cut, now_ts)?;
        }
        if let Some(ref cw) = creator_wallet {
            credit_wallet_in_tx(conn, cw, "model_creator", creator_cut, now_ts)?;
        }
        if let Some(tw) = treasury_wallet {
            credit_wallet_in_tx(conn, tw, "protocol_treasury", proto_fee, now_ts)?;
        }

        (
            charged,
            refunded,
            ReservationStatus::Settled,
            points,
            provider_cut,
            creator_cut,
            proto_fee,
        )
    };

    if refunded_micros > 0 {
        conn.execute(
            "UPDATE api_keys
             SET balance_micros = balance_micros + ?1
             WHERE id = ?2",
            params![refunded_micros, api_key_id],
        )?;
    }

    conn.execute(
        "UPDATE credit_reservations
         SET charged_micros = ?1, status = ?2, settled_at = ?3
         WHERE id = ?4",
        params![
            charged_micros,
            final_status.as_str(),
            now_ts,
            reservation_id,
        ],
    )?;

    if points_awarded > 0 {
        let owner_wallet: String = conn
            .query_row(
                "SELECT owner_wallet FROM api_keys WHERE id = ?1",
                params![api_key_id],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| api_key_id.clone());

        conn.execute(
            "INSERT INTO points_ledger (id, wallet_or_key_id, reason, points, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                format!("pts_{reservation_id}"),
                owner_wallet,
                PointsReason::InferenceSpend.as_str(),
                points_awarded,
                now_ts,
            ],
        )?;
    }

    tx.commit()?;

    Ok(SettlementOutcome {
        reservation_id: reservation_id.to_string(),
        charged_micros,
        refunded_micros,
        points_awarded,
        provider_payout_micros,
        creator_royalty_micros,
        protocol_fee_micros,
    })
}
