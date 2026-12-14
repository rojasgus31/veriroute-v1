use std::path::Path;

use app_config::ConfigError;
use rusqlite::{params, Connection, ErrorCode};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("replay detected for already-processed Solana signature: {0}")]
    ReplaySignature(String),

    #[error("config error: {0}")]
    Config(#[from] ConfigError),
}

impl DbError {
    pub fn is_replay(&self) -> bool {
        matches!(self, Self::ReplaySignature(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderRow {
    pub id: String,
    pub name: String,
    pub endpoint_url: String,
    pub payout_wallet: Option<String>,
    pub model_creator_wallet: Option<String>,
    pub trust_score: i64,
    pub canary_breached: bool,
    pub is_seeded: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderModelRow {
    pub id: String,
    pub provider_id: String,
    pub model_slug: String,
    pub upstream_model_id: String,
    pub price_micros_per_million: i64,
    pub avg_latency_ms: i64,
    pub supports_zero_retention: bool,
    pub is_free_demo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EvidenceKind {
    ProbePass,
    ProbeFail,
    RequestOk,
    RequestError,
    Breach,
}

impl EvidenceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProbePass => "probe_pass",
            Self::ProbeFail => "probe_fail",
            Self::RequestOk => "request_ok",
            Self::RequestError => "request_error",
            Self::Breach => "breach",
        }
    }

    pub fn from_db(s: &str) -> Option<Self> {
        Some(match s {
            "probe_pass" => Self::ProbePass,
            "probe_fail" => Self::ProbeFail,
            "request_ok" => Self::RequestOk,
            "request_error" => Self::RequestError,
            "breach" => Self::Breach,
            _ => return None,
        })
    }
}

/// One immutable observation about a provider. Reputation is computed only from these.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceRow {
    pub id: String,
    pub provider_id: String,
    pub model_slug: String,
    pub kind: EvidenceKind,
    pub tier: i64,
    pub latency_ms: i64,
    pub evidence_hash: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiKeyRow {
    pub id: String,
    pub key_hash: String,
    pub owner_wallet: String,
    pub balance_micros: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReservationStatus {
    Held,
    Settled,
    Refunded,
}

impl ReservationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Held => "held",
            Self::Settled => "settled",
            Self::Refunded => "refunded",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditReservationRow {
    pub id: String,
    pub api_key_id: String,
    pub reserved_micros: i64,
    pub charged_micros: Option<i64>,
    pub status: ReservationStatus,
    pub created_at: i64,
    pub settled_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignaturePurpose {
    CreditBurn,
    X402Payment,
    UsdcTopup,
}

impl SignaturePurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CreditBurn => "credit_burn",
            Self::X402Payment => "x402_payment",
            Self::UsdcTopup => "usdc_topup",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessedSignatureRow {
    pub tx_signature: String,
    pub purpose: SignaturePurpose,
    pub wallet: String,
    pub amount_micros: i64,
    pub processed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanaryRunRow {
    pub id: String,
    pub provider_id: String,
    pub model_slug: String,
    pub canary_token: String,
    pub fingerprint_passed: bool,
    pub canary_triggered: bool,
    pub attestation_signature: Option<String>,
    pub latency_ms: i64,
    pub triggered_ip: Option<String>,
    pub triggered_user_agent: Option<String>,
    pub created_at: i64,
    pub triggered_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointsReason {
    InferenceSpend,
    ProviderUptime,
    CanaryAudit,
}

impl PointsReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InferenceSpend => "inference_spend",
            Self::ProviderUptime => "provider_uptime",
            Self::CanaryAudit => "canary_audit",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointsLedgerRow {
    pub id: String,
    pub wallet_or_key_id: String,
    pub reason: PointsReason,
    pub points: i64,
    pub created_at: i64,
}

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, DbError> {
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.configure_and_migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.configure_and_migrate()?;
        Ok(db)
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    fn configure_and_migrate(&self) -> Result<(), DbError> {
        self.conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA busy_timeout = 5000;

             CREATE TABLE IF NOT EXISTS providers (
                 id TEXT PRIMARY KEY NOT NULL,
                 name TEXT NOT NULL,
                 endpoint_url TEXT NOT NULL,
                 payout_wallet TEXT,
                 model_creator_wallet TEXT,
                 trust_score INTEGER NOT NULL DEFAULT 100,
                 canary_breached INTEGER NOT NULL DEFAULT 0,
                 is_seeded INTEGER NOT NULL DEFAULT 0,
                 created_at INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS provider_models (
                 id TEXT PRIMARY KEY NOT NULL,
                 provider_id TEXT NOT NULL REFERENCES providers(id),
                 model_slug TEXT NOT NULL,
                 upstream_model_id TEXT NOT NULL,
                 price_micros_per_million INTEGER NOT NULL,
                 avg_latency_ms INTEGER NOT NULL DEFAULT 250,
                 supports_zero_retention INTEGER NOT NULL DEFAULT 1,
                 is_free_demo INTEGER NOT NULL DEFAULT 0
             );

             CREATE TABLE IF NOT EXISTS api_keys (
                 id TEXT PRIMARY KEY NOT NULL,
                 key_hash TEXT NOT NULL UNIQUE,
                 owner_wallet TEXT NOT NULL,
                 balance_micros INTEGER NOT NULL DEFAULT 0,
                 created_at INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS credit_reservations (
                 id TEXT PRIMARY KEY NOT NULL,
                 api_key_id TEXT NOT NULL REFERENCES api_keys(id),
                 reserved_micros INTEGER NOT NULL,
                 charged_micros INTEGER,
                 status TEXT NOT NULL,
                 created_at INTEGER NOT NULL,
                 settled_at INTEGER
             );

             CREATE TABLE IF NOT EXISTS processed_signatures (
                 tx_signature TEXT PRIMARY KEY NOT NULL,
                 purpose TEXT NOT NULL,
                 wallet TEXT NOT NULL,
                 amount_micros INTEGER NOT NULL,
                 processed_at INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS canary_runs (
                 id TEXT PRIMARY KEY NOT NULL,
                 provider_id TEXT NOT NULL REFERENCES providers(id),
                 model_slug TEXT NOT NULL,
                 canary_token TEXT NOT NULL UNIQUE,
                 fingerprint_passed INTEGER NOT NULL,
                 canary_triggered INTEGER NOT NULL DEFAULT 0,
                 attestation_signature TEXT,
                 latency_ms INTEGER NOT NULL,
                 triggered_ip TEXT,
                 triggered_user_agent TEXT,
                 created_at INTEGER NOT NULL,
                 triggered_at INTEGER
             );

             CREATE TABLE IF NOT EXISTS revenue_splits (
                 reservation_id TEXT PRIMARY KEY NOT NULL REFERENCES credit_reservations(id),
                 provider_id TEXT NOT NULL REFERENCES providers(id),
                 provider_wallet TEXT,
                 provider_micros INTEGER NOT NULL,
                 creator_wallet TEXT,
                 creator_micros INTEGER NOT NULL,
                 protocol_micros INTEGER NOT NULL,
                 charged_micros INTEGER NOT NULL,
                 created_at INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS evidence_events (
                 id TEXT PRIMARY KEY NOT NULL,
                 provider_id TEXT NOT NULL REFERENCES providers(id),
                 model_slug TEXT NOT NULL,
                 kind TEXT NOT NULL,
                 tier INTEGER NOT NULL,
                 latency_ms INTEGER NOT NULL,
                 evidence_hash TEXT,
                 created_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_evidence_provider_time
                 ON evidence_events (provider_id, created_at);

             CREATE TABLE IF NOT EXISTS points_ledger (
                 id TEXT PRIMARY KEY NOT NULL,
                 wallet_or_key_id TEXT NOT NULL,
                 reason TEXT NOT NULL,
                 points INTEGER NOT NULL,
                 created_at INTEGER NOT NULL
             );",
        )?;
        Ok(())
    }

    pub fn insert_provider(&self, row: &ProviderRow) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO providers (
                id, name, endpoint_url, payout_wallet, model_creator_wallet,
                trust_score, canary_breached, is_seeded, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                row.id,
                row.name,
                row.endpoint_url,
                row.payout_wallet,
                row.model_creator_wallet,
                row.trust_score,
                i64::from(row.canary_breached),
                i64::from(row.is_seeded),
                row.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn insert_provider_model(&self, row: &ProviderModelRow) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO provider_models (
                id, provider_id, model_slug, upstream_model_id,
                price_micros_per_million, avg_latency_ms, supports_zero_retention, is_free_demo
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                row.id,
                row.provider_id,
                row.model_slug,
                row.upstream_model_id,
                row.price_micros_per_million,
                row.avg_latency_ms,
                i64::from(row.supports_zero_retention),
                i64::from(row.is_free_demo),
            ],
        )?;
        Ok(())
    }

    pub fn insert_api_key(&self, row: &ApiKeyRow) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO api_keys (id, key_hash, owner_wallet, balance_micros, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                row.id,
                row.key_hash,
                row.owner_wallet,
                row.balance_micros,
                row.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_api_key_balance_micros(&self, api_key_id: &str) -> Result<i64, DbError> {
        let balance = self.conn.query_row(
            "SELECT balance_micros FROM api_keys WHERE id = ?1",
            params![api_key_id],
            |r| r.get(0),
        )?;
        Ok(balance)
    }

    pub fn record_processed_signature(&self, row: &ProcessedSignatureRow) -> Result<(), DbError> {
        let res = self.conn.execute(
            "INSERT INTO processed_signatures (
                tx_signature, purpose, wallet, amount_micros, processed_at
             ) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                row.tx_signature,
                row.purpose.as_str(),
                row.wallet,
                row.amount_micros,
                row.processed_at,
            ],
        );

        match res {
            Ok(_) => Ok(()),
            Err(rusqlite::Error::SqliteFailure(err, _))
                if err.code == ErrorCode::ConstraintViolation =>
            {
                Err(DbError::ReplaySignature(row.tx_signature.clone()))
            }
            Err(other) => Err(DbError::Sqlite(other)),
        }
    }

    pub fn insert_evidence(&self, row: &EvidenceRow) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO evidence_events (
                id, provider_id, model_slug, kind, tier, latency_ms, evidence_hash, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                row.id, row.provider_id, row.model_slug, row.kind.as_str(),
                row.tier, row.latency_ms, row.evidence_hash, row.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_evidence(&self, provider_id: &str) -> Result<Vec<EvidenceRow>, DbError> {
        self.list_evidence_since(provider_id, i64::MIN)
    }

    /// Events at or after `since`, plus every breach however old.
    pub fn list_evidence_since(&self, provider_id: &str, since: i64) -> Result<Vec<EvidenceRow>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, provider_id, model_slug, kind, tier, latency_ms, evidence_hash, created_at
             FROM evidence_events
             WHERE provider_id = ?1 AND (created_at >= ?2 OR kind = 'breach')
             ORDER BY created_at, rowid",
        )?;
        let rows = stmt.query_map(params![provider_id, since], |r| {
            let kind: String = r.get(3)?;
            Ok(EvidenceRow {
                id: r.get(0)?,
                provider_id: r.get(1)?,
                model_slug: r.get(2)?,
                kind: EvidenceKind::from_db(&kind).ok_or(rusqlite::Error::InvalidQuery)?,
                tier: r.get(4)?,
                latency_ms: r.get(5)?,
                evidence_hash: r.get(6)?,
                created_at: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn insert_canary_run(&self, row: &CanaryRunRow) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO canary_runs (
                id, provider_id, model_slug, canary_token, fingerprint_passed,
                canary_triggered, attestation_signature, latency_ms,
                triggered_ip, triggered_user_agent, created_at, triggered_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                row.id,
                row.provider_id,
                row.model_slug,
                row.canary_token,
                i64::from(row.fingerprint_passed),
                i64::from(row.canary_triggered),
                row.attestation_signature,
                row.latency_ms,
                row.triggered_ip,
                row.triggered_user_agent,
                row.created_at,
                row.triggered_at,
            ],
        )?;
        Ok(())
    }

    pub fn insert_points_entry(&self, row: &PointsLedgerRow) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO points_ledger (id, wallet_or_key_id, reason, points, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                row.id,
                row.wallet_or_key_id,
                row.reason.as_str(),
                row.points,
                row.created_at,
            ],
        )?;
        Ok(())
    }
}
