//! Wallet actions (Phase 2): a model may propose one devnet wallet action as JSON.
//! `intent` extracts and strictly validates it; model output never becomes transaction bytes.
#![allow(dead_code)]

pub mod intent;
