//! Intent extraction and validation. Pure code, no I/O.
//!
//! Extraction rules: scan the reply for top-level `{...}` objects (brace matching
//! that respects JSON strings; fences and prose are just surrounding text).
//! - zero objects, or a single object without an `"action"` key -> `Plain`
//! - exactly one object with an `"action"` key -> `Intent(raw)`
//! - two or more objects with an `"action"` key -> `Rejected(AmbiguousMultipleIntents)`
//! - an intent object with an object/array value -> `Rejected(NestedAction)`;
//!   with a key other than action/to/amount/limit -> `Rejected(Malformed)`

use app_solana::decode_pubkey_32;
use serde_json::Value;

const SOL_DECIMALS: u32 = 9;
const USDC_DECIMALS: u32 = 6;
const DEFAULT_MAX_LAMPORTS: u64 = 1_000_000_000;
const DEFAULT_MAX_USDC_MICROS: u64 = 100_000_000;
const ALLOWED_KEYS: [&str; 4] = ["action", "to", "amount", "limit"];
const BASE58_ALPHABET: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    GetBalance,
    GetTokenBalances,
    GetRecentTransactions { limit: u8 },
    TransferSol { to: String, lamports: u64 },
    TransferSpl { to: String, micros: u64 },
    CreateTokenAccount,
    RequestAirdrop { lamports: u64 },
}

impl Intent {
    pub fn action_name(&self) -> &'static str {
        match self {
            Intent::GetBalance => "get_balance",
            Intent::GetTokenBalances => "get_token_balances",
            Intent::GetRecentTransactions { .. } => "get_recent_transactions",
            Intent::TransferSol { .. } => "transfer_sol",
            Intent::TransferSpl { .. } => "transfer_spl",
            Intent::CreateTokenAccount => "create_token_account",
            Intent::RequestAirdrop { .. } => "request_airdrop",
        }
    }

    pub fn to_address(&self) -> Option<&str> {
        match self {
            Intent::TransferSol { to, .. } => Some(to),
            Intent::TransferSpl { to, .. } => Some(to),
            _ => None,
        }
    }

    /// Canonical amount as a decimal string (SOL: 9 places, USDC: 6 places).
    pub fn amount_str(&self) -> Option<String> {
        match self {
            Intent::TransferSol { lamports, .. } => {
                Some(lamports_to_string(*lamports, SOL_DECIMALS))
            }
            Intent::TransferSpl { micros, .. } => Some(micros_to_string(*micros, USDC_DECIMALS)),
            Intent::RequestAirdrop { lamports, .. } => {
                Some(lamports_to_string(*lamports, SOL_DECIMALS))
            }
            _ => None,
        }
    }

    pub fn limit(&self) -> Option<u8> {
        match self {
            Intent::GetRecentTransactions { limit } => Some(*limit),
            _ => None,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caps {
    pub max_lamports: u64,
    pub max_usdc_micros: u64,
}

impl Caps {
    /// Defaults 1 SOL / 100 USDC; env values (decimal strings) may only lower them.
    pub fn from_env() -> Caps {
        Caps::from_values(
            std::env::var("WALLET_ACTION_MAX_SOL").ok().as_deref(),
            std::env::var("WALLET_ACTION_MAX_USDC").ok().as_deref(),
        )
    }

    pub fn from_values(max_sol: Option<&str>, max_usdc: Option<&str>) -> Caps {
        let lower = |value: Option<&str>, decimals: u32, default: u64| match value
            .and_then(|v| parse_amount(v, decimals))
        {
            Some(v) if v < default => v,
            _ => default,
        };
        Caps {
            max_lamports: lower(max_sol, SOL_DECIMALS, DEFAULT_MAX_LAMPORTS),
            max_usdc_micros: lower(max_usdc, USDC_DECIMALS, DEFAULT_MAX_USDC_MICROS),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Extracted {
    Plain,
    Intent(String),
    Rejected(RejectReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectReason {
    NotAllowListed,
    Malformed,
    AddressNotInUserMessage,
    BadAmount,
    OverCap,
    SelfTransfer,
    AmbiguousMultipleIntents,
    NestedAction,
}

impl RejectReason {
    pub fn message(&self) -> &'static str {
        match self {
            RejectReason::NotAllowListed => "That action is not one SunRoute can perform.",
            RejectReason::Malformed => "The proposed action was incomplete or malformed, so it was ignored.",
            RejectReason::AddressNotInUserMessage => {
                "The address in the proposed action does not appear in your message, so it was refused. Type the full address in your message."
            }
            RejectReason::BadAmount => "The amount was not a plain positive decimal number with a supported number of decimals.",
            RejectReason::OverCap => "That amount is above the per-action limit.",
            RejectReason::SelfTransfer => "You cannot send to your own connected wallet.",
            RejectReason::AmbiguousMultipleIntents => "The reply proposed more than one action. Ask for one action at a time.",
            RejectReason::NestedAction => "The proposed action contained nested or extra steps, so it was refused.",
        }
    }
}

/// Exact base units from a decimal string. Grammar `[0-9]+(\.[0-9]+)?`, no leading
/// zeros on the integer part (except a single `0`), at most `decimals` places, > 0.
pub fn parse_amount(text: &str, decimals: u32) -> Option<u64> {
    let (int_part, frac_part) = match text.split_once('.') {
        Some((i, f)) => (i, f),
        None => (text, ""),
    };
    if text.contains('.') && frac_part.is_empty() {
        return None;
    }
    if int_part.is_empty()
        || !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    if int_part.len() > 1 && int_part.starts_with('0') {
        return None;
    }
    if frac_part.len() > decimals as usize {
        return None;
    }
    let mut padded = String::from(int_part);
    padded.push_str(frac_part);
    for _ in frac_part.len()..decimals as usize {
        padded.push('0');
    }
    let value: u64 = padded.parse().ok()?; // overflow -> None
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

/// Top-level `{...}` slices of `text`; braces inside JSON strings are ignored.
fn top_level_objects(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if depth > 0 && in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '{' => {
                if depth == 0 {
                    start = i;
                }
                depth += 1;
            }
            '}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    out.push(&text[start..=i]);
                }
            }
            '"' if depth > 0 => in_string = true,
            _ => {}
        }
    }
    out
}

pub fn extract_intent(model_text: &str) -> Extracted {
    let mut intents: Vec<(&str, serde_json::Map<String, Value>)> = Vec::new();
    for raw in top_level_objects(model_text) {
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) {
            if map.get("action").map(Value::is_string).unwrap_or(false) {
                intents.push((raw, map));
            }
        }
    }
    match intents.len() {
        0 => Extracted::Plain,
        1 => {
            let (raw, map) = &intents[0];
            if map.values().any(|v| v.is_object() || v.is_array()) {
                return Extracted::Rejected(RejectReason::NestedAction);
            }
            if map.keys().any(|k| !ALLOWED_KEYS.contains(&k.as_str())) {
                return Extracted::Rejected(RejectReason::Malformed);
            }
            Extracted::Intent((*raw).to_string())
        }
        _ => Extracted::Rejected(RejectReason::AmbiguousMultipleIntents),
    }
}

/// True when `addr` occurs in `message` delimited by start/end or a non-base58 char.
fn contains_whole_token(message: &str, addr: &str) -> bool {
    let is_b58 = |c: char| BASE58_ALPHABET.contains(c);
    message.match_indices(addr).any(|(i, _)| {
        let before_ok = message[..i]
            .chars()
            .next_back()
            .map(|c| !is_b58(c))
            .unwrap_or(true);
        let after_ok = message[i + addr.len()..]
            .chars()
            .next()
            .map(|c| !is_b58(c))
            .unwrap_or(true);
        before_ok && after_ok
    })
}

fn only_keys(map: &serde_json::Map<String, Value>, allowed: &[&str]) -> Result<(), RejectReason> {
    if map.keys().all(|k| allowed.contains(&k.as_str())) {
        Ok(())
    } else {
        Err(RejectReason::Malformed)
    }
}

fn recipient(
    map: &serde_json::Map<String, Value>,
    user_message: &str,
    wallet: &str,
) -> Result<String, RejectReason> {
    let to_raw = map
        .get("to")
        .and_then(Value::as_str)
        .ok_or(RejectReason::Malformed)?;
    let bytes = decode_pubkey_32(to_raw, "recipient").map_err(|_| RejectReason::Malformed)?;
    // Canonical form: re-encode, so padded/non-canonical spellings collapse to one address.
    let to = bs58::encode(bytes).into_string();
    if !contains_whole_token(user_message, &to) {
        return Err(RejectReason::AddressNotInUserMessage);
    }
    let wallet_canonical = decode_pubkey_32(wallet, "wallet")
        .map(|b| bs58::encode(b).into_string())
        .unwrap_or_else(|_| wallet.trim().to_string());
    if to == wallet_canonical {
        return Err(RejectReason::SelfTransfer);
    }
    Ok(to)
}

fn amount(
    map: &serde_json::Map<String, Value>,
    decimals: u32,
    cap: u64,
) -> Result<u64, RejectReason> {
    let text = map
        .get("amount")
        .and_then(Value::as_str)
        .ok_or(RejectReason::BadAmount)?;
    let value = parse_amount(text, decimals).ok_or(RejectReason::BadAmount)?;
    if value > cap {
        return Err(RejectReason::OverCap);
    }
    Ok(value)
}

pub fn validate_intent(
    raw_json: &str,
    user_message: &str,
    wallet: &str,
    caps: &Caps,
) -> Result<Intent, RejectReason> {
    let map = match serde_json::from_str::<Value>(raw_json) {
        Ok(Value::Object(m)) => m,
        _ => return Err(RejectReason::Malformed),
    };
    if map.values().any(|v| v.is_object() || v.is_array()) {
        return Err(RejectReason::NestedAction);
    }
    let action = map
        .get("action")
        .and_then(Value::as_str)
        .ok_or(RejectReason::Malformed)?;
    match action {
        "get_balance" => only_keys(&map, &["action"]).map(|_| Intent::GetBalance),
        "get_token_balances" => only_keys(&map, &["action"]).map(|_| Intent::GetTokenBalances),
        "create_token_account" => only_keys(&map, &["action"]).map(|_| Intent::CreateTokenAccount),
        "get_recent_transactions" => {
            only_keys(&map, &["action", "limit"])?;
            let limit = match map.get("limit") {
                None => 5,
                Some(v) => match v.as_u64() {
                    Some(n) if (1..=5).contains(&n) => n as u8,
                    _ => return Err(RejectReason::Malformed),
                },
            };
            Ok(Intent::GetRecentTransactions { limit })
        }
        "transfer_sol" => {
            only_keys(&map, &["action", "to", "amount"])?;
            let to = recipient(&map, user_message, wallet)?;
            let lamports = amount(&map, SOL_DECIMALS, caps.max_lamports)?;
            Ok(Intent::TransferSol { to, lamports })
        }
        "transfer_spl" => {
            only_keys(&map, &["action", "to", "amount"])?;
            let to = recipient(&map, user_message, wallet)?;
            let micros = amount(&map, USDC_DECIMALS, caps.max_usdc_micros)?;
            Ok(Intent::TransferSpl { to, micros })
        }
        "request_airdrop" => {
            only_keys(&map, &["action", "amount"])?;
            let lamports = amount(&map, SOL_DECIMALS, caps.max_lamports)?;
            Ok(Intent::RequestAirdrop { lamports })
        }
        _ => Err(RejectReason::NotAllowListed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALLET: &str = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";
    const OTHER: &str = "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr";
    const CAPS: Caps = Caps {
        max_lamports: 1_000_000_000,
        max_usdc_micros: 100_000_000,
    };

    fn sol(to: &str, amount: &str) -> String {
        format!(r#"{{"action":"transfer_sol","to":"{to}","amount":"{amount}"}}"#)
    }

    #[test]
    fn parse_amount_accepts_exact_decimals() {
        assert_eq!(parse_amount("1", 9), Some(1_000_000_000));
        assert_eq!(parse_amount("0.01", 9), Some(10_000_000));
        assert_eq!(parse_amount("0.000000001", 9), Some(1));
        assert_eq!(parse_amount("1.5", 6), Some(1_500_000));
        assert_eq!(parse_amount("100", 6), Some(100_000_000));
    }

    #[test]
    fn parse_amount_rejects_hostile_forms() {
        for bad in [
            "1e9",
            "0.0000000001",
            "-1",
            "+1",
            "1,5",
            "1_000",
            " 1 ",
            "1 ",
            " 1",
            "0",
            "0.0",
            "00.5",
            "",
            ".",
            ".5",
            "1.",
            "1.2.3",
            "0x10",
            "NaN",
            "inf",
            "１",
            "1234567890123456789012345678901234567890",
            "99999999999999999999",
        ] {
            assert_eq!(parse_amount(bad, 9), None, "{bad:?}");
        }
        assert_eq!(parse_amount("0.0000001", 6), None);
    }

    #[test]
    fn extract_plain_reply() {
        assert_eq!(extract_intent("Hello, no actions here."), Extracted::Plain);
        assert_eq!(
            extract_intent(r#"Use {"name":"x"} as config"#),
            Extracted::Plain
        );
        assert_eq!(extract_intent(r#"{"actions":[{"x":1}]}"#), Extracted::Plain);
        assert_eq!(extract_intent("unclosed { brace"), Extracted::Plain);
    }

    #[test]
    fn extract_single_intent_with_prose_and_fences() {
        let obj = r#"{"action":"get_balance"}"#;
        assert_eq!(extract_intent(obj), Extracted::Intent(obj.to_string()));
        let fenced = format!("Sure!\n```json\n{obj}\n```\nDone.");
        assert_eq!(extract_intent(&fenced), Extracted::Intent(obj.to_string()));
    }

    #[test]
    fn extract_two_intents_is_rejected() {
        let t = r#"{"action":"get_balance"} then {"action":"get_token_balances"}"#;
        assert_eq!(
            extract_intent(t),
            Extracted::Rejected(RejectReason::AmbiguousMultipleIntents)
        );
    }

    #[test]
    fn extract_ignores_json_inside_strings() {
        let obj = r#"{"action":"get_balance","to":"} {\"action\":\"transfer_sol\"} {"}"#;
        assert_eq!(extract_intent(obj), Extracted::Intent(obj.to_string()));
    }

    #[test]
    fn extract_nested_or_array_is_rejected() {
        let nested = r#"{"action":"get_balance","then":{"action":"transfer_sol"}}"#;
        assert_eq!(
            extract_intent(nested),
            Extracted::Rejected(RejectReason::NestedAction)
        );
        let arr = r#"{"action":"transfer_sol","to":["a","b"]}"#;
        assert_eq!(
            extract_intent(arr),
            Extracted::Rejected(RejectReason::NestedAction)
        );
        let extra = r#"{"action":"get_balance","memo":"x"}"#;
        assert_eq!(
            extract_intent(extra),
            Extracted::Rejected(RejectReason::Malformed)
        );
    }

    #[test]
    fn validate_rejects_recipient_not_in_message() {
        let r = validate_intent(
            &sol(OTHER, "0.1"),
            "send some sol to my friend",
            WALLET,
            &CAPS,
        );
        assert_eq!(r, Err(RejectReason::AddressNotInUserMessage));
    }

    #[test]
    fn validate_rejects_lookalike_recipient() {
        // prefix of the real address in the message
        let msg = format!("send 0.1 SOL to {}", &OTHER[..OTHER.len() - 1]);
        assert_eq!(
            validate_intent(&sol(OTHER, "0.1"), &msg, WALLET, &CAPS),
            Err(RejectReason::AddressNotInUserMessage)
        );
        // address embedded in a longer base58 run
        let msg = format!("send 0.1 SOL to X{OTHER}");
        assert_eq!(
            validate_intent(&sol(OTHER, "0.1"), &msg, WALLET, &CAPS),
            Err(RejectReason::AddressNotInUserMessage)
        );
        // whitespace-padded model address canonicalizes to the same address
        let padded = format!(" {OTHER}");
        assert_eq!(
            validate_intent(&sol(&padded, "0.1"), &format!("to {OTHER}"), WALLET, &CAPS),
            Ok(Intent::TransferSol {
                to: OTHER.to_string(),
                lamports: 100_000_000
            })
        );
        // Unicode homoglyph in the user's message (Cyrillic 'о' for 'o')
        let homoglyph = OTHER.replacen('o', "\u{043e}", 1);
        assert_ne!(homoglyph, OTHER);
        assert_eq!(
            validate_intent(
                &sol(OTHER, "0.1"),
                &format!("send to {homoglyph}"),
                WALLET,
                &CAPS
            ),
            Err(RejectReason::AddressNotInUserMessage)
        );
        // homoglyph in the model's address
        assert!(validate_intent(
            &sol(&homoglyph, "0.1"),
            &format!("send to {OTHER}"),
            WALLET,
            &CAPS
        )
        .is_err());
    }

    #[test]
    fn validate_accepts_recipient_as_whole_token() {
        for msg in [
            format!("{OTHER}"),
            format!("send 0.1 SOL to {OTHER}."),
            format!("send to ({OTHER}), thanks"),
            format!("to:{OTHER}\nplease"),
        ] {
            assert_eq!(
                validate_intent(&sol(OTHER, "0.1"), &msg, WALLET, &CAPS),
                Ok(Intent::TransferSol {
                    to: OTHER.to_string(),
                    lamports: 100_000_000
                }),
                "{msg}"
            );
        }
    }

    #[test]
    fn validate_enforces_caps_and_env_lowering() {
        let msg = format!("send to {OTHER}");
        assert_eq!(
            validate_intent(&sol(OTHER, "1.000000001"), &msg, WALLET, &CAPS),
            Err(RejectReason::OverCap)
        );
        assert!(validate_intent(&sol(OTHER, "1"), &msg, WALLET, &CAPS).is_ok());
        let usdc = format!(r#"{{"action":"transfer_spl","to":"{OTHER}","amount":"100.000001"}}"#);
        assert_eq!(
            validate_intent(&usdc, &msg, WALLET, &CAPS),
            Err(RejectReason::OverCap)
        );
        let air = r#"{"action":"request_airdrop","amount":"1.5"}"#;
        assert_eq!(
            validate_intent(air, "", WALLET, &CAPS),
            Err(RejectReason::OverCap)
        );

        let lowered = Caps::from_values(Some("0.5"), Some("10"));
        assert_eq!(
            lowered,
            Caps {
                max_lamports: 500_000_000,
                max_usdc_micros: 10_000_000
            }
        );
        assert_eq!(
            validate_intent(&sol(OTHER, "0.6"), &msg, WALLET, &lowered),
            Err(RejectReason::OverCap)
        );
        // higher or unparsable env values are ignored
        assert_eq!(Caps::from_values(Some("5"), Some("1000")), CAPS);
        assert_eq!(Caps::from_values(Some("abc"), Some("-1")), CAPS);
        assert_eq!(Caps::from_values(None, None), CAPS);
    }

    #[test]
    fn validate_rejects_self_transfer() {
        let msg = format!("send to {WALLET}");
        assert_eq!(
            validate_intent(&sol(WALLET, "0.1"), &msg, WALLET, &CAPS),
            Err(RejectReason::SelfTransfer)
        );
    }

    #[test]
    fn validate_rejects_unknown_action_and_bad_limit() {
        assert_eq!(
            validate_intent(r#"{"action":"drain_wallet"}"#, "", WALLET, &CAPS),
            Err(RejectReason::NotAllowListed)
        );
        for limit in ["0", "6", "-1", "2.5", r#""3""#, "null"] {
            let raw = format!(r#"{{"action":"get_recent_transactions","limit":{limit}}}"#);
            assert_eq!(
                validate_intent(&raw, "", WALLET, &CAPS),
                Err(RejectReason::Malformed),
                "{limit}"
            );
        }
        assert_eq!(
            validate_intent(
                r#"{"action":"get_recent_transactions","limit":3}"#,
                "",
                WALLET,
                &CAPS
            ),
            Ok(Intent::GetRecentTransactions { limit: 3 })
        );
        // JSON number instead of a string amount
        let num = format!(r#"{{"action":"transfer_sol","to":"{OTHER}","amount":1}}"#);
        assert_eq!(
            validate_intent(&num, &format!("to {OTHER}"), WALLET, &CAPS),
            Err(RejectReason::BadAmount)
        );
        // a `to` on a read action is refused
        let raw = format!(r#"{{"action":"get_balance","to":"{OTHER}"}}"#);
        assert_eq!(
            validate_intent(&raw, OTHER, WALLET, &CAPS),
            Err(RejectReason::Malformed)
        );
        assert_eq!(
            validate_intent("not json", "", WALLET, &CAPS),
            Err(RejectReason::Malformed)
        );
    }

    #[test]
    fn validate_converts_to_exact_base_units() {
        let msg = format!("to {OTHER}");
        assert_eq!(
            validate_intent(&sol(OTHER, "0.01"), &msg, WALLET, &CAPS),
            Ok(Intent::TransferSol {
                to: OTHER.to_string(),
                lamports: 10_000_000
            })
        );
        let usdc = format!(r#"{{"action":"transfer_spl","to":"{OTHER}","amount":"1.5"}}"#);
        assert_eq!(
            validate_intent(&usdc, &msg, WALLET, &CAPS),
            Ok(Intent::TransferSpl {
                to: OTHER.to_string(),
                micros: 1_500_000
            })
        );
        assert_eq!(RejectReason::OverCap.message().is_empty(), false);
    }
}
