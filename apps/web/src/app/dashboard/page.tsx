"use client";

import React, { useCallback, useEffect, useState } from "react";
import { SiteHeader } from "@/components/SiteHeader";
import {
  grantTestnetSandboxCredit,
  topUpWithDevnetUsdc,
} from "@/lib/solanaDevnetTopup";

export default function DashboardPage() {
  const [balanceUsd, setBalanceUsd] = useState<number>(0.5);
  const [pointsAccrued, setPointsAccrued] = useState<number>(0);
  const [ownerWallet, setOwnerWallet] = useState<string>("");
  const [apiKey, setApiKey] = useState<string>("");
  const [toppingUp, setToppingUp] = useState<boolean>(false);
  const [statusNote, setStatusNote] = useState<{
    kind: "ok" | "warn";
    text: string;
    explorerUrl?: string;
  } | null>(null);

  const loadVault = useCallback(async () => {
    let key = window.localStorage.getItem("vr_api_key") || "";
    const savedWallet = window.localStorage.getItem("vr_wallet");
    if (!key) {
      const res = await fetch("/v1/demo/issue-key", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ owner_wallet: savedWallet }),
      });
      const issued = await res.json();
      key = issued.api_key || "";
      if (key) window.localStorage.setItem("vr_api_key", key);
    }
    setApiKey(key);
    if (key) {
      const balRes = await fetch("/v1/credits/balance", {
        headers: { Authorization: `Bearer ${key}` },
      });
      if (balRes.ok) {
        const bal = await balRes.json();
        setBalanceUsd(Number(bal.balance_usd ?? 0.5));
        setPointsAccrued(Number(bal.points_accrued ?? 0));
        setOwnerWallet(String(bal.owner_wallet ?? ""));
      }
    }
  }, []);

  useEffect(() => {
    void loadVault();
  }, [loadVault]);

  async function handleDevnetUsdcTopup(amountUsd: number) {
    if (!apiKey || toppingUp) return;
    setToppingUp(true);
    try {
      const res = await topUpWithDevnetUsdc({
        apiKey,
        amountUsd,
        preferredWallet: ownerWallet || null,
      });
      window.localStorage.setItem("vr_wallet", res.payerWallet);
      await loadVault();
      setStatusNote({
        kind: "ok",
        text: `Confirmed +${res.creditedUsd.toFixed(2)} Devnet USDC on Solana.`,
        explorerUrl: res.explorerUrl,
      });
    } catch (err) {
      setStatusNote({
        kind: "warn",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setToppingUp(false);
    }
  }

  async function handleTestnetCreditGrant() {
    if (!apiKey || toppingUp) return;
    setToppingUp(true);
    try {
      const res = await grantTestnetSandboxCredit({ apiKey, amountUsd: 2 });
      await loadVault();
      setStatusNote({
        kind: "ok",
        text: `Added +$${res.creditedUsd.toFixed(2)} Testnet USDC sandbox credit.`,
      });
    } catch (err) {
      setStatusNote({
        kind: "warn",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setToppingUp(false);
    }
  }

  return (
    <>
      <SiteHeader status="live" />
      <main
        style={{
          maxWidth: 880,
          margin: "0 auto",
          padding: "48px 24px",
        }}
      >
        <div
          style={{
            background: "var(--panel)",
            border: "1px solid var(--border)",
            borderRadius: 18,
            padding: 32,
          }}
        >
          <div
            style={{
              fontFamily: "var(--mono)",
              fontSize: 11,
              letterSpacing: "0.12em",
              textTransform: "uppercase",
              color: "var(--emerald)",
              marginBottom: 8,
            }}
          >
            Solana Devnet x402 Compute Vault
          </div>
          <h1 style={{ fontSize: 28, fontWeight: 700, margin: "0 0 8px" }}>
            USDC Compute Balance &amp; $SUNR Points
          </h1>
          <p style={{ fontSize: 14, color: "var(--muted)", margin: "0 0 24px", lineHeight: 1.55 }}>
            1 <code>USDC</code> equals $1.00 of non-transferable verified AI inference on Solana.
            Settled paid inferences automatically accrue protocol <code>$SUNR</code> points.
          </p>

          {statusNote && (
            <div
              style={{
                marginBottom: 20,
                padding: "11px 16px",
                borderRadius: 10,
                fontSize: 13.5,
                background: statusNote.kind === "ok" ? "var(--emerald-dim)" : "var(--amber-dim)",
                border: `1px solid ${statusNote.kind === "ok" ? "var(--emerald)" : "var(--amber)"}`,
              }}
            >
              {statusNote.text}{" "}
              {statusNote.explorerUrl && (
                <a
                  href={statusNote.explorerUrl}
                  target="_blank"
                  rel="noreferrer"
                  style={{ color: "var(--emerald)", textDecoration: "underline", fontWeight: 600 }}
                >
                  View on Solana Explorer
                </a>
              )}
            </div>
          )}

          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))",
              gap: 16,
              marginBottom: 24,
            }}
          >
            <div
              style={{
                background: "#070B12",
                border: "1px solid var(--border)",
                padding: 20,
                borderRadius: 14,
              }}
            >
              <div style={{ fontSize: 12, color: "var(--muted)", fontFamily: "var(--mono)" }}>
                AVAILABLE COMPUTE CREDIT
              </div>
              <div
                style={{
                  fontSize: 30,
                  fontWeight: 800,
                  color: "var(--emerald)",
                  fontFamily: "var(--mono)",
                  marginTop: 6,
                }}
              >
                ${balanceUsd.toFixed(4)} USDC
              </div>
              <div style={{ fontSize: 12, color: "var(--muted)", marginTop: 4 }}>
                Bound wallet:{" "}
                {ownerWallet
                  ? `${ownerWallet.slice(0, 6)}...${ownerWallet.slice(-4)}`
                  : "Devnet session"}
              </div>
            </div>

            <div
              style={{
                background: "#070B12",
                border: "1px solid var(--border)",
                padding: 20,
                borderRadius: 14,
              }}
            >
              <div style={{ fontSize: 12, color: "var(--muted)", fontFamily: "var(--mono)" }}>
                $SUNR POINTS ACCRUED
              </div>
              <div
                style={{
                  fontSize: 30,
                  fontWeight: 800,
                  color: "var(--cyan)",
                  fontFamily: "var(--mono)",
                  marginTop: 6,
                }}
              >
                {pointsAccrued.toLocaleString()} PTS
              </div>
              <div style={{ fontSize: 12, color: "var(--muted)", marginTop: 4 }}>
                Earned via settled verifiable inferences
              </div>
            </div>
          </div>

          <div style={{ display: "flex", gap: 10, flexWrap: "wrap", marginBottom: 14 }}>
            <button
              onClick={() => void handleDevnetUsdcTopup(1)}
              disabled={toppingUp}
              style={{
                background: "var(--emerald)",
                color: "#03150E",
                padding: "10px 18px",
                borderRadius: 10,
                border: "none",
                fontWeight: 700,
                fontSize: 13,
                cursor: "pointer",
              }}
            >
              {toppingUp ? "Confirming on Devnet..." : "Top Up 1.00 Devnet USDC (Phantom)"}
            </button>
            <button
              onClick={() => void handleDevnetUsdcTopup(5)}
              disabled={toppingUp}
              style={{
                background: "var(--emerald-dim)",
                border: "1px solid var(--emerald)",
                color: "var(--emerald)",
                padding: "10px 18px",
                borderRadius: 10,
                fontWeight: 600,
                fontSize: 13,
                cursor: "pointer",
              }}
            >
              Top Up 5.00 Devnet USDC
            </button>
            <button
              onClick={() => void handleTestnetCreditGrant()}
              disabled={toppingUp}
              style={{
                background: "var(--panel-2)",
                border: "1px solid var(--border)",
                color: "var(--text)",
                padding: "10px 16px",
                borderRadius: 10,
                fontWeight: 600,
                fontSize: 13,
                cursor: "pointer",
              }}
            >
              + $2.00 Testnet USDC (No Wallet)
            </button>
          </div>

          <div
            style={{
              display: "flex",
              gap: 16,
              flexWrap: "wrap",
              fontSize: 12.5,
              color: "var(--muted)",
              marginBottom: 22,
            }}
          >
            <span>Free Devnet faucets:</span>
            <a
              href="https://faucet.solana.com"
              target="_blank"
              rel="noreferrer"
              style={{ color: "var(--emerald)", textDecoration: "underline" }}
            >
              Solana Devnet SOL Faucet
            </a>
            <a
              href="https://faucet.circle.com"
              target="_blank"
              rel="noreferrer"
              style={{ color: "var(--emerald)", textDecoration: "underline" }}
            >
              Circle Devnet USDC Faucet
            </a>
          </div>

          <div
            style={{
              background: "#070B12",
              border: "1px solid var(--border)",
              borderRadius: 12,
              padding: 14,
              marginBottom: 20,
            }}
          >
            <div style={{ fontSize: 12, fontWeight: 700, marginBottom: 6 }}>
              Developer Bearer Key (Cursor / Claude MCP)
            </div>
            <code style={{ fontFamily: "var(--mono)", fontSize: 12.5, color: "var(--text-soft)" }}>
              {apiKey || "Initializing..."}
            </code>
          </div>

          <div style={{ display: "flex", gap: 12, flexWrap: "wrap" }}>
            <a
              href="/studio"
              style={{
                background: "var(--panel-2)",
                border: "1px solid var(--border)",
                color: "var(--text)",
                padding: "10px 18px",
                borderRadius: 10,
                fontWeight: 600,
                fontSize: 13,
              }}
            >
              Open Studio Workspace
            </a>
            <a
              href="/api/actions/topup"
              target="_blank"
              rel="noreferrer"
              style={{
                background: "var(--panel-2)",
                border: "1px solid var(--border)",
                color: "var(--text)",
                padding: "10px 18px",
                borderRadius: 10,
                fontWeight: 600,
                fontSize: 13,
              }}
            >
              Inspect Solana Blink Top-Up Spec
            </a>
          </div>
        </div>
      </main>
    </>
  );
}
