"use client";

import React, { useState } from "react";

export default function NewProviderPage() {
  const [name, setName] = useState("");
  const [endpointUrl, setEndpointUrl] = useState("");
  const [payoutWallet, setPayoutWallet] = useState("7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU");
  const [modelSlug, setModelSlug] = useState("llama-3.3-70b");
  const [upstreamModelId, setUpstreamModelId] = useState("meta-llama/Llama-3.3-70B");
  const [priceMicros, setPriceMicros] = useState(120000);
  const [status, setStatus] = useState<{ kind: "ok" | "err"; message: string } | null>(null);

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    setStatus(null);
    const res = await fetch("/v1/providers/register", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        name,
        endpoint_url: endpointUrl,
        payout_wallet: payoutWallet,
        model_slug: modelSlug,
        upstream_model_id: upstreamModelId,
        price_micros_per_million: Number(priceMicros),
        supports_zero_retention: true,
      }),
    });
    const data = await res.json();
    if (!res.ok) {
      setStatus({
        kind: "err",
        message: data.error?.message || "Provider registration blocked by SSRF or validation policy.",
      });
      return;
    }
    setStatus({
      kind: "ok",
      message: `${name} passed SSRF validation and entered the Truth Board at 85/100 trust.`,
    });
    setName("");
    setEndpointUrl("");
  }

  return (
    <main style={{ maxWidth: 820, margin: "0 auto", padding: "48px 24px" }}>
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
          Permissionless DePIN Supply
        </div>
        <h1 style={{ fontSize: 28, fontWeight: 800, margin: "0 0 8px" }}>
          Onboard External GPU Provider
        </h1>
        <p style={{ fontSize: 14, color: "var(--muted)", margin: "0 0 22px" }}>
          Register an OpenAI-compatible HTTPS inference node with strict SSRF protection,
          zero-retention canary monitoring, and Solana payout settlement.
        </p>

        {status && (
          <div
            style={{
              padding: "12px 16px",
              borderRadius: 12,
              marginBottom: 18,
              fontSize: 13.5,
              background: status.kind === "ok" ? "var(--emerald-dim)" : "var(--crimson-dim)",
              border: `1px solid ${status.kind === "ok" ? "var(--emerald)" : "var(--crimson)"}`,
              color: "var(--text)",
            }}
          >
            {status.message}
          </div>
        )}

        <form onSubmit={handleSubmit} style={{ display: "grid", gap: 14 }}>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, marginBottom: 6 }}>
                Provider Name
              </label>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="e.g. Solana H200 DePIN Cluster"
                required
                style={{
                  width: "100%",
                  padding: "10px 12px",
                  borderRadius: 10,
                  background: "#060A12",
                  border: "1px solid var(--border)",
                  color: "var(--text)",
                }}
              />
            </div>
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, marginBottom: 6 }}>
                Solana Payout Wallet (Base58)
              </label>
              <input
                type="text"
                value={payoutWallet}
                onChange={(e) => setPayoutWallet(e.target.value)}
                required
                style={{
                  width: "100%",
                  padding: "10px 12px",
                  borderRadius: 10,
                  background: "#060A12",
                  border: "1px solid var(--border)",
                  color: "var(--text)",
                }}
              />
            </div>
          </div>

          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, marginBottom: 6 }}>
              Public HTTPS Endpoint (/v1)
            </label>
            <input
              type="text"
              value={endpointUrl}
              onChange={(e) => setEndpointUrl(e.target.value)}
              placeholder="Enter public HTTPS /v1 endpoint"
              required
              style={{
                width: "100%",
                padding: "10px 12px",
                borderRadius: 10,
                background: "#060A12",
                border: "1px solid var(--border)",
                color: "var(--text)",
              }}
            />
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 12 }}>
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, marginBottom: 6 }}>
                Model Slug
              </label>
              <input
                type="text"
                value={modelSlug}
                onChange={(e) => setModelSlug(e.target.value)}
                required
                style={{
                  width: "100%",
                  padding: "10px 12px",
                  borderRadius: 10,
                  background: "#060A12",
                  border: "1px solid var(--border)",
                  color: "var(--text)",
                }}
              />
            </div>
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, marginBottom: 6 }}>
                Upstream Model ID
              </label>
              <input
                type="text"
                value={upstreamModelId}
                onChange={(e) => setUpstreamModelId(e.target.value)}
                required
                style={{
                  width: "100%",
                  padding: "10px 12px",
                  borderRadius: 10,
                  background: "#060A12",
                  border: "1px solid var(--border)",
                  color: "var(--text)",
                }}
              />
            </div>
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, marginBottom: 6 }}>
                Price (Micros / 1M Tok)
              </label>
              <input
                type="number"
                min={0}
                value={priceMicros}
                onChange={(e) => setPriceMicros(Number(e.target.value))}
                required
                style={{
                  width: "100%",
                  padding: "10px 12px",
                  borderRadius: 10,
                  background: "#060A12",
                  border: "1px solid var(--border)",
                  color: "var(--text)",
                }}
              />
            </div>
          </div>

          <div style={{ display: "flex", gap: 12, marginTop: 8 }}>
            <button
              type="submit"
              style={{
                background: "var(--emerald)",
                color: "#03150E",
                padding: "10px 20px",
                borderRadius: 10,
                fontWeight: 700,
                border: "none",
                cursor: "pointer",
              }}
            >
              Register GPU Node &amp; Verify
            </button>
            <a
              href="/"
              style={{
                background: "var(--panel-2)",
                border: "1px solid var(--border)",
                color: "var(--text)",
                padding: "10px 18px",
                borderRadius: 10,
                fontWeight: 600,
                display: "inline-flex",
                alignItems: "center",
              }}
            >
              ← Back to Command Deck
            </a>
          </div>
        </form>
      </div>
    </main>
  );
}
