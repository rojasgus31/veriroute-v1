"use client";

import React, { useCallback, useEffect, useState } from "react";

type TabKey = "overview" | "chat" | "truth" | "credits";

interface ProviderEntry {
  provider_id: string;
  name: string;
  trust_score: number;
  canary_breached: boolean;
  is_seeded: boolean;
  ready?: boolean;
}

interface ModelEntry {
  id: string;
  owned_by: string;
  provider_name: string;
  price_micros_per_million: number;
  avg_latency_ms: number;
  trust_score: number;
  supports_zero_retention: boolean;
  ready?: boolean;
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

interface ChatItem {
  role: "user" | "assistant";
  text: string;
  receipt?: string;
}

declare global {
  interface Window {
    solana?: {
      connect: () => Promise<{ publicKey: { toString: () => string } }>;
    };
  }
}

export function TruthBoardClient() {
  const [activeTab, setActiveTab] = useState<TabKey>("overview");
  const [wallet, setWallet] = useState<string | null>(null);
  const [apiKey, setApiKey] = useState<string>("");
  const [balanceUsd, setBalanceUsd] = useState<number>(0.5);
  const [pointsAccrued, setPointsAccrued] = useState<number>(0);

  const [providers, setProviders] = useState<ProviderEntry[]>([]);
  const [models, setModels] = useState<ModelEntry[]>([]);
  const [audits, setAudits] = useState<AuditEntry[]>([]);
  const [disclosures, setDisclosures] = useState<Disclosures | null>(null);

  const [selectedModel, setSelectedModel] = useState<string>("veriroute-demo-free");
  const [prompt, setPrompt] = useState<string>(
    "Explain in 2 crisp sentences how VeriRoute catches AI providers that secretly log user prompts."
  );
  const [messages, setMessages] = useState<ChatItem[]>([
    {
      role: "assistant",
      text: "Welcome to the VeriRoute Command Deck. Pick any Ready model pill above — try veriroute-demo-paid to watch live micro-USD reservation settlement and TGE points accrual, or click + Live AI Keys to stream Google Gemini 2.5 Flash.",
    },
  ]);
  const [sending, setSending] = useState<boolean>(false);

  const [keyModalOpen, setKeyModalOpen] = useState<boolean>(false);
  const [geminiKey, setGeminiKey] = useState<string>("");
  const [groqKey, setGroqKey] = useState<string>("");
  const [openrouterKey, setOpenrouterKey] = useState<string>("");

  const [regName, setRegName] = useState<string>("");
  const [regEndpoint, setRegEndpoint] = useState<string>("");
  const [regWallet, setRegWallet] = useState<string>(
    "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU"
  );
  const [regSlug, setRegSlug] = useState<string>("llama-3.3-70b");
  const [regUpstream, setRegUpstream] = useState<string>("meta-llama/Llama-3.3-70B");
  const [regPrice, setRegPrice] = useState<number>(120000);

  const [banner, setBanner] = useState<{ kind: "ok" | "warn" | "err"; text: string } | null>(
    null
  );
  const [consoleOutput, setConsoleOutput] = useState<string>(
    "// Routing headers (x-provider-id, x-trust-score, x-charged-micros) and Solana receipts appear here."
  );

  const ensureSessionKey = useCallback(
    async (forceNew: boolean, explicitWallet?: string | null) => {
      const targetWallet = explicitWallet !== undefined ? explicitWallet : wallet;
      const savedKey =
        typeof window !== "undefined" ? window.localStorage.getItem("vr_api_key") || "" : "";

      if (savedKey && !forceNew) {
        const balRes = await fetch("/v1/credits/balance", {
          headers: { Authorization: `Bearer ${savedKey}` },
        });
        if (balRes.ok) {
          const bal = await balRes.json();
          setApiKey(savedKey);
          setBalanceUsd(Number(bal.balance_usd ?? 0.5));
          setPointsAccrued(Number(bal.points_accrued ?? 0));
          return;
        }
      }

      const res = await fetch("/v1/demo/issue-key", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ owner_wallet: targetWallet }),
      });
      const data = await res.json();
      if (data.api_key) {
        setApiKey(data.api_key);
        if (typeof window !== "undefined") {
          window.localStorage.setItem("vr_api_key", data.api_key);
        }
        setBalanceUsd(Number(data.balance_usd ?? 0.5));
        setPointsAccrued(Number(data.points_accrued ?? 0));
      }
    },
    [wallet]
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

      const nextModels: ModelEntry[] = (mJson.data || [])
        .slice()
        .sort((a: ModelEntry, b: ModelEntry) => Number(Boolean(b.ready)) - Number(Boolean(a.ready)));
      setModels(nextModels);
      if (nextModels.length > 0 && !nextModels.some((m) => m.id === selectedModel)) {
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
    const savedWallet =
      typeof window !== "undefined" ? window.localStorage.getItem("vr_wallet") : null;
    if (savedWallet) {
      setWallet(savedWallet);
      setRegWallet(savedWallet);
    }
    void ensureSessionKey(false, savedWallet);
    void refreshBoard();
  }, [ensureSessionKey, refreshBoard]);

  async function connectWallet() {
    if (!window.solana) {
      setBanner({
        kind: "warn",
        text: "No Phantom or Solflare extension detected — your pre-funded $0.5000 CREDIT Devnet session is already active.",
      });
      return;
    }
    const res = await window.solana.connect();
    const pk = res.publicKey.toString();
    setWallet(pk);
    setRegWallet(pk);
    window.localStorage.setItem("vr_wallet", pk);
    await ensureSessionKey(true, pk);
    setBanner({
      kind: "ok",
      text: `Linked Solana wallet ${pk.slice(0, 6)}...${pk.slice(-4)} with $0.5000 CREDIT.`,
    });
  }

  async function saveLiveKeys() {
    const res = await fetch("/v1/admin/provider-keys", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        gemini_api_key: geminiKey.trim() || null,
        groq_api_key: groqKey.trim() || null,
        openrouter_api_key: openrouterKey.trim() || null,
      }),
    });
    const data = await res.json();
    setKeyModalOpen(false);
    await refreshBoard();
    if (data.configured?.gemini) {
      setSelectedModel("gemini-2.5-flash");
      setBanner({
        kind: "ok",
        text: "Google Gemini 2.5 Flash live key connected! Switch to Verified Chat or run a live honesty probe.",
      });
    } else {
      setBanner({ kind: "ok", text: "Runtime upstream keys updated." });
    }
  }

  async function resetDemoBoard() {
    await fetch("/v1/demo/reset-providers", { method: "POST" });
    await refreshBoard();
    setBanner({
      kind: "ok",
      text: "All seeded nodes restored to clean 94–99/100 zero-retention trust.",
    });
  }

  async function runCanaryProbe(providerId: string, providerName: string) {
    const matching = models.find((m) => m.owned_by === providerId);
    const slug = matching ? matching.id : "veriroute-demo-free";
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
    if (!res.ok) {
      setBanner({
        kind: "warn",
        text: data.error?.message || `Connect an upstream key first to probe ${providerName}.`,
      });
      return null;
    }
    await refreshBoard();
    setBanner({
      kind: data.fingerprint_passed ? "ok" : "err",
      text: data.fingerprint_passed
        ? `${providerName} verified in ${data.latency_ms} ms — Ed25519 Solana audit receipt signed!`
        : `${providerName} failed deterministic fingerprint check.`,
    });
    return data;
  }

  async function simulateLeak(trapPath: string, providerName: string) {
    await fetch(trapPath);
    await refreshBoard();
    setBanner({
      kind: "err",
      text: `CANARY BREACH DETECTED: Simulated prompt-scraper fetched honeypot URL — ${providerName} slashed to 0/100 and severed!`,
    });
  }

  async function triggerLiveBreachDemo() {
    const cleanAudit = audits.find((a) => !a.canary_breached);
    if (cleanAudit) {
      await simulateLeak(cleanAudit.canary_trap_path, cleanAudit.provider_name);
      return;
    }
    const target = providers.find((p) => (p.ready ?? true) && !p.canary_breached);
    if (!target) {
      setBanner({
        kind: "warn",
        text: "All ready nodes are already quarantined — click Restore All Nodes to replay.",
      });
      return;
    }
    const created = await runCanaryProbe(target.provider_id, target.name);
    if (created?.canary_trap_path) {
      await simulateLeak(created.canary_trap_path, target.name);
    }
  }

  async function runVerifiedInference() {
    if (!prompt.trim() || sending) return;
    const userText = prompt.trim();
    setPrompt("");
    setMessages((prev) => [...prev, { role: "user", text: userText }]);
    setSending(true);
    try {
      const res = await fetch("/v1/chat/completions", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${apiKey}`,
        },
        body: JSON.stringify({
          model: selectedModel,
          zero_retention: true,
          messages: [{ role: "user", content: userText }],
        }),
      });
      const body = await res.json();
      const routedProvider = res.headers.get("x-provider-id") || "none";
      const trustScore = res.headers.get("x-trust-score") || "-";
      const chargedMicros = Number(res.headers.get("x-charged-micros") || "0");

      setConsoleOutput(
        JSON.stringify(
          {
            http_status: res.status,
            x_provider_id: routedProvider,
            x_trust_score: trustScore,
            x_charged_micros: chargedMicros,
            body,
          },
          null,
          2
        )
      );

      if (!res.ok) {
        setMessages((prev) => [
          ...prev,
          { role: "assistant", text: `⚠ ${body.error?.message || "Routing failed"}` },
        ]);
        if (res.status === 400) setKeyModalOpen(true);
        return;
      }

      const answer = body.choices?.[0]?.message?.content || "(Empty completion)";
      const costStr =
        chargedMicros === 0
          ? "$0.0000 Free Tier"
          : `$${(chargedMicros / 1_000_000).toFixed(4)} CREDIT`;
      setMessages((prev) => [
        ...prev,
        {
          role: "assistant",
          text: answer,
          receipt: `✓ Node: ${routedProvider}  •  Trust: ${trustScore}/100  •  Zero-Retention  •  Settled: ${costStr}`,
        },
      ]);
      await ensureSessionKey(false);
    } finally {
      setSending(false);
    }
  }

  async function handleRegisterProvider(e: React.FormEvent) {
    e.preventDefault();
    const res = await fetch("/v1/providers/register", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        name: regName,
        endpoint_url: regEndpoint,
        payout_wallet: regWallet,
        model_slug: regSlug,
        upstream_model_id: regUpstream,
        price_micros_per_million: Number(regPrice),
        supports_zero_retention: true,
      }),
    });
    const data = await res.json();
    if (!res.ok) {
      setBanner({
        kind: "err",
        text: `GPU Registration Blocked: ${data.error?.message || "SSRF validation failed"}`,
      });
      return;
    }
    setBanner({
      kind: "ok",
      text: `${regName} passed SSRF validation and entered the Routing Pulse Visualizer at 85/100 trust.`,
    });
    setRegName("");
    setRegEndpoint("");
    await refreshBoard();
    setActiveTab("overview");
  }

  const healthyNodes = providers.filter((p) => !p.canary_breached && p.trust_score >= 50);
  const avgTrust =
    healthyNodes.length > 0
      ? Math.round(healthyNodes.reduce((sum, p) => sum + p.trust_score, 0) / healthyNodes.length)
      : 0;
  const visibleLanes = providers.slice(0, 5);
  const svgHeight = Math.max(290, visibleLanes.length * 60 + 54);
  const midY = Math.round(svgHeight / 2);

  return (
    <main style={{ maxWidth: 1320, margin: "0 auto", padding: "18px 24px 72px" }}>
      {/* Top Command Bar */}
      <header
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 14,
          padding: "12px 16px",
          background: "rgba(11, 16, 27, 0.88)",
          border: "1px solid var(--border)",
          borderRadius: 16,
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
          <div
            style={{
              width: 36,
              height: 36,
              borderRadius: 10,
              background: "linear-gradient(145deg, #00FFA3 0%, #059669 100%)",
              color: "#03140D",
              fontWeight: 900,
              fontSize: 17,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            V
          </div>
          <div>
            <div style={{ fontWeight: 700, fontSize: 16 }}>VeriRoute</div>
            <div style={{ fontSize: 11.5, color: "var(--muted)" }}>
              Solana Verifiable AI Command Deck
            </div>
          </div>
        </div>

        <nav
          style={{
            display: "inline-flex",
            gap: 4,
            padding: 4,
            background: "#070B12",
            border: "1px solid var(--border)",
            borderRadius: 12,
            flexWrap: "wrap",
          }}
        >
          {(
            [
              ["overview", "Overview"],
              ["chat", "Verified Chat"],
              ["truth", "Truth Board"],
              ["credits", "Credits & List GPU"],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              onClick={() => setActiveTab(id)}
              style={{
                padding: "7px 13px",
                borderRadius: 9,
                border: activeTab === id ? "1px solid rgba(0,255,163,0.34)" : "1px solid transparent",
                background: activeTab === id ? "var(--panel-2)" : "transparent",
                color: activeTab === id ? "var(--emerald)" : "var(--muted)",
                fontSize: 12.5,
                fontWeight: 600,
                cursor: "pointer",
              }}
            >
              {label}
            </button>
          ))}
        </nav>

        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          <div
            style={{
              padding: "7px 12px",
              borderRadius: 10,
              background: "#070B12",
              border: "1px solid var(--border)",
              fontFamily: "var(--mono)",
              fontSize: 12,
            }}
          >
            <span style={{ color: "var(--emerald)", fontWeight: 700 }}>
              ${balanceUsd.toFixed(4)} CREDIT
            </span>{" "}
            •{" "}
            <span style={{ color: "var(--cyan)", fontWeight: 700 }}>{pointsAccrued} PTS</span>
          </div>
          <button
            onClick={() => setKeyModalOpen(true)}
            style={{
              padding: "8px 13px",
              borderRadius: 10,
              border: "1px solid rgba(56,189,248,0.36)",
              background: "var(--cyan-dim)",
              color: "var(--cyan)",
              fontWeight: 600,
              fontSize: 12.5,
              cursor: "pointer",
            }}
          >
            + Live AI Keys
          </button>
          <button
            onClick={connectWallet}
            style={{
              padding: "8px 13px",
              borderRadius: 10,
              border: "none",
              background: "var(--emerald)",
              color: "#03150E",
              fontWeight: 700,
              fontSize: 12.5,
              cursor: "pointer",
            }}
          >
            {wallet ? `${wallet.slice(0, 4)}...${wallet.slice(-4)}` : "Connect Wallet"}
          </button>
        </div>
      </header>

      {banner && (
        <div
          style={{
            marginTop: 14,
            padding: "12px 16px",
            borderRadius: 12,
            fontSize: 13,
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            background:
              banner.kind === "ok"
                ? "var(--emerald-dim)"
                : banner.kind === "warn"
                ? "var(--amber-dim)"
                : "var(--crimson-dim)",
            border: `1px solid ${
              banner.kind === "ok"
                ? "var(--emerald)"
                : banner.kind === "warn"
                ? "var(--amber)"
                : "var(--crimson)"
            }`,
          }}
        >
          <span>{banner.text}</span>
          <button
            onClick={() => setBanner(null)}
            style={{
              background: "transparent",
              border: "1px solid var(--border)",
              color: "var(--text)",
              borderRadius: 8,
              padding: "4px 10px",
              cursor: "pointer",
            }}
          >
            Dismiss
          </button>
        </div>
      )}

      {keyModalOpen && (
        <div
          style={{
            position: "fixed",
            inset: 0,
            zIndex: 80,
            background: "rgba(3,6,12,0.78)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            padding: 20,
          }}
        >
          <div
            style={{
              width: "100%",
              maxWidth: 560,
              background: "var(--panel)",
              border: "1px solid var(--border-strong)",
              borderRadius: 18,
              padding: 24,
            }}
          >
            <h2 style={{ margin: "0 0 8px", fontSize: 19 }}>Connect Live Upstream AI Keys</h2>
            <p style={{ margin: "0 0 14px", fontSize: 13, color: "var(--muted)" }}>
              Hot-load your free Google AI Studio or Groq key in memory without restarting Terminal.
            </p>
            <div style={{ display: "grid", gap: 10 }}>
              <input
                type="password"
                value={geminiKey}
                onChange={(e) => setGeminiKey(e.target.value)}
                placeholder="Google Gemini Key (AIzaSy...)"
                style={{
                  padding: 10,
                  borderRadius: 10,
                  border: "1px solid var(--border)",
                  background: "#060A12",
                  color: "var(--text)",
                }}
              />
              <input
                type="password"
                value={groqKey}
                onChange={(e) => setGroqKey(e.target.value)}
                placeholder="Groq Key (gsk_...)"
                style={{
                  padding: 10,
                  borderRadius: 10,
                  border: "1px solid var(--border)",
                  background: "#060A12",
                  color: "var(--text)",
                }}
              />
              <input
                type="password"
                value={openrouterKey}
                onChange={(e) => setOpenrouterKey(e.target.value)}
                placeholder="OpenRouter Key (sk-or-...)"
                style={{
                  padding: 10,
                  borderRadius: 10,
                  border: "1px solid var(--border)",
                  background: "#060A12",
                  color: "var(--text)",
                }}
              />
              <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, marginTop: 6 }}>
                <button
                  onClick={() => setKeyModalOpen(false)}
                  style={{
                    padding: "8px 14px",
                    borderRadius: 10,
                    border: "1px solid var(--border)",
                    background: "var(--panel-2)",
                    color: "var(--text)",
                    cursor: "pointer",
                  }}
                >
                  Cancel
                </button>
                <button
                  onClick={saveLiveKeys}
                  style={{
                    padding: "8px 16px",
                    borderRadius: 10,
                    border: "none",
                    background: "var(--emerald)",
                    color: "#03150E",
                    fontWeight: 700,
                    cursor: "pointer",
                  }}
                >
                  Save &amp; Activate
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* TAB 1: OVERVIEW + LIVE ROUTING PULSE VISUALIZER */}
      {activeTab === "overview" && (
        <section style={{ marginTop: 22 }}>
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fit, minmax(320px, 1fr))",
              gap: 18,
            }}
          >
            <div
              style={{
                background: "var(--panel)",
                border: "1px solid var(--border)",
                borderRadius: 18,
                padding: 22,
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
                Solana Verifiable Inference Protocol
              </div>
              <h1 style={{ fontSize: 32, lineHeight: 1.14, margin: "0 0 12px", fontWeight: 800 }}>
                Zero-Retention AI Routing, Cryptographically Attested.
              </h1>
              <p style={{ color: "var(--muted)", fontSize: 14, margin: "0 0 18px" }}>
                Honest GPU providers earn micro-USD settlements on Solana; prompt-logging scrapers
                are caught by single-use canary traps and slashed to 0/100 in real time.
              </p>
              <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
                <button
                  onClick={() => setActiveTab("chat")}
                  style={{
                    padding: "9px 16px",
                    borderRadius: 10,
                    border: "none",
                    background: "var(--emerald)",
                    color: "#03150E",
                    fontWeight: 700,
                    cursor: "pointer",
                  }}
                >
                  Open Verified Chat Studio →
                </button>
                <button
                  onClick={() => setActiveTab("truth")}
                  style={{
                    padding: "9px 14px",
                    borderRadius: 10,
                    border: "1px solid var(--border)",
                    background: "var(--panel-2)",
                    color: "var(--text)",
                    cursor: "pointer",
                  }}
                >
                  Shadow API Truth Board
                </button>
              </div>
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
              <div
                style={{
                  background: "#070B12",
                  border: "1px solid var(--border)",
                  borderRadius: 14,
                  padding: 16,
                }}
              >
                <div style={{ fontSize: 11, color: "var(--muted)", fontFamily: "var(--mono)" }}>
                  ACTIVE ROUTABLE NODES
                </div>
                <div
                  style={{
                    fontSize: 26,
                    fontWeight: 800,
                    color: "var(--emerald)",
                    fontFamily: "var(--mono)",
                    marginTop: 6,
                  }}
                >
                  {healthyNodes.length} / {providers.length}
                </div>
              </div>
              <div
                style={{
                  background: "#070B12",
                  border: "1px solid var(--border)",
                  borderRadius: 14,
                  padding: 16,
                }}
              >
                <div style={{ fontSize: 11, color: "var(--muted)", fontFamily: "var(--mono)" }}>
                  NETWORK TRUST INDEX
                </div>
                <div
                  style={{
                    fontSize: 26,
                    fontWeight: 800,
                    fontFamily: "var(--mono)",
                    marginTop: 6,
                  }}
                >
                  {avgTrust}/100
                </div>
              </div>
              <div
                style={{
                  background: "#070B12",
                  border: "1px solid var(--border)",
                  borderRadius: 14,
                  padding: 16,
                }}
              >
                <div style={{ fontSize: 11, color: "var(--muted)", fontFamily: "var(--mono)" }}>
                  SIGNED SOLANA RECEIPTS
                </div>
                <div
                  style={{
                    fontSize: 26,
                    fontWeight: 800,
                    color: "var(--cyan)",
                    fontFamily: "var(--mono)",
                    marginTop: 6,
                  }}
                >
                  {audits.length}
                </div>
              </div>
              <div
                style={{
                  background: "#070B12",
                  border: "1px solid var(--border)",
                  borderRadius: 14,
                  padding: 16,
                }}
              >
                <div style={{ fontSize: 11, color: "var(--muted)", fontFamily: "var(--mono)" }}>
                  SETTLEMENT RAIL
                </div>
                <div
                  style={{
                    fontSize: 22,
                    fontWeight: 800,
                    fontFamily: "var(--mono)",
                    marginTop: 6,
                  }}
                >
                  x402 + $CREDIT
                </div>
              </div>
            </div>
          </div>

          <div
            data-diagram="routing-pulse"
            style={{
              marginTop: 18,
              background: "var(--panel)",
              border: "1px solid var(--border)",
              borderRadius: 18,
              padding: 20,
            }}
          >
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                flexWrap: "wrap",
                gap: 12,
                marginBottom: 14,
              }}
            >
              <h2 style={{ margin: 0, fontSize: 18 }}>Live Routing Pulse Visualizer</h2>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <button
                  onClick={triggerLiveBreachDemo}
                  style={{
                    padding: "8px 13px",
                    borderRadius: 10,
                    border: "1px solid rgba(255,59,92,0.4)",
                    background: "var(--crimson-dim)",
                    color: "var(--crimson)",
                    fontWeight: 600,
                    fontSize: 12.5,
                    cursor: "pointer",
                  }}
                >
                  Simulate Live Privacy Breach
                </button>
                <button
                  onClick={resetDemoBoard}
                  style={{
                    padding: "8px 13px",
                    borderRadius: 10,
                    border: "1px solid var(--border)",
                    background: "var(--panel-2)",
                    color: "var(--text)",
                    fontSize: 12.5,
                    cursor: "pointer",
                  }}
                >
                  Restore All Nodes
                </button>
              </div>
            </div>

            <div
              style={{
                background: "#050811",
                border: "1px solid var(--border)",
                borderRadius: 14,
                padding: 8,
                overflowX: "auto",
              }}
            >
              <svg
                viewBox={`0 0 980 ${svgHeight}`}
                width="100%"
                height={svgHeight}
                role="img"
                aria-label="Live Routing Pulse Visualizer"
              >
                <path
                  d={`M 165 ${midY} L 215 ${midY}`}
                  fill="none"
                  stroke="#00FFA3"
                  strokeWidth={2.2}
                  className="pulse-line"
                />
                {visibleLanes.map((p, idx) => {
                  const laneY = 48 + idx * 60;
                  const breached = p.canary_breached;
                  const ready = p.ready ?? true;
                  const stroke = breached ? "#FF3B5C" : ready ? "#00FFA3" : "#F59E0B";
                  const cls = !breached && ready ? "pulse-line" : undefined;
                  return (
                    <g key={p.provider_id}>
                      <path
                        d={`M 350 ${midY} C 420 ${midY}, 425 ${laneY}, 495 ${laneY}`}
                        fill="none"
                        stroke={stroke}
                        strokeWidth={2}
                        strokeDasharray={breached ? "5 7" : undefined}
                        className={cls}
                      />
                      {!breached ? (
                        <path
                          d={`M 715 ${laneY} C 765 ${laneY}, 770 ${midY}, 820 ${midY}`}
                          fill="none"
                          stroke={stroke}
                          strokeWidth={1.8}
                          className={cls}
                        />
                      ) : (
                        <text
                          x={730}
                          y={laneY + 4}
                          fill="#FF3B5C"
                          fontFamily="monospace"
                          fontSize={12}
                          fontWeight={700}
                        >
                          ✕ SEVERED
                        </text>
                      )}
                      <g transform={`translate(495, ${laneY - 22})`}>
                        <rect
                          width={220}
                          height={44}
                          rx={10}
                          fill="#0B101B"
                          stroke={stroke}
                          strokeWidth={1.4}
                        />
                        <text
                          x={12}
                          y={18}
                          fill="#F8FAFC"
                          fontFamily="sans-serif"
                          fontSize={12.5}
                          fontWeight={700}
                        >
                          {p.name.slice(0, 25)}
                        </text>
                        <text
                          x={12}
                          y={34}
                          fill={stroke}
                          fontFamily="monospace"
                          fontSize={10.5}
                          fontWeight={700}
                        >
                          {breached
                            ? "QUARANTINED • 0/100"
                            : ready
                            ? `VERIFIED • ${p.trust_score}/100`
                            : `STANDBY • ${p.trust_score}/100`}
                        </text>
                      </g>
                    </g>
                  );
                })}
                <g transform={`translate(18, ${midY - 34})`}>
                  <rect width={147} height={68} rx={12} fill="#0B101B" stroke="#1C283E" strokeWidth={1.5} />
                  <text x={14} y={27} fill="#00FFA3" fontFamily="monospace" fontSize={10.5} fontWeight={700}>
                    CLIENT REQUEST
                  </text>
                  <text x={14} y={46} fill="#F8FAFC" fontFamily="sans-serif" fontSize={12.5} fontWeight={700}>
                    Prompt + Canary
                  </text>
                </g>
                <g transform={`translate(215, ${midY - 38})`}>
                  <rect width={135} height={76} rx={14} fill="#101827" stroke="#00FFA3" strokeWidth={1.8} />
                  <text x={14} y={29} fill="#00FFA3" fontFamily="monospace" fontSize={10.5} fontWeight={700}>
                    x402 ENGINE
                  </text>
                  <text x={14} y={48} fill="#F8FAFC" fontFamily="sans-serif" fontSize={13} fontWeight={800}>
                    VeriRoute
                  </text>
                  <text x={14} y={64} fill="#8B9BB4" fontFamily="monospace" fontSize={10}>
                    Trust Router
                  </text>
                </g>
                <g transform={`translate(820, ${midY - 36})`}>
                  <rect width={144} height={72} rx={12} fill="#0B101B" stroke="#38BDF8" strokeWidth={1.6} />
                  <text x={13} y={27} fill="#38BDF8" fontFamily="monospace" fontSize={10.5} fontWeight={700}>
                    SOLANA ATTEST
                  </text>
                  <text x={13} y={46} fill="#F8FAFC" fontFamily="sans-serif" fontSize={12.5} fontWeight={700}>
                    Ed25519 Receipt
                  </text>
                  <text x={13} y={61} fill="#8B9BB4" fontFamily="monospace" fontSize={10}>
                    $CREDIT Settled
                  </text>
                </g>
              </svg>
            </div>
          </div>
        </section>
      )}

      {/* TAB 2: VERIFIED CHAT */}
      {activeTab === "chat" && (
        <section
          style={{
            marginTop: 22,
            background: "var(--panel)",
            border: "1px solid var(--border)",
            borderRadius: 18,
            padding: 22,
          }}
        >
          <h2 style={{ margin: "0 0 12px", fontSize: 19 }}>Verified AI Chat Studio</h2>
          <div style={{ display: "flex", gap: 8, overflowX: "auto", paddingBottom: 10 }}>
            {models.map((m) => (
              <button
                key={`${m.owned_by}:${m.id}`}
                onClick={() => {
                  setSelectedModel(m.id);
                  if (m.ready === false) setKeyModalOpen(true);
                }}
                style={{
                  flex: "0 0 auto",
                  padding: "9px 13px",
                  borderRadius: 12,
                  background: selectedModel === m.id ? "var(--emerald-dim)" : "#070B12",
                  border:
                    selectedModel === m.id ? "1px solid var(--emerald)" : "1px solid var(--border)",
                  color: "var(--text)",
                  textAlign: "left",
                  cursor: "pointer",
                }}
              >
                <div style={{ fontWeight: 700, fontSize: 12.5 }}>{m.id}</div>
                <div style={{ fontSize: 11, color: "var(--muted)", fontFamily: "var(--mono)" }}>
                  {m.provider_name} • T:{m.trust_score}
                </div>
              </button>
            ))}
          </div>

          <div
            style={{
              height: 380,
              overflowY: "auto",
              background: "#060912",
              border: "1px solid var(--border)",
              borderRadius: 14,
              padding: 16,
              display: "flex",
              flexDirection: "column",
              gap: 12,
              margin: "10px 0 14px",
            }}
          >
            {messages.map((m, idx) => (
              <div
                key={idx}
                style={{
                  alignSelf: m.role === "user" ? "flex-end" : "flex-start",
                  maxWidth: "85%",
                  background:
                    m.role === "user"
                      ? "linear-gradient(135deg, rgba(0,255,163,0.16), rgba(56,189,248,0.14))"
                      : "var(--panel-2)",
                  border:
                    m.role === "user"
                      ? "1px solid rgba(0,255,163,0.35)"
                      : "1px solid var(--border)",
                  padding: "11px 15px",
                  borderRadius: 14,
                  fontSize: 14,
                  whiteSpace: "pre-wrap",
                }}
              >
                {m.text}
                {m.receipt && (
                  <div
                    style={{
                      marginTop: 8,
                      paddingTop: 7,
                      borderTop: "1px solid var(--border)",
                      fontFamily: "var(--mono)",
                      fontSize: 11.5,
                      color: "var(--emerald)",
                    }}
                  >
                    {m.receipt}
                  </div>
                )}
              </div>
            ))}
          </div>

          <div style={{ display: "flex", gap: 10 }}>
            <input
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void runVerifiedInference();
              }}
              placeholder="Send a zero-retention prompt..."
              style={{
                flex: 1,
                padding: "10px 12px",
                borderRadius: 10,
                border: "1px solid var(--border)",
                background: "#060A12",
                color: "var(--text)",
              }}
            />
            <button
              onClick={runVerifiedInference}
              disabled={sending}
              style={{
                padding: "10px 20px",
                borderRadius: 10,
                border: "none",
                background: "var(--emerald)",
                color: "#03150E",
                fontWeight: 700,
                cursor: "pointer",
              }}
            >
              {sending ? "Routing..." : "Route Prompt →"}
            </button>
          </div>

          <pre
            style={{
              marginTop: 14,
              background: "#050811",
              border: "1px solid var(--border)",
              borderRadius: 12,
              padding: 12,
              overflowX: "auto",
              fontSize: 11.5,
              fontFamily: "var(--mono)",
            }}
          >
            {consoleOutput}
          </pre>
        </section>
      )}

      {/* TAB 3: SHADOW API TRUTH BOARD */}
      {activeTab === "truth" && (
        <section
          style={{
            marginTop: 22,
            background: "var(--panel)",
            border: "1px solid var(--border)",
            borderRadius: 18,
            padding: 22,
          }}
        >
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <h2 style={{ margin: 0, fontSize: 20 }}>Shadow API Truth Board</h2>
            <button
              onClick={resetDemoBoard}
              style={{
                padding: "8px 14px",
                borderRadius: 10,
                border: "1px solid var(--border)",
                background: "var(--panel-2)",
                color: "var(--text)",
                cursor: "pointer",
              }}
            >
              Reset Demo Scores
            </button>
          </div>

          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fit, minmax(290px, 1fr))",
              gap: 14,
              marginTop: 14,
            }}
          >
            {providers.map((p) => (
              <div
                key={p.provider_id}
                style={{
                  background: "#070B12",
                  border: `1px solid ${p.canary_breached ? "var(--crimson)" : "var(--border)"}`,
                  borderRadius: 14,
                  padding: 16,
                  display: "flex",
                  flexDirection: "column",
                  justifyContent: "space-between",
                  gap: 12,
                }}
              >
                <div>
                  <div style={{ display: "flex", justifyContent: "space-between" }}>
                    <strong>{p.name}</strong>
                    <span style={{ fontFamily: "var(--mono)", fontWeight: 800 }}>
                      {p.trust_score}/100
                    </span>
                  </div>
                  <div style={{ fontSize: 12, color: "var(--muted)", marginTop: 4 }}>
                    {p.canary_breached
                      ? "QUARANTINED — Prompt Scraper"
                      : (p.ready ?? true)
                      ? "ZERO-RETENTION READY"
                      : "NEEDS UPSTREAM KEY"}
                  </div>
                </div>
                <div style={{ display: "flex", justifyContent: "flex-end" }}>
                  {p.canary_breached ? (
                    <button
                      onClick={resetDemoBoard}
                      style={{
                        padding: "7px 12px",
                        borderRadius: 8,
                        border: "1px solid var(--border)",
                        background: "var(--panel-2)",
                        color: "var(--text)",
                        cursor: "pointer",
                      }}
                    >
                      Restore Node
                    </button>
                  ) : (
                    <button
                      onClick={() => runCanaryProbe(p.provider_id, p.name)}
                      style={{
                        padding: "7px 12px",
                        borderRadius: 8,
                        border: "none",
                        background: "var(--emerald)",
                        color: "#03150E",
                        fontWeight: 700,
                        cursor: "pointer",
                      }}
                    >
                      Test Honesty
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>

          <h3 style={{ marginTop: 26, fontSize: 17 }}>Signed Solana Audit Receipts</h3>
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fit, minmax(340px, 1fr))",
              gap: 16,
              marginTop: 12,
            }}
          >
            {audits.map((a) => (
              <div
                key={a.audit_id}
                style={{
                  background: "#070B12",
                  border: "1px solid var(--border)",
                  borderRadius: 14,
                  padding: 12,
                }}
              >
                <img
                  src={`/v1/receipts/${encodeURIComponent(a.audit_id)}/og.svg?t=${
                    a.canary_breached ? 1 : 0
                  }`}
                  alt={`Audit receipt for ${a.provider_name}`}
                  style={{
                    width: "100%",
                    height: "auto",
                    borderRadius: 10,
                    border: "1px solid var(--border)",
                    marginBottom: 10,
                  }}
                />
                <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                  <span style={{ fontSize: 12, color: "var(--muted)", fontFamily: "var(--mono)" }}>
                    {a.model_slug} • {a.latency_ms} ms
                  </span>
                  {!a.canary_breached && (
                    <button
                      onClick={() => simulateLeak(a.canary_trap_path, a.provider_name)}
                      style={{
                        padding: "5px 10px",
                        borderRadius: 8,
                        border: "1px solid var(--crimson)",
                        background: "var(--crimson-dim)",
                        color: "var(--crimson)",
                        fontSize: 12,
                        cursor: "pointer",
                      }}
                    >
                      Simulate Privacy Leak
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* TAB 4: CREDITS & LIST GPU */}
      {activeTab === "credits" && (
        <section
          style={{
            marginTop: 22,
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(340px, 1fr))",
            gap: 18,
          }}
        >
          <div
            style={{
              background: "var(--panel)",
              border: "1px solid var(--border)",
              borderRadius: 18,
              padding: 22,
            }}
          >
            <h2 style={{ margin: "0 0 8px", fontSize: 19 }}>$CREDIT Vault &amp; MCP Key</h2>
            <p style={{ fontSize: 13, color: "var(--muted)", margin: "0 0 16px" }}>
              Balance: <strong>${balanceUsd.toFixed(4)} CREDIT</strong> • Accrued:{" "}
              <strong>{pointsAccrued} PTS</strong>
            </p>
            <input
              readOnly
              value={apiKey}
              style={{
                width: "100%",
                padding: 10,
                borderRadius: 10,
                border: "1px solid var(--border)",
                background: "#060A12",
                color: "var(--text)",
                fontFamily: "var(--mono)",
                fontSize: 12,
                marginBottom: 12,
              }}
            />
            <a
              href="/api/actions/topup"
              target="_blank"
              rel="noreferrer"
              style={{
                display: "inline-block",
                padding: "9px 16px",
                borderRadius: 10,
                background: "var(--emerald)",
                color: "#03150E",
                fontWeight: 700,
                fontSize: 12.5,
              }}
            >
              Inspect Solana Blink Top-Up Spec
            </a>
          </div>

          <div
            style={{
              background: "var(--panel)",
              border: "1px solid var(--border)",
              borderRadius: 18,
              padding: 22,
            }}
          >
            <h2 style={{ margin: "0 0 8px", fontSize: 19 }}>Onboard External GPU Provider</h2>
            <form onSubmit={handleRegisterProvider} style={{ display: "grid", gap: 10 }}>
              <input
                required
                value={regName}
                onChange={(e) => setRegName(e.target.value)}
                placeholder="Provider Name (e.g. Solana H200 DePIN Cluster)"
                style={{
                  padding: 10,
                  borderRadius: 10,
                  border: "1px solid var(--border)",
                  background: "#060A12",
                  color: "var(--text)",
                }}
              />
              <input
                required
                value={regEndpoint}
                onChange={(e) => setRegEndpoint(e.target.value)}
                placeholder="Enter public HTTPS /v1 endpoint"
                style={{
                  padding: 10,
                  borderRadius: 10,
                  border: "1px solid var(--border)",
                  background: "#060A12",
                  color: "var(--text)",
                }}
              />
              <input
                required
                value={regWallet}
                onChange={(e) => setRegWallet(e.target.value)}
                placeholder="Solana Payout Wallet"
                style={{
                  padding: 10,
                  borderRadius: 10,
                  border: "1px solid var(--border)",
                  background: "#060A12",
                  color: "var(--text)",
                }}
              />
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
                <input
                  required
                  value={regSlug}
                  onChange={(e) => setRegSlug(e.target.value)}
                  style={{
                    padding: 10,
                    borderRadius: 10,
                    border: "1px solid var(--border)",
                    background: "#060A12",
                    color: "var(--text)",
                  }}
                />
                <input
                  required
                  value={regUpstream}
                  onChange={(e) => setRegUpstream(e.target.value)}
                  style={{
                    padding: 10,
                    borderRadius: 10,
                    border: "1px solid var(--border)",
                    background: "#060A12",
                    color: "var(--text)",
                  }}
                />
                <input
                  type="number"
                  min={0}
                  required
                  value={regPrice}
                  onChange={(e) => setRegPrice(Number(e.target.value))}
                  style={{
                    padding: 10,
                    borderRadius: 10,
                    border: "1px solid var(--border)",
                    background: "#060A12",
                    color: "var(--text)",
                  }}
                />
              </div>
              <button
                type="submit"
                style={{
                  padding: "10px 18px",
                  borderRadius: 10,
                  border: "none",
                  background: "var(--emerald)",
                  color: "#03150E",
                  fontWeight: 700,
                  cursor: "pointer",
                }}
              >
                Register GPU Node &amp; Verify
              </button>
            </form>
          </div>
        </section>
      )}

      {disclosures && (
        <footer
          style={{
            marginTop: 40,
            paddingTop: 18,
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
