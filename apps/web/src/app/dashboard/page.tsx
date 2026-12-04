"use client";

import React, { useEffect, useState } from "react";

export default function DashboardPage() {
  const [balanceUsd, setBalanceUsd] = useState<number>(0.5);
  const [pointsAccrued, setPointsAccrued] = useState<number>(0);
  const [ownerWallet, setOwnerWallet] = useState<string>("");
  const [apiKey, setApiKey] = useState<string>("");

  useEffect(() => {
    async function loadVault() {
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
    }
    void loadVault();
  }, []);

  return (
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
          SPL Token-2022 Compute Vault
        </div>
        <h1 style={{ fontSize: 28, fontWeight: 800, margin: "0 0 8px" }}>
          $CREDIT Balance &amp; TGE Points
        </h1>
        <p style={{ fontSize: 14, color: "var(--muted)", margin: "0 0 24px" }}>
          1 <code>$CREDIT</code> equals $1.00 of non-transferable verified AI inference on Solana.
          Settled paid inferences automatically accrue protocol TGE points.
        </p>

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
              ${balanceUsd.toFixed(4)}
            </div>
            <div style={{ fontSize: 12, color: "var(--muted)", marginTop: 4 }}>
              Bound wallet: {ownerWallet ? `${ownerWallet.slice(0, 6)}...${ownerWallet.slice(-4)}` : "Devnet session"}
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
              TGE POINTS ACCRUED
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
            href="/api/actions/topup"
            target="_blank"
            rel="noreferrer"
            style={{
              background: "var(--emerald)",
              color: "#03150E",
              padding: "10px 18px",
              borderRadius: 10,
              fontWeight: 700,
              fontSize: 13,
            }}
          >
            Inspect Solana Blink Top-Up Spec
          </a>
          <a
            href="/"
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
            ← Back to Command Deck
          </a>
        </div>
      </div>
    </main>
  );
}
