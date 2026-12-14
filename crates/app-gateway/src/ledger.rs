use app_db::{CreditReservationRow, Database, PointsReason, ReservationStatus};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::GatewayError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettlementOutcome {
    pub reservation_id: String,
    pub charged_micros: i64,
    pub refunded_micros: i64,
    pub points_awarded: i64,
}

pub(crate) struct ImmediateTx<'a> {
    conn: &'a rusqlite::Connection,
    committed: bool,
}

impl<'a> ImmediateTx<'a> {
    pub(crate) fn begin(conn: &'a rusqlite::Connection) -> Result<Self, GatewayError> {
        conn.execute_batch("BEGIN IMMEDIATE")?;
        Ok(Self {
            conn,
            committed: false,
        })
    }

    pub(crate) fn commit(mut self) -> Result<(), GatewayError> {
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

/// Share of the provider price paid to the model creator when the provider lists one.
// shortcut: one global rate, move to a per-listing field when creators set their own terms.
pub const CREATOR_ROYALTY_BPS: i64 = 500;

/// How one settled charge divides. The three parts always add up to the charge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevenueSplit {
    pub provider_micros: i64,
    pub creator_micros: i64,
    pub protocol_micros: i64,
}

/// The provider and creator are paid from the upstream price; the protocol keeps the
/// routing fee plus any rounding, and absorbs a charge capped by the reservation.
pub fn split_charge(charged_micros: i64, upstream_micros: i64, has_creator: bool) -> RevenueSplit {
    let charged = charged_micros.max(0);
    let upstream_part = upstream_micros.clamp(0, charged);
    let creator = if has_creator {
        ((upstream_part as i128 * CREATOR_ROYALTY_BPS as i128) / 10_000) as i64
    } else {
        0
    };
    RevenueSplit {
        provider_micros: upstream_part - creator,
        creator_micros: creator,
        protocol_micros: charged - upstream_part,
    }
}

pub fn settle_reservation(
    db: &Database,
    reservation_id: &str,
    actual_upstream_micros: i64,
    fee_bps: u16,
    now_ts: i64,
) -> Result<SettlementOutcome, GatewayError> {
    settle_with_split(db, reservation_id, None, actual_upstream_micros, fee_bps, now_ts)
}

/// Settles like [`settle_reservation`] and, in the same transaction, records who earned the charge.
pub fn settle_with_split(
    db: &Database,
    reservation_id: &str,
    provider_id: Option<&str>,
    actual_upstream_micros: i64,
    fee_bps: u16,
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

    let (charged_micros, refunded_micros, final_status, points_awarded) =
        if actual_upstream_micros == 0 {
            (0, reserved_micros, ReservationStatus::Refunded, 0)
        } else {
            let gross = apply_routing_fee_micros(actual_upstream_micros, fee_bps);
            let charged = gross.min(reserved_micros);
            let refunded = reserved_micros - charged;
            let points = if charged > 0 {
                (charged / 10_000).max(1)
            } else {
                0
            };
            (charged, refunded, ReservationStatus::Settled, points)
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

    if let (Some(provider_id), true) = (provider_id, charged_micros > 0) {
        let (provider_wallet, creator_wallet): (Option<String>, Option<String>) = conn.query_row(
            "SELECT payout_wallet, model_creator_wallet FROM providers WHERE id = ?1",
            params![provider_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let split = split_charge(charged_micros, actual_upstream_micros, creator_wallet.is_some());
        conn.execute(
            "INSERT INTO revenue_splits (
                reservation_id, provider_id, provider_wallet, provider_micros,
                creator_wallet, creator_micros, protocol_micros, charged_micros, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                reservation_id, provider_id, provider_wallet, split.provider_micros,
                creator_wallet, split.creator_micros, split.protocol_micros,
                charged_micros, now_ts,
            ],
        )?;
    }

    tx.commit()?;

    Ok(SettlementOutcome {
        reservation_id: reservation_id.to_string(),
        charged_micros,
        refunded_micros,
        points_awarded,
    })
}

#[cfg(test)]
mod split_tests {
    use super::*;

    #[test]
    fn split_always_adds_up_to_the_charge() {
        for charged in [0, 1, 7, 999, 103_000, 1_000_003] {
            for upstream in [0, 1, 5, 100_000, 2_000_000] {
                for creator in [false, true] {
                    let s = split_charge(charged, upstream, creator);
                    assert_eq!(s.provider_micros + s.creator_micros + s.protocol_micros, charged);
                    assert!(s.provider_micros >= 0 && s.creator_micros >= 0 && s.protocol_micros >= 0);
                }
            }
        }
    }

    #[test]
    fn creator_royalty_comes_out_of_the_provider_price() {
        let s = split_charge(103_000, 100_000, true);
        assert_eq!(s, RevenueSplit { provider_micros: 95_000, creator_micros: 5_000, protocol_micros: 3_000 });
        assert_eq!(split_charge(103_000, 100_000, false).creator_micros, 0);
    }
}
