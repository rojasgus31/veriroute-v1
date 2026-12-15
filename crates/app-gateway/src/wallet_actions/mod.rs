//! Wallet actions: intent extraction (Task 1), transaction building (Task 2),
//! RPC reads/simulation (Task 3), and action preparation/tokens/limits (Task 4).
//!
//! Pure validation happens in `intent`. `prepare` turns a validated intent into
//! an unsigned transaction preview that the user's wallet signs. `token` mints
//! and opens stateless HMAC action tokens. `limits` enforces airdrop rate caps.

pub mod intent;
pub mod limits;
pub mod prepare;
pub mod token;

pub use intent::{Caps, Extracted, Intent, RejectReason, extract_intent, validate_intent};
pub use limits::{check_airdrop_limits, record_airdrop, RejectReasonLimit};
pub use prepare::{run_intent, refresh, refresh_handler, wallet_action_for_reply, Proposal, WalletAction};
pub use token::{mint_token, open_token, TokenError};
