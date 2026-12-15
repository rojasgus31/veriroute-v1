//! Action preparation: turns a validated intent into an unsigned transaction preview
//! that the user's wallet signs, or a read-only result rendered by SunRoute.

use super::limits::RejectReasonLimit;
use super::token::mint_token;
use super::{Caps, Intent, RejectReason};
use app_solana::{
    build_create_token_account_wire_tx, build_sol_transfer_wire_tx, build_usdc_transfer_wire_tx,
};
use serde::Deserialize;
use std::sync::Arc;

use crate::AppState;
use std::future::Future;
use std::time::Duration;

/// Outcome of running an intent: a read-only result, a signed-pending proposal, a blocked
/// action, or a rejected action.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WalletAction {
    Read {
        title: String,
        rows: Vec<(String, String)>,
    },
    Proposal(Proposal),
    Blocked {
        reason: String,
    },
    Rejected {
        reason: String,
    },
}

/// A proposal the user can approve and sign.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Proposal {
    /// Stateless HMAC action token the client returns to approve.
    pub token: String,
    /// Absolute Unix seconds when the token expires.
    pub expires_at: i64,
    /// Plain-language summary built from the validated intent only.
    pub summary: String,
    /// `transfer_sol`, `transfer_spl` or `create_token_account`.
    pub kind: String,
    /// Recipient address (full), None for reads and create_token_account.
    pub to: Option<String>,
    /// Human-readable amount, e.g. `"0.01 SOL"` or `"1.000000 USDC"`.
    pub amount_display: String,
    /// Fee payer is always the connected wallet.
    pub fee_payer: String,
    /// Extra rent lamports when a token account must be created.
    pub extra_rent_lamports: u64,
    /// Change in the payer's lamports (pre → post simulation).
    pub payer_lamports_change: Option<i64>,
    /// Simulation logs (rendered by SunRoute, never shown raw to the model).
    pub simulation_logs: Vec<String>,
    /// Unsigned wire transaction, base64.
    pub transaction_base64: String,
    /// The transaction message, base58.
    pub message_base58: String,
    /// `solana:devnet`.
    pub caip2_chain: String,
}

pub async fn run_intent(
    state: &crate::AppState,
    intent: Intent,
    wallet: &str,
    ip: Option<&str>,
    now: i64,
) -> WalletAction {
    if state.brand().solana_cluster.as_str() != "devnet" {
        return WalletAction::Rejected {
            reason: "Wallet actions are only available on devnet.".to_string(),
        };
    }

    let _permit = match state.wallet_action_slots.try_acquire() {
        Ok(p) => p,
        Err(_) => {
            return WalletAction::Blocked {
                reason: "Too many concurrent actions. Try again shortly.".to_string(),
            }
        }
    };

    match intent {
        Intent::GetBalance => run_get_balance(state, wallet).await,
        Intent::GetTokenBalances => run_get_token_balances(state, wallet).await,
        Intent::GetRecentTransactions { limit } => {
            run_get_recent_signatures(state, wallet, limit).await
        }
        Intent::TransferSol { to, lamports } => {
            run_transfer_sol(state, wallet, &to, lamports, now).await
        }
        Intent::TransferSpl { to, micros } => {
            run_transfer_spl(state, wallet, &to, micros, now).await
        }
        Intent::CreateTokenAccount => run_create_token_account(state, wallet, now).await,
        Intent::RequestAirdrop { lamports } => {
            run_request_airdrop(state, wallet, ip, lamports, now).await
        }
    }
}

async fn rpc10<T>(fut: impl Future<Output = Result<T, app_solana::SolanaError>>) -> Result<T, ()> {
    match tokio::time::timeout(Duration::from_secs(10), fut).await {
        Ok(Ok(v)) => Ok(v),
        _ => Err(()),
    }
}

async fn simulate(
    state: &crate::AppState,
    transaction_base64: &str,
    watch: &[String],
) -> Result<app_solana::SimulationOutcome, WalletAction> {
    let fut = state
        .solana_verifier()
        .simulate_transaction(transaction_base64, watch);
    match tokio::time::timeout(Duration::from_secs(10), fut).await {
        Ok(Ok(sim)) => {
            if sim.ok {
                Ok(sim)
            } else {
                Err(WalletAction::Blocked {
                    reason: sim
                        .error
                        .unwrap_or_else(|| "Simulation failed.".to_string())
                        .chars()
                        .take(200)
                        .collect(),
                })
            }
        }
        Ok(Err(e)) => Err(WalletAction::Blocked {
            reason: e.to_string().chars().take(200).collect(),
        }),
        Err(_) => Err(WalletAction::Blocked {
            reason: "Could not reach devnet to simulate. Try again shortly.".to_string(),
        }),
    }
}

fn blocked(reason: &str) -> WalletAction {
    WalletAction::Blocked {
        reason: reason.to_string(),
    }
}

async fn run_get_balance(state: &crate::AppState, wallet: &str) -> WalletAction {
    match rpc10(state.solana_verifier().get_balance_lamports(wallet)).await {
        Ok(lamports) => WalletAction::Read {
            title: "Devnet balance".to_string(),
            rows: vec![(
                "Balance".to_string(),
                format!("{} SOL", lamports_to_string(lamports, 9)),
            )],
        },
        Err(_) => blocked("Could not reach devnet to read the balance. Try again shortly."),
    }
}

async fn run_get_token_balances(state: &crate::AppState, wallet: &str) -> WalletAction {
    match rpc10(state.solana_verifier().get_token_balances(wallet)).await {
        Ok(bals) => {
            let rows: Vec<(String, String)> = bals
                .into_iter()
                .map(|b| (b.mint, lamports_to_string(b.raw_amount, b.decimals as u32)))
                .collect();
            WalletAction::Read {
                title: "Devnet token balances".to_string(),
                rows,
            }
        }
        Err(_) => WalletAction::Blocked {
            reason: "Could not reach devnet to read token balances. Try again shortly.".to_string(),
        },
    }
}

async fn run_get_recent_signatures(
    state: &crate::AppState,
    wallet: &str,
    limit: u8,
) -> WalletAction {
    match rpc10(state.solana_verifier().get_recent_signatures(wallet, limit)).await {
        Ok(sigs) => {
            let rows: Vec<(String, String)> = sigs
                .into_iter()
                .map(|s| {
                    let kind = if s.failed { "failed" } else { "ok" };
                    let time = s
                        .block_time
                        .map(|t| t.to_string())
                        .unwrap_or_else(|| "pending".to_string());
                    (s.signature, format!("{kind} slot {} {}", s.slot, time))
                })
                .collect();
            WalletAction::Read {
                title: "Recent transactions".to_string(),
                rows,
            }
        }
        Err(_) => blocked("Could not reach devnet to read transactions. Try again shortly."),
    }
}

async fn run_transfer_sol(
    state: &crate::AppState,
    wallet: &str,
    to: &str,
    lamports: u64,
    now: i64,
) -> WalletAction {
    let caps = Caps::from_env();
    if lamports > caps.max_lamports {
        return WalletAction::Rejected {
            reason: RejectReason::OverCap.message().to_string(),
        };
    }
    let Ok(blockhash) = rpc10(state.solana_verifier().fetch_latest_blockhash()).await else {
        return blocked("Could not reach devnet. Try again shortly.");
    };
    let Ok(prepared) = build_sol_transfer_wire_tx(wallet, to, lamports, &blockhash) else {
        return blocked("Could not build the transaction.");
    };
    let Ok(pre_balance) = rpc10(state.solana_verifier().get_balance_lamports(wallet)).await else {
        return blocked("Could not reach devnet. Try again shortly.");
    };
    let watch = vec![wallet.to_string(), to.to_string()];
    let sim = match simulate(state, &prepared.transaction_base64, &watch).await {
        Ok(s) => s,
        Err(a) => return a,
    };
    let payer_change = sim
        .post_accounts
        .first()
        .and_then(|a| a.as_ref())
        .map(|a| a.lamports as i64 - pre_balance as i64);
    let token = mint_token(
        state.authority_signer(),
        &Intent::TransferSol {
            to: to.to_string(),
            lamports,
        },
        wallet,
        now + 300,
    );
    WalletAction::Proposal(Proposal {
        token,
        expires_at: now + 300,
        summary: format!("Send {} SOL to {to}", lamports_to_string(lamports, 9)),
        kind: "transfer_sol".to_string(),
        to: Some(to.to_string()),
        amount_display: format!("{} SOL", lamports_to_string(lamports, 9)),
        fee_payer: wallet.to_string(),
        extra_rent_lamports: 0,
        payer_lamports_change: payer_change,
        simulation_logs: sim.logs,
        transaction_base64: prepared.transaction_base64,
        message_base58: prepared.message_base58,
        caip2_chain: "solana:devnet".to_string(),
    })
}

async fn run_transfer_spl(
    state: &crate::AppState,
    wallet: &str,
    to: &str,
    micros: u64,
    now: i64,
) -> WalletAction {
    let caps = Caps::from_env();
    if micros > caps.max_usdc_micros {
        return WalletAction::Rejected {
            reason: RejectReason::OverCap.message().to_string(),
        };
    }
    let Ok(blockhash) = rpc10(state.solana_verifier().fetch_latest_blockhash()).await else {
        return blocked("Could not reach devnet. Try again shortly.");
    };
    let Ok(prepared) =
        build_usdc_transfer_wire_tx(wallet, to, app_solana::DEVNET_USDC_MINT, micros, &blockhash)
    else {
        return blocked("Could not build the transaction.");
    };
    let Ok(pre_balance) = rpc10(state.solana_verifier().get_balance_lamports(wallet)).await else {
        return blocked("Could not reach devnet. Try again shortly.");
    };
    let payer_ata = app_solana::derive_associated_token_address(
        wallet,
        app_solana::DEVNET_USDC_MINT,
        app_solana::SPL_TOKEN_PROGRAM_ID,
    )
    .map(|(a, _)| a)
    .unwrap_or_default();
    let recipient_ata = app_solana::derive_associated_token_address(
        to,
        app_solana::DEVNET_USDC_MINT,
        app_solana::SPL_TOKEN_PROGRAM_ID,
    )
    .map(|(a, _)| a)
    .unwrap_or_default();
    let recipient_exists = rpc10(state.solana_verifier().account_exists(&recipient_ata))
        .await
        .unwrap_or(false);
    let watch = vec![wallet.to_string(), payer_ata, recipient_ata];
    let sim = match simulate(state, &prepared.transaction_base64, &watch).await {
        Ok(s) => s,
        Err(a) => return a,
    };
    let extra_rent = if recipient_exists {
        0
    } else {
        app_solana::TOKEN_ACCOUNT_RENT_LAMPORTS
    };
    let payer_change = sim
        .post_accounts
        .first()
        .and_then(|a| a.as_ref())
        .map(|a| a.lamports as i64 - pre_balance as i64);
    let token = mint_token(
        state.authority_signer(),
        &Intent::TransferSpl {
            to: to.to_string(),
            micros,
        },
        wallet,
        now + 300,
    );
    WalletAction::Proposal(Proposal {
        token,
        expires_at: now + 300,
        summary: format!("Send {} USDC to {to}", micros_to_string(micros, 6)),
        kind: "transfer_spl".to_string(),
        to: Some(to.to_string()),
        amount_display: format!("{}.{:06} USDC", micros / 1_000_000, micros % 1_000_000),
        fee_payer: wallet.to_string(),
        extra_rent_lamports: extra_rent,
        payer_lamports_change: payer_change,
        simulation_logs: sim.logs,
        transaction_base64: prepared.transaction_base64,
        message_base58: prepared.message_base58,
        caip2_chain: "solana:devnet".to_string(),
    })
}

async fn run_create_token_account(state: &crate::AppState, wallet: &str, now: i64) -> WalletAction {
    let owner_ata = app_solana::derive_associated_token_address(
        wallet,
        app_solana::DEVNET_USDC_MINT,
        app_solana::SPL_TOKEN_PROGRAM_ID,
    )
    .map(|(a, _)| a)
    .unwrap_or_default();
    if rpc10(state.solana_verifier().account_exists(&owner_ata))
        .await
        .unwrap_or(false)
    {
        return blocked("You already have a USDC token account.");
    }
    let Ok(blockhash) = rpc10(state.solana_verifier().fetch_latest_blockhash()).await else {
        return blocked("Could not reach devnet. Try again shortly.");
    };
    let Ok(prepared) =
        build_create_token_account_wire_tx(wallet, app_solana::DEVNET_USDC_MINT, &blockhash)
    else {
        return blocked("Could not build the transaction.");
    };
    let Ok(pre_balance) = rpc10(state.solana_verifier().get_balance_lamports(wallet)).await else {
        return blocked("Could not reach devnet. Try again shortly.");
    };
    let watch = vec![wallet.to_string()];
    let sim = match simulate(state, &prepared.transaction_base64, &watch).await {
        Ok(s) => s,
        Err(a) => return a,
    };
    let payer_change = sim
        .post_accounts
        .first()
        .and_then(|a| a.as_ref())
        .map(|a| a.lamports as i64 - pre_balance as i64);
    let token = mint_token(
        state.authority_signer(),
        &Intent::CreateTokenAccount,
        wallet,
        now + 300,
    );
    WalletAction::Proposal(Proposal {
        token,
        expires_at: now + 300,
        summary: "Create a USDC token account".to_string(),
        kind: "create_token_account".to_string(),
        to: None,
        amount_display: "0 USDC".to_string(),
        fee_payer: wallet.to_string(),
        extra_rent_lamports: app_solana::TOKEN_ACCOUNT_RENT_LAMPORTS,
        payer_lamports_change: payer_change,
        simulation_logs: sim.logs,
        transaction_base64: prepared.transaction_base64,
        message_base58: prepared.message_base58,
        caip2_chain: "solana:devnet".to_string(),
    })
}

async fn run_request_airdrop(
    state: &crate::AppState,
    wallet: &str,
    ip: Option<&str>,
    lamports: u64,
    now: i64,
) -> WalletAction {
    if lamports > Caps::from_env().max_lamports {
        return WalletAction::Rejected {
            reason: RejectReason::OverCap.message().to_string(),
        };
    }
    {
        let db_guard = state.db_mutex().lock().await;
        match super::limits::check_airdrop_limits(&db_guard, wallet, ip, now) {
            Err(RejectReasonLimit::WalletHourly) => {
                return blocked(
                    "Airdrop limit reached: one request per wallet per hour. Try again later.",
                );
            }
            Err(RejectReasonLimit::IpDaily) => {
                return blocked("Airdrop limit reached: five requests per source address per day.");
            }
            Err(RejectReasonLimit::StorageError) => {
                return blocked("Could not record the airdrop request. Try again shortly.");
            }
            Ok(()) => {}
        }
    }
    match rpc10(state.solana_verifier().request_airdrop(wallet, lamports)).await {
        Ok(sig) => {
            let db_guard = state.db_mutex().lock().await;
            let _ = super::limits::record_airdrop(&db_guard, wallet, ip, now);
            WalletAction::Read {
                title: "Devnet airdrop".to_string(),
                rows: vec![("Airdropped".to_string(), sig)],
            }
        }
        Err(_) => blocked("The devnet faucet could not be reached. Try again shortly."),
    }
}

pub async fn refresh(
    state: &crate::AppState,
    token: &str,
    wallet: &str,
    now: i64,
) -> Result<WalletAction, crate::GatewayError> {
    let intent = super::token::open_token(state.authority_signer(), token, wallet, now)
        .map_err(|e| crate::GatewayError::InvalidRequest(e.message().to_string()))?;

    // Re-validate the amount against current caps (they may have been lowered).
    let caps = Caps::from_env();
    match &intent {
        Intent::TransferSol { lamports, .. } if *lamports > caps.max_lamports => {
            return Err(crate::GatewayError::Rejected(
                "That amount is above the per-action limit.".to_string(),
            ));
        }
        Intent::TransferSpl { micros, .. } if *micros > caps.max_usdc_micros => {
            return Err(crate::GatewayError::Rejected(
                "That amount is above the per-action limit.".to_string(),
            ));
        }
        Intent::RequestAirdrop { lamports, .. } if *lamports > caps.max_lamports => {
            return Err(crate::GatewayError::Rejected(
                "That amount is above the per-action limit.".to_string(),
            ));
        }
        _ => {}
    }

    Ok(run_intent(state, intent, wallet, None, now).await)
}

#[derive(serde::Deserialize)]
pub struct RefreshRequest {
    pub token: String,
    pub wallet: String,
}

/// Axum handler for POST /v1/wallet-actions/refresh. Expiry always uses the gateway clock;
/// a client-supplied time is never trusted.
pub async fn refresh_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
    axum::Json(request): axum::Json<RefreshRequest>,
) -> Result<axum::Json<WalletAction>, crate::GatewayError> {
    let action = refresh(&state, &request.token, &request.wallet, unix_now()).await?;
    Ok(axum::Json(action))
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Extract a wallet action from a model reply, validate it against the user's prompt and wallet,
/// and run it. Returns `None` when the reply contains no actionable intent or the intent fails
/// validation — in that case the reply is treated as ordinary chat text.
pub async fn wallet_action_for_reply(
    state: &crate::AppState,
    reply_text: &str,
    prompt: &str,
    wallet: &str,
    ip: Option<&str>,
    now: i64,
) -> Option<WalletAction> {
    match crate::wallet_actions::intent::extract_intent(reply_text) {
        crate::wallet_actions::intent::Extracted::Plain => None,
        crate::wallet_actions::intent::Extracted::Rejected(reason) => {
            Some(WalletAction::Rejected {
                reason: reason.message().to_string(),
            })
        }
        crate::wallet_actions::intent::Extracted::Intent(raw) => {
            match crate::wallet_actions::intent::validate_intent(
                &raw,
                prompt,
                wallet,
                &Caps::from_env(),
            ) {
                Ok(intent) => Some(run_intent(state, intent, wallet, ip, now).await),
                Err(reason) => Some(WalletAction::Rejected {
                    reason: reason.message().to_string(),
                }),
            }
        }
    }
}

/// Format lamports as a SOL decimal string (9 decimals), stripping trailing zeros.
fn lamports_to_string(lamports: u64, decimals: u32) -> String {
    let scale = 10u64.pow(decimals);
    let whole = lamports / scale;
    let frac = lamports % scale;
    if frac == 0 {
        return whole.to_string();
    }
    let frac_str = format!("{frac:0decimals$}", decimals = decimals as usize);
    let trimmed = frac_str.trim_end_matches('0');
    format!("{whole}.{trimmed}")
}

/// Format micros as a USDC decimal string (6 decimals), stripping trailing zeros.
fn micros_to_string(micros: u64, decimals: u32) -> String {
    lamports_to_string(micros, decimals)
}
