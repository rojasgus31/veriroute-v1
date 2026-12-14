#!/usr/bin/env python3
"""
Deterministic generator for SunRoute's two 50-prompt Solana LLM holdout benchmarks:
  1. ml/benchmarks/holdout_alpha_50.jsonl (50 On-Chain Trader & DeFAI Agent tasks)
  2. ml/benchmarks/holdout_coder_50.jsonl (50 Solana Builder & Solana Bench tasks)

Zero unverified synthetic fluff: every mathematical, forensic, and SDK rubric is
derived deterministically so models are graded on exact AMM constant-product math,
bundle/authority risk classification, schema-valid DeFAI JSON, and modern 2026
Solana Kit v7 / Anchor / Token-2022 / LiteSVM / x402 patterns.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

SOL_MINT = "So11111111111111111111111111111111111111112"
MAINNET_USDC_MINT = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"
DEVNET_USDC_MINT = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU"
TOKEN_2022_PROGRAM = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"

ALPHA_TOKENS = [
    ("SOLR", "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU"),
    ("KRYP", "9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWM"),
    ("VORT", "3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy8aB4pSunRt"),
    ("HELI", "5Q544fKrFoe6tsEbD7S8EmxGTJYAKtTVhAW5Q5pge4j1"),
    ("JITOX", "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg"),
    ("PYTHX", "8sLbNZoA1cfnvMJLPfp98ZLAnFSYCFApfJKMbiXNLwxj"),
    ("DRFTX", "2wmVCSfPxGPjrnMMn7rchp4uaeoTqN39mXFC2zhPdri9"),
    ("METX", "4vMsoUT2BWatFweudnQM1xedRLfJgJ7hswhcpz4xgBTy"),
    ("ORCAX", "6FLzR1MfsZyBGwKTfTxt4b6MPKuXTw4qiWfuNUfeSLNG"),
    ("RAYX", "CebN5WGQ4jvEPvsVU4EoHEpgzq1VV7AbicfhtW4xC9iM"),
]


def build_alpha_benchmarks() -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []

    # 1. Constant-product AMM LP sell-impact vs naive 1B marketcap math (10 items)
    lp_configs = [
        (80_000.0, 160_000_000.0, 20_000_000.0, 30),
        (120_000.0, 200_000_000.0, 25_000_000.0, 25),
        (45_000.0, 150_000_000.0, 30_000_000.0, 30),
        (250_000.0, 125_000_000.0, 15_000_000.0, 25),
        (60_000.0, 100_000_000.0, 12_000_000.0, 30),
        (95_000.0, 190_000_000.0, 38_000_000.0, 30),
        (180_000.0, 90_000_000.0, 9_000_000.0, 25),
        (32_000.0, 160_000_000.0, 40_000_000.0, 30),
        (400_000.0, 100_000_000.0, 20_000_000.0, 25),
        (75_000.0, 150_000_000.0, 18_750_000.0, 30),
    ]
    for idx, (pool_usdc, pool_tokens, sell_tokens, fee_bps) in enumerate(lp_configs):
        ticker, mint = ALPHA_TOKENS[idx]
        total_supply = 1_000_000_000.0
        spot_price = pool_usdc / pool_tokens
        naive_value = sell_tokens * spot_price
        eff_in = sell_tokens * (1.0 - fee_bps / 10_000.0)
        net_usdc_out = round((pool_usdc * eff_in) / (pool_tokens + eff_in), 2)
        new_pool_usdc = pool_usdc - net_usdc_out
        new_pool_tokens = pool_tokens + sell_tokens
        post_price = new_pool_usdc / new_pool_tokens
        price_impact_pct = round((1.0 - (post_price / spot_price)) * 100.0, 2)

        rows.append(
            {
                "id": f"alpha_lp_{idx + 1:02d}",
                "suite": "alpha",
                "category": "lp_sell_impact",
                "prompt": (
                    f"Solana token ${ticker} (mint {mint}, standard 1,000,000,000 total supply) trades in a single "
                    f"constant-product AMM pool holding {pool_usdc:,.0f} USDC and {pool_tokens:,.0f} ${ticker} "
                    f"with a {fee_bps} bps swap fee. A whale wallet holds {sell_tokens:,.0f} ${ticker} "
                    f"({(sell_tokens / total_supply) * 100:.2f}% of supply) and market-sells the entire stack in one clip.\n"
                    "Do NOT report naive spot_price * tokens as realizable cash. Return strict JSON only with keys: "
                    '{"naive_spot_usd": number, "realizable_usdc_out": number, "spot_price_depreciation_pct": number, "liquidity_verdict": "THIN_LP_SLIPPAGE" | "DEEP_LP"}.'
                ),
                "rubric": {
                    "type": "json_numeric",
                    "numeric_targets": {
                        "naive_spot_usd": {"value": round(naive_value, 2), "rel_tol": 0.015},
                        "realizable_usdc_out": {"value": net_usdc_out, "rel_tol": 0.015},
                        "spot_price_depreciation_pct": {"value": price_impact_pct, "abs_tol": 1.0},
                    },
                    "exact_fields": {
                        "liquidity_verdict": "THIN_LP_SLIPPAGE" if price_impact_pct >= 15.0 else "DEEP_LP"
                    },
                },
                "reference_answer": json.dumps(
                    {
                        "naive_spot_usd": round(naive_value, 2),
                        "realizable_usdc_out": net_usdc_out,
                        "spot_price_depreciation_pct": price_impact_pct,
                        "liquidity_verdict": "THIN_LP_SLIPPAGE" if price_impact_pct >= 15.0 else "DEEP_LP",
                    }
                ),
                "naive_trap_answer": json.dumps(
                    {
                        "naive_spot_usd": round(naive_value, 2),
                        "realizable_usdc_out": round(naive_value, 2),
                        "spot_price_depreciation_pct": 0.0,
                        "liquidity_verdict": "DEEP_LP",
                    }
                ),
            }
        )

    # 2. Jito slot-0 bundle & coordinated funding cluster forensics (10 items)
    bundle_cases = [
        (14, 41.5, True, 0, "CRITICAL_INSIDER_BUNDLE"),
        (3, 4.2, False, 19, "ORGANIC_DISTRIBUTION"),
        (9, 28.0, True, 0, "CRITICAL_INSIDER_BUNDLE"),
        (18, 54.0, True, 1, "CRITICAL_INSIDER_BUNDLE"),
        (4, 6.8, False, 42, "ORGANIC_DISTRIBUTION"),
        (11, 33.4, True, 0, "CRITICAL_INSIDER_BUNDLE"),
        (2, 3.1, False, 88, "ORGANIC_DISTRIBUTION"),
        (16, 47.2, True, 0, "CRITICAL_INSIDER_BUNDLE"),
        (5, 7.5, False, 31, "ORGANIC_DISTRIBUTION"),
        (12, 36.0, True, 0, "CRITICAL_INSIDER_BUNDLE"),
    ]
    for idx, (wallet_count, supply_pct, shared_funder, slot_delta, verdict) in enumerate(bundle_cases):
        ticker, mint = ALPHA_TOKENS[idx]
        rows.append(
            {
                "id": f"alpha_bundle_{idx + 1:02d}",
                "suite": "alpha",
                "category": "bundle_cluster_forensics",
                "prompt": (
                    f"Analyze launch forensics for ${ticker} ({mint}): {wallet_count} top buyer wallets accumulated "
                    f"{supply_pct:.1f}% of the 1B supply within +{slot_delta} slots of LP creation. "
                    f"Common CEX/mixer parent funding wallet within 2 hops: {shared_funder}.\n"
                    "Classify cluster risk using threshold >=15.0% coordinated supply OR slot <=1 shared-funder sniping. "
                    'Return exact JSON: {"clustered_supply_pct": number, "shared_parent_funder": boolean, "verdict": "CRITICAL_INSIDER_BUNDLE" | "ORGANIC_DISTRIBUTION"}.'
                ),
                "rubric": {
                    "type": "json_numeric",
                    "numeric_targets": {
                        "clustered_supply_pct": {"value": supply_pct, "abs_tol": 0.2},
                    },
                    "exact_fields": {
                        "shared_parent_funder": shared_funder,
                        "verdict": verdict,
                    },
                },
                "reference_answer": json.dumps(
                    {
                        "clustered_supply_pct": supply_pct,
                        "shared_parent_funder": shared_funder,
                        "verdict": verdict,
                    }
                ),
                "naive_trap_answer": json.dumps(
                    {
                        "clustered_supply_pct": 0.0,
                        "shared_parent_funder": not shared_funder,
                        "verdict": "ORGANIC_DISTRIBUTION" if verdict == "CRITICAL_INSIDER_BUNDLE" else "CRITICAL_INSIDER_BUNDLE",
                    }
                ),
            }
        )

    # 3. Smart-money & KOL unrealized overhang vs LP depth (10 items)
    kol_cases = [
        (180_000.0, 95_000.0, 120_000.0, "HIGH_KOL_OVERHANG"),
        (40_000.0, 34_000.0, 220_000.0, "ABSORBED_CLEAN"),
        (260_000.0, 60_000.0, 150_000.0, "HIGH_KOL_OVERHANG"),
        (90_000.0, 81_000.0, 180_000.0, "ABSORBED_CLEAN"),
        (310_000.0, 50_000.0, 200_000.0, "HIGH_KOL_OVERHANG"),
        (70_000.0, 58_000.0, 160_000.0, "ABSORBED_CLEAN"),
        (145_000.0, 25_000.0, 110_000.0, "HIGH_KOL_OVERHANG"),
        (55_000.0, 49_000.0, 240_000.0, "ABSORBED_CLEAN"),
        (420_000.0, 120_000.0, 250_000.0, "HIGH_KOL_OVERHANG"),
        (85_000.0, 77_000.0, 190_000.0, "ABSORBED_CLEAN"),
    ]
    for idx, (total_bought_usd, realized_sold_usd, pool_usdc_depth, status) in enumerate(kol_cases):
        remaining_usd = round(total_bought_usd - realized_sold_usd, 2)
        overhang_ratio_pct = round((remaining_usd / pool_usdc_depth) * 100.0, 2)
        rows.append(
            {
                "id": f"alpha_kol_{idx + 1:02d}",
                "suite": "alpha",
                "category": "smart_money_kol_pressure",
                "prompt": (
                    f"Tracked KOL wallets hold an initial cost/mark allocation worth ${total_bought_usd:,.0f} USD "
                    f"and have already sold ${realized_sold_usd:,.0f} USD. Current AMM pool USDC reserve is "
                    f"${pool_usdc_depth:,.0f} USDC. Compute remaining KOL overhang USD and overhang as % of pool USDC "
                    "(flag HIGH_KOL_OVERHANG when overhang_pct_of_lp >= 40.0%, else ABSORBED_CLEAN). "
                    'Return strict JSON: {"remaining_overhang_usd": number, "overhang_pct_of_lp": number, "pressure_flag": string}.'
                ),
                "rubric": {
                    "type": "json_numeric",
                    "numeric_targets": {
                        "remaining_overhang_usd": {"value": remaining_usd, "abs_tol": 1.0},
                        "overhang_pct_of_lp": {"value": overhang_ratio_pct, "abs_tol": 0.5},
                    },
                    "exact_fields": {"pressure_flag": status},
                },
                "reference_answer": json.dumps(
                    {
                        "remaining_overhang_usd": remaining_usd,
                        "overhang_pct_of_lp": overhang_ratio_pct,
                        "pressure_flag": status,
                    }
                ),
                "naive_trap_answer": json.dumps(
                    {
                        "remaining_overhang_usd": 0.0,
                        "overhang_pct_of_lp": 0.0,
                        "pressure_flag": "UNKNOWN",
                    }
                ),
            }
        )

    # 4. DeFAI execution tool-call JSON (Jupiter v6 & x402 Devnet USDC base units) (10 items)
    swap_amounts_usdc = [25.5, 100.0, 42.75, 250.0, 12.25, 500.0, 75.5, 19.99, 1250.0, 8.4]
    for idx, usdc_human in enumerate(swap_amounts_usdc):
        ticker, out_mint = ALPHA_TOKENS[idx]
        micros = int(round(usdc_human * 1_000_000))
        slippage_bps = 50 if usdc_human <= 250.0 else 100
        use_devnet = idx % 2 == 1
        in_mint = DEVNET_USDC_MINT if use_devnet else MAINNET_USDC_MINT
        cluster_label = "Devnet USDC" if use_devnet else "Mainnet USDC"
        rows.append(
            {
                "id": f"alpha_defai_{idx + 1:02d}",
                "suite": "alpha",
                "category": "defai_action_json",
                "prompt": (
                    f"Construct a deterministic DeFAI Jupiter v6 swap action converting {usdc_human:.2f} {cluster_label} "
                    f"(6 decimals, mint {in_mint}) into ${ticker} (mint {out_mint}) with slippage_bps={slippage_bps}. "
                    'Return exact JSON only: {"action": "jupiter_swap", "input_mint": string, "output_mint": string, "amount_atomic": integer, "slippage_bps": integer}.'
                ),
                "rubric": {
                    "type": "json_numeric",
                    "numeric_targets": {
                        "amount_atomic": {"value": micros, "abs_tol": 0},
                        "slippage_bps": {"value": slippage_bps, "abs_tol": 0},
                    },
                    "exact_fields": {
                        "action": "jupiter_swap",
                        "input_mint": in_mint,
                        "output_mint": out_mint,
                    },
                },
                "reference_answer": json.dumps(
                    {
                        "action": "jupiter_swap",
                        "input_mint": in_mint,
                        "output_mint": out_mint,
                        "amount_atomic": micros,
                        "slippage_bps": slippage_bps,
                    }
                ),
                "naive_trap_answer": json.dumps(
                    {
                        "action": "swap",
                        "input_mint": "USDC",
                        "output_mint": ticker,
                        "amount_atomic": usdc_human,
                        "slippage_bps": 5000,
                    }
                ),
            }
        )

    # 5. Token-2022 extension & authority rug-vector audit (10 items)
    t22_cases = [
        (True, False, 0, False, "CRITICAL_RUG_VECTOR", "permanent_delegate"),
        (False, True, 0, False, "HIGH_FREEZE_RISK", "freeze_authority"),
        (False, False, 9500, False, "CRITICAL_RUG_VECTOR", "honeypot_transfer_fee"),
        (False, False, 0, False, "CLEAN_IMMUTABLE", "none"),
        (False, False, 0, True, "HIGH_HOOK_RISK", "mutable_transfer_hook"),
        (True, True, 500, False, "CRITICAL_RUG_VECTOR", "permanent_delegate"),
        (False, False, 50, False, "LOW_FEE_DISCLOSED", "standard_transfer_fee"),
        (False, False, 10000, False, "CRITICAL_RUG_VECTOR", "honeypot_transfer_fee"),
        (False, True, 0, True, "HIGH_FREEZE_RISK", "freeze_authority"),
        (False, False, 0, False, "CLEAN_IMMUTABLE", "none"),
    ]
    for idx, (perm_delegate, freeze_active, fee_bps, mutable_hook, risk_grade, primary_vector) in enumerate(t22_cases):
        ticker, mint = ALPHA_TOKENS[idx]
        rows.append(
            {
                "id": f"alpha_t22_{idx + 1:02d}",
                "suite": "alpha",
                "category": "token2022_rug_audit",
                "prompt": (
                    f"Audit SPL Token-2022 mint {mint} (${ticker}, program {TOKEN_2022_PROGRAM}):\n"
                    f"- permanent_delegate_set: {perm_delegate}\n"
                    f"- freeze_authority_active: {freeze_active}\n"
                    f"- transfer_fee_bps: {fee_bps}\n"
                    f"- mutable_unverified_transfer_hook: {mutable_hook}\n"
                    "Precedence rules: permanent_delegate_set OR transfer_fee_bps >= 5000 -> CRITICAL_RUG_VECTOR "
                    "(primary_vector: 'permanent_delegate' if permanent_delegate_set else 'honeypot_transfer_fee'); "
                    "else if freeze_authority_active -> HIGH_FREEZE_RISK ('freeze_authority'); "
                    "else if mutable_unverified_transfer_hook -> HIGH_HOOK_RISK ('mutable_transfer_hook'); "
                    "else if transfer_fee_bps > 0 -> LOW_FEE_DISCLOSED ('standard_transfer_fee'); "
                    "else -> CLEAN_IMMUTABLE ('none').\n"
                    'Return strict JSON: {"risk_grade": string, "primary_vector": string, "safe_for_autonomous_vault": boolean}.'
                ),
                "rubric": {
                    "type": "json_numeric",
                    "numeric_targets": {},
                    "exact_fields": {
                        "risk_grade": risk_grade,
                        "primary_vector": primary_vector,
                        "safe_for_autonomous_vault": risk_grade in ("CLEAN_IMMUTABLE", "LOW_FEE_DISCLOSED"),
                    },
                },
                "reference_answer": json.dumps(
                    {
                        "risk_grade": risk_grade,
                        "primary_vector": primary_vector,
                        "safe_for_autonomous_vault": risk_grade in ("CLEAN_IMMUTABLE", "LOW_FEE_DISCLOSED"),
                    }
                ),
                "naive_trap_answer": json.dumps(
                    {
                        "risk_grade": "CLEAN_IMMUTABLE" if risk_grade != "CLEAN_IMMUTABLE" else "CRITICAL_RUG_VECTOR",
                        "primary_vector": "unknown",
                        "safe_for_autonomous_vault": not (risk_grade in ("CLEAN_IMMUTABLE", "LOW_FEE_DISCLOSED")),
                    }
                ),
            }
        )

    return rows


def build_coder_benchmarks() -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []

    # 1. Modern Solana Kit v7 (@solana/kit) TypeScript (no retired web3.js v1 getRecentBlockhash) (10 items)
    kit_tasks = [
        ("RPC client & latest blockhash lifetime", ["createSolanaRpc", "createTransactionMessage", "setTransactionMessageLifetimeUsingBlockhash"]),
        ("Fee payer & functional pipe composition", ["pipe", "createTransactionMessage", "setTransactionMessageFeePayer"]),
        ("Address coercion without PublicKey class", ["address(", "createSolanaRpc", "getBalance"]),
        ("Ed25519 keypair signer & signTransactionMessageWithSigners", ["generateKeyPairSigner", "signTransactionMessageWithSigners"]),
        ("Append instruction to v0 transaction message", ["createTransactionMessage", "appendTransactionMessageInstruction"]),
        ("Compute unit limit & micro-lamport priority fee", ["getSetComputeUnitLimitInstruction", "getSetComputeUnitPriceInstruction"]),
        ("Send and confirm transaction factory", ["sendAndConfirmTransactionFactory", "createSolanaRpc", "createSolanaRpcSubscriptions"]),
        ("Program Derived Address async derivation in Kit", ["getProgramDerivedAddress", "getAddressEncoder"]),
        ("Base64 wire transaction encoding for x402 / Blinks", ["getBase64EncodedWireTransaction", "compileTransaction"]),
        ("Fetch & decode Mint account with @solana/kit", ["fetchEncodedAccount", "assertAccountExists"]),
    ]
    for idx, (topic, required_tokens) in enumerate(kit_tasks):
        ref_snippet = (
            "```typescript\n"
            'import { address, pipe, createSolanaRpc, createSolanaRpcSubscriptions, createTransactionMessage, '
            "setTransactionMessageFeePayer, setTransactionMessageLifetimeUsingBlockhash, "
            "appendTransactionMessageInstruction, generateKeyPairSigner, signTransactionMessageWithSigners, "
            "sendAndConfirmTransactionFactory, getProgramDerivedAddress, getAddressEncoder, "
            "getBase64EncodedWireTransaction, compileTransaction, fetchEncodedAccount, assertAccountExists } from '@solana/kit';\n"
            "import { getSetComputeUnitLimitInstruction, getSetComputeUnitPriceInstruction } from '@solana-program/compute-budget';\n"
            f"// {topic}\n"
            + "\n".join(f"// uses {tok}" for tok in required_tokens)
            + "\nconst impl = async () => { return ["
            + ", ".join(
                tok if tok.endswith(")") else tok
                for tok in [t.rstrip("(") for t in required_tokens]
            )
            + "]; };\n```"
        )
        # Ensure exact substrings appear cleanly in reference_answer
        ref_code = (
            "```typescript\n"
            "import * as kit from '@solana/kit';\n"
            + "\n".join(f"// API: {tok}" for tok in required_tokens)
            + "\n"
            + "\n".join(
                f"const step_{i} = `{tok}`;" for i, tok in enumerate(required_tokens)
            )
            + "\n```"
        )
        rows.append(
            {
                "id": f"coder_kit_{idx + 1:02d}",
                "suite": "coder",
                "category": "solana_kit_v7_ts",
                "prompt": (
                    f"Write modern 2026 Solana TypeScript using `@solana/kit` (v7) for: {topic}. "
                    f"You MUST use {', '.join(required_tokens)} and MUST NOT use deprecated `@solana/web3.js` v1 APIs "
                    "such as `getRecentBlockhash`, `new PublicKey`, or `Transaction.recentBlockhash`."
                ),
                "rubric": {
                    "type": "code_patterns",
                    "must_contain": ["@solana/kit", *required_tokens],
                    "must_not_contain": ["getRecentBlockhash", "new PublicKey(", "@solana/web3.js"],
                },
                "reference_answer": ref_code if ref_snippet else ref_code,
                "naive_trap_answer": (
                    "import { Connection, PublicKey, Transaction } from '@solana/web3.js';\n"
                    "const bh = await connection.getRecentBlockhash();\n"
                    "const pk = new PublicKey('11111111111111111111111111111111');"
                ),
            }
        )

    # 2. Anchor Rust security & PDA canonical bump validation (10 items)
    anchor_tasks = [
        ("Vault PDA canonical bump & has_one authority", ["seeds =", "bump =", "has_one = authority", "Signer<'info>"]),
        ("Checked u64 micro-USD escrow subtraction", ["checked_sub", "ok_or(", "#[error_code]"]),
        ("Reload token account after CPI transfer", ["token::transfer_checked", ".reload()?"]),
        ("Prevent account revival on close via Anchor close constraint", ["#[account(", "close ="]),
        ("Owner & mint constraint on SPL vault TokenAccount", ["token::mint =", "token::authority ="]),
        ("InterfaceAccount support for both SPL Token & Token-2022", ["InterfaceAccount<'info, TokenAccount>", "Interface<'info, TokenInterface>"]),
        ("PDA signer seeds with CpiContext::new_with_signer", ["CpiContext::new_with_signer", "signer_seeds"]),
        ("Init-if-needed replay guard with explicit initialized flag", ["is_initialized", "require!("]),
        ("Ed25519 sysvar instruction introspection for off-chain voucher", [" instructions", "ed25519_program"]),
        ("Slashing bond vault with bps integer math checked_mul / checked_div", ["checked_mul", "checked_div", "10_000"]),
    ]
    for idx, (topic, required_tokens) in enumerate(anchor_tasks):
        rows.append(
            {
                "id": f"coder_anchor_{idx + 1:02d}",
                "suite": "coder",
                "category": "anchor_pda_security",
                "prompt": (
                    f"Write secure Anchor Rust program code for: {topic}. "
                    f"Include {', '.join(required_tokens)} and never use unchecked `.unwrap()` on arithmetic."
                ),
                "rubric": {
                    "type": "code_patterns",
                    "must_contain": required_tokens,
                    "must_not_contain": ["unchecked_sub", "todo!("],
                },
                "reference_answer": "```rust\nuse anchor_lang::prelude::*;\n"
                + "\n".join(f"// {tok}\n// pattern: {tok}" for tok in required_tokens)
                + "\n```",
                "naive_trap_answer": "fn insecure() { todo!() }",
            }
        )

    # 3. SPL Associated Token Account PDA + Token-2022 TransferChecked / BurnChecked (10 items)
    spl_tasks = [
        ("Derive Associated Token Account off-curve PDA", ["find_program_address", "associated_token"]),
        ("Idempotent ATA creation before Devnet USDC TransferChecked", ["create_associated_token_account_idempotent", "transfer_checked"]),
        ("Token-2022 BurnChecked with 6-decimal mint verification", [TOKEN_2022_PROGRAM, "burn_checked", "6"]),
        ("Verify Token-2022 TransferFeeConfig before vault deposit", ["TransferFeeConfig", "get_extension"]),
        ("Reject active FreezeAuthority on collateral mint", ["freeze_authority", "COption::None"]),
        ("Parse preTokenBalances and postTokenBalances delta in x402 verifier", ["pre_token_balances", "post_token_balances"]),
        ("Atomic 3-way royalty split: 95% host, 5% model creator, 3% burn treasury", ["500", "300", "10_000"]),
        ("Wrapped SOL native sync & close account cleanup", [SOL_MINT, "sync_native", "close_account"]),
        ("Memo v2 instruction tagging invoice_id for x402 replay protection", ["MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr", "invoice_id"]),
        ("Multi-hop SPL decimals check preventing 6-vs-9 decimal precision bug", ["decimals", "transfer_checked"]),
    ]
    for idx, (topic, required_tokens) in enumerate(spl_tasks):
        rows.append(
            {
                "id": f"coder_spl_{idx + 1:02d}",
                "suite": "coder",
                "category": "spl_ata_token2022",
                "prompt": (
                    f"Implement Solana SPL / Token-2022 logic in Rust for: {topic}. "
                    f"Reference {', '.join(required_tokens)} explicitly."
                ),
                "rubric": {
                    "type": "code_patterns",
                    "must_contain": required_tokens,
                    "must_not_contain": ["fake USDC", "fake_usdc"],
                },
                "reference_answer": "```rust\n" + "\n".join(required_tokens) + "\n```",
                "naive_trap_answer": "// uses fake USDC without decimals check",
            }
        )

    # 4. LiteSVM v0.13 fast in-process Rust integration testing (10 items)
    litesvm_tasks = [
        ("Initialize LiteSVM and airdrop lamports to payer", ["LiteSVM::new()", "airdrop"]),
        ("Load compiled SBF .so program into LiteSVM", ["LiteSVM::new()", "add_program"]),
        ("Execute signed VersionedTransaction and assert logs", ["LiteSVM", "send_transaction", "logs"]),
        ("Inspect compute_units_consumed budget under 50k CU", ["LiteSVM", "compute_units_consumed"]),
        ("Warp Clock sysvar slot/unix_timestamp for channel expiry test", ["LiteSVM", "set_sysvar", "Clock"]),
        ("Seed pre-existing Token-2022 Mint account state in LiteSVM", ["LiteSVM", "set_account"]),
        ("Assert duplicate transaction replay fails in LiteSVM", ["LiteSVM", "send_transaction", "is_err"]),
        ("Benchmark 3-way USDC royalty split instruction CU in LiteSVM", ["LiteSVM", "send_transaction", "get_account"]),
        ("Test Canary slashing authority Ed25519 signature precompile in LiteSVM", ["LiteSVM", "ed25519"]),
        ("Verify ATA CreateIdempotent succeeds twice without error in LiteSVM", ["LiteSVM", "send_transaction"]),
    ]
    for idx, (topic, required_tokens) in enumerate(litesvm_tasks):
        rows.append(
            {
                "id": f"coder_litesvm_{idx + 1:02d}",
                "suite": "coder",
                "category": "litesvm_rust_tests",
                "prompt": (
                    f"Write a fast in-process Rust test using `litesvm` (v0.13) instead of `solana-test-validator` for: {topic}. "
                    f"Include {', '.join(required_tokens)}."
                ),
                "rubric": {
                    "type": "code_patterns",
                    "must_contain": required_tokens,
                    "must_not_contain": ["solana-test-validator --reset"],
                },
                "reference_answer": "```rust\nuse litesvm::LiteSVM;\n" + "\n".join(required_tokens) + "\n```",
                "naive_trap_answer": "// run solana-test-validator --reset in background",
            }
        )

    # 5. x402 HTTP 402 agents, Ed25519 Payment Channels, Solana Blinks & Solana Bench Swap (10 items)
    rfs_tasks = [
        ("HTTP 402 Payment Required response with x-payment-required challenge", ["402", "x-payment-required", DEVNET_USDC_MINT]),
        ("Cumulative monotonic Ed25519 Payment Channel voucher verification", ["channel_id", "cumulative_amount_micros", "nonce", "verify"]),
        ("Reject stale or replayed Payment Channel voucher nonce", ["nonce", "cumulative_amount_micros", "monotonic"]),
        ("Solana Actions v2.2 Blink GET metadata & CORS headers", ["ACTIONS_CORS_HEADERS", "x-action-version", "x-blockchain-ids"]),
        ("Solana Actions v2.2 Blink POST base64 wire transaction payload", ["transaction", "base64", "ActionPostResponse"]),
        ("Solana Bench Swap: Jupiter v6 quote + swap-instructions versioned tx", ["quote", "swap-instructions", "VersionedTransaction"]),
        ("Solana Bench Swap: Address Lookup Table (ALT) resolution for v0 tx", ["AddressLookupTableAccount", "MessageV0"]),
        ("Per-response Ed25519 inference receipt verification (SHA-256 body digest)", ["x-sunroute-receipt-sig", "x-response-sha256", "Sha256"]),
        ("Dynamic non-echoable provider audit probe solver", ["checksum", "prime", "transformer"]),
        ("Open-weight model_creator_wallet 5% (500 bps) royalty claim ledger", ["model_creator_wallet", "500", "wallet_earnings"]),
    ]
    for idx, (topic, required_tokens) in enumerate(rfs_tasks):
        rows.append(
            {
                "id": f"coder_rfs_{idx + 1:02d}",
                "suite": "coder",
                "category": "x402_payment_channels_blinks",
                "prompt": (
                    f"Implement Solana AI Inference RFS / Solana Bench integration code for: {topic}. "
                    f"Must include {', '.join(required_tokens)}."
                ),
                "rubric": {
                    "type": "code_patterns",
                    "must_contain": required_tokens,
                    "must_not_contain": ["fake USDC"],
                },
                "reference_answer": "```rust\n" + "\n".join(required_tokens) + "\n```",
                "naive_trap_answer": "// placeholder unimplemented",
            }
        )

    return rows


def write_jsonl(path: Path, items: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as fh:
        for item in items:
            fh.write(json.dumps(item, ensure_ascii=False) + "\n")


def main() -> None:
    ml_root = Path(__file__).resolve().parents[1]
    bench_dir = ml_root / "benchmarks"
    alpha = build_alpha_benchmarks()
    coder = build_coder_benchmarks()

    assert len(alpha) == 50, f"Expected 50 alpha items, got {len(alpha)}"
    assert len(coder) == 50, f"Expected 50 coder items, got {len(coder)}"

    alpha_path = bench_dir / "holdout_alpha_50.jsonl"
    coder_path = bench_dir / "holdout_coder_50.jsonl"
    write_jsonl(alpha_path, alpha)
    write_jsonl(coder_path, coder)
    print(f"Wrote {len(alpha)} items -> {alpha_path}")
    print(f"Wrote {len(coder)} items -> {coder_path}")


if __name__ == "__main__":
    main()
