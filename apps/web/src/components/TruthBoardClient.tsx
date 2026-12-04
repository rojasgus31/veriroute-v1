"use client";

import React, { useCallback, useEffect, useState } from "react";

interface ProviderEntry {
  provider_id: string;
  name: string;
  trust_score: number;
  canary_breached: boolean;
  is_seeded: boolean;
}

interface ModelEntry {
  id: string;
  owned_by: string;
  provider_name: string;
  price_micros_per_million: number;
  avg_latency_ms: number;
  trust_score: number;
  supports_zero_retention: boolean;
}

interface AuditEntry {
  audit_id: string;
  provider_id: string;
  provider_name: string;
  model_slug: string;
  canary_trap_path: string;
  fingerprint_passed: boolean;
  canary_breached: boolean;
  latency_ms: number;
  attestation_signature?: string;
}

interface Disclosures {
  credit_terms: string;
  verification_terms: string;
  regulatory_terms: string;
}

declare global {
  interface Window {
    solana?: {
      connect: () => Promise<{ publicKey: { toString: () => string } }>;
    };
  }
}

export function TruthBoardClient() {
  const [wallet, setWallet] = useState<string | null>(null);
  const [apiKey, setApiKey] = useState<string>("");
  const [providers, setProviders] = useState<ProviderEntry[]>([]);
  const [models, setModels] = useState<ModelEntry[]>([]);
  const [audits, setAudits] = useState<AuditEntry[]>([]);
  const [disclosures, setDisclosures] = useState<Disclosures | null>(null);
  const [selectedModel, setSelectedModel] = useState<string>("");
  const [prompt, setPrompt] = useState<string>(
    "Summarize in 2 sentences why zero-retention canary verification matters for AI inference on Solana."
  );
  const [consoleOutput, setConsoleOutput] = useState<string>(
    "// Verified gateway responses, routing headers, and Solana x402 challenges appear here."
  );

  const refreshBoard = useCallback(async () => {
    try {
      const [mRes, lbRes, aRes] = await Promise.all([
        fetch("/v1/models"),
        fetch("/v1/providers/leaderboard"),
        fetch("/v1/audits"),
      ]);
      const mJson = await mRes.json();
      const lbJson = await lbRes.json();
      const aJson = await aRes.json();

      const nextModels: ModelEntry[] = mJson.data || [];
      setModels(nextModels);
      if (nextModels.length > 0 && !selectedModel) {
        setSelectedModel(nextModels[0].id);
      }
      setProviders(lbJson.providers || []);
      setDisclosures(lbJson.disclosures || null);
      setAudits(aJson.audits || []);
    } catch (err) {
      setConsoleOutput(`Gateway connection error: ${String(err)}`);
    }
  }, [selectedModel]);

  useEffect(() => {
    void refreshBoard();
  }, [refreshBoard]);

  async function connectWallet() {
    if (!window.solana) {
      setConsoleOutput(
        "No Solana Wallet Standard extension found in browser. Click '1-Click Demo API Key' to test immediately."
      );
      return;
    }
    const res = await window.solana.connect();
    setWallet(res.publicKey.toString());
  }

  async function mintDemoKey() {
    const res = await fetch("/v1/demo/issue-key", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ owner_wallet: wallet }),
    });
    const data = await res.json();
    if (data.api_key) {
      setApiKey(data.api_key);
    }
    setConsoleOutput(JSON.stringify(data, null, 2));
  }

  async function runCanaryProbe(providerId: string) {
    const matching = models.find((m) => m.owned_by === providerId);
    const slug = matching ? matching.id : "llama-3.3-70b-free";
    const res = await fetch("/v1/audits/run", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        provider_id: providerId,
        model_slug: slug,
        auditor_wallet: wallet,
      }),
    });
    const data = await res.json();
    setConsoleOutput(JSON.stringify(data, null, 2));
    await refreshBoard();
  }

  async function simulateLeak(trapPath: string) {
    await fetch(trapPath);
    await refreshBoard();
  }

  async function runVerifiedInference() {
    const res = await fetch("/v1/chat/completions", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${apiKey}`,
      },
      body: JSON.stringify({
        model: selectedModel,
        zero_retention: true,
        messages: [{ role: "user", content: prompt }],
      }),
    });
    const body = await res.json();
    setConsoleOutput(
      JSON.stringify(
        {
          http_status: res.status,
          x_provider_id: res.headers.get("x-provider-id"),
          x_trust_score: res.headers.get("x-trust-score"),
          x_payment_required: res.headers.get("x-payment-required"),
          body,
        },
        null,
        2
      )
    );
  }

  return (
    <main style={{ maxWidth: 1180, margin: "0 auto", padding: "28px 20px 64px" }}>
      <header
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 16,
          paddingBottom: 20,
          borderBottom: "1px solid var(--border)",
        }}
      >
        <div>
          <h1 style={{ margin: 0, fontSize: 24 }}>
            VeriRoute{" "}
            <span style={{ color: "var(--muted)", fontWeight: 400 }}>
              // Shadow API Truth Board
            </span>
          </h1>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--muted)" }}>
            Open Verifiable AI Inference Marketplace &amp; x402 Compute Router on Solana
          </p>
        </div>

        <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
          <button
            onClick={connectWallet}
            style={{
              padding: "9px 14px",
              borderRadius: 10,
              border: "1px solid var(--border)",
              background: "#162036",
              color: "var(--text)",
              cursor: "pointer",
            }}
          >
            {wallet ? `${wallet.slice(0, 4)}...${wallet.slice(-4)}` : "Connect Solana Wallet"}
          </button>
          <button
            onClick={mintDemoKey}
            style={{
              padding: "9px 14px",
              borderRadius: 10,
              border: "none",
              background: "var(--green)",
              color: "#04120c",
              fontWeight: 700,
              cursor: "pointer",
            }}
          >
            1-Click Demo API Key
          </button>
        </div>
      </header>

      <div
        style={{
          display: "grid",
          gridTemplateColumns: "1.4fr 1fr",
          gap: 20,
          marginTop: 24,
        }}
      >
        <section
          style={{
            background: "var(--panel)",
            border: "1px solid var(--border)",
            borderRadius: 16,
            padding: 20,
          }}
        >
          <h2 style={{ marginTop: 0, fontSize: 17 }}>Live Provider Verification Matrix</h2>
          <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 13.5 }}>
            <thead>
              <tr style={{ color: "var(--muted)", textAlign: "left" }}>
                <th style={{ padding: "8px 6px" }}>Provider</th>
                <th style={{ padding: "8px 6px" }}>Trust</th>
                <th style={{ padding: "8px 6px" }}>Privacy Status</th>
                <th style={{ padding: "8px 6px" }}>Probe</th>
              </tr>
            </thead>
            <tbody>
              {providers.map((p) => (
                <tr key={p.provider_id} style={{ borderTop: "1px solid var(--border)" }}>
                  <td style={{ padding: "10px 6px" }}>
                    <strong>{p.name}</strong>
                    <div style={{ fontSize: 11.5, color: "var(--muted)" }}>{p.provider_id}</div>
                  </td>
                  <td style={{ padding: "10px 6px", fontFamily: "monospace", fontWeight: 700 }}>
                    {p.trust_score}/100
                  </td>
                  <td style={{ padding: "10px 6px" }}>
                    <span
                      style={{
                        color: p.canary_breached ? "var(--red)" : "var(--green)",
                        fontFamily: "monospace",
                        fontSize: 12,
                      }}
                    >
                      {p.canary_breached ? "CANARY BREACH — BANNED" : "ZERO-RETENTION HONORED"}
                    </span>
                  </td>
                  <td style={{ padding: "10px 6px" }}>
                    <button
                      onClick={() => runCanaryProbe(p.provider_id)}
                      style={{
                        padding: "6px 10px",
                        borderRadius: 8,
                        border: "1px solid var(--border)",
                        background: "#162036",
                        color: "var(--text)",
                        cursor: "pointer",
                      }}
                    >
                      Run Probe
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>

          <h3 style={{ marginTop: 24, fontSize: 15 }}>Signed Solana Audit Receipts</h3>
          {audits.map((a) => (
            <div
              key={a.audit_id}
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                padding: "8px 0",
                borderTop: "1px solid var(--border)",
                fontSize: 12.5,
                gap: 8,
              }}
            >
              <span>
                <strong>{a.provider_name}</strong> ({a.model_slug}) — FP:{" "}
                {a.fingerprint_passed ? "PASS" : "FAIL"} |{" "}
                {a.canary_breached ? "BREACHED" : "CLEAN"}
              </span>
              <span style={{ display: "flex", gap: 8 }}>
                {!a.canary_breached && (
                  <button
                    onClick={() => simulateLeak(a.canary_trap_path)}
                    style={{
                      padding: "4px 8px",
                      borderRadius: 6,
                      border: "1px solid var(--red)",
                      background: "transparent",
                      color: "var(--red)",
                      cursor: "pointer",
                    }}
                  >
                    Simulate Leak
                  </button>
                )}
                <a href={`/receipts/${a.audit_id}`}>Share Receipt</a>
              </span>
            </div>
          ))}
        </section>

        <section
          style={{
            background: "var(--panel)",
            border: "1px solid var(--border)",
            borderRadius: 16,
            padding: 20,
          }}
        >
          <h2 style={{ marginTop: 0, fontSize: 17 }}>Verified Inference &amp; x402 Playground</h2>
          <input
            value={apiKey}
            onChange={(e) => setApiKey(e.target.value)}
            placeholder="API Key (vr_demo_...)"
            style={{
              width: "100%",
              padding: 10,
              borderRadius: 8,
              border: "1px solid var(--border)",
              background: "#090f1d",
              color: "var(--text)",
              marginBottom: 10,
            }}
          />
          <select
            value={selectedModel}
            onChange={(e) => setSelectedModel(e.target.value)}
            style={{
              width: "100%",
              padding: 10,
              borderRadius: 8,
              border: "1px solid var(--border)",
              background: "#090f1d",
              color: "var(--text)",
              marginBottom: 10,
            }}
          >
            {models.map((m) => (
              <option key={`${m.owned_by}:${m.id}`} value={m.id}>
                {m.id} via {m.provider_name} (trust {m.trust_score})
              </option>
            ))}
          </select>
          <textarea
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            rows={3}
            style={{
              width: "100%",
              padding: 10,
              borderRadius: 8,
              border: "1px solid var(--border)",
              background: "#090f1d",
              color: "var(--text)",
              marginBottom: 10,
            }}
          />
          <button
            onClick={runVerifiedInference}
            style={{
              padding: "9px 14px",
              borderRadius: 10,
              border: "none",
              background: "var(--green)",
              color: "#04120c",
              fontWeight: 700,
              cursor: "pointer",
            }}
          >
            Route Verified Inference
          </button>
          <pre
            style={{
              marginTop: 14,
              background: "#060a13",
              padding: 12,
              borderRadius: 10,
              border: "1px solid var(--border)",
              overflowX: "auto",
              fontSize: 12,
            }}
          >
            {consoleOutput}
          </pre>
        </section>
      </div>

      {disclosures && (
        <footer
          style={{
            marginTop: 32,
            paddingTop: 16,
            borderTop: "1px solid var(--border)",
            fontSize: 12,
            color: "var(--muted)",
          }}
        >
          <p style={{ margin: "4px 0" }}>{disclosures.credit_terms}</p>
          <p style={{ margin: "4px 0" }}>{disclosures.verification_terms}</p>
          <p style={{ margin: "4px 0" }}>{disclosures.regulatory_terms}</p>
        </footer>
      )}
    </main>
  );
}
