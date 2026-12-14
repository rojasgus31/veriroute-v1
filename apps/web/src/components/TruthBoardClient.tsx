"use client";

import React, { useCallback, useEffect, useState } from "react";
import { SunRouteLogo } from "@/components/SunRouteLogo";
import {
  connectSolanaBrowserWallet,
  grantTestnetSandboxCredit,
  settleManualUsdcSignature,
  topUpWithDevnetUsdc,
} from "@/lib/solanaDevnetTopup";

type ViewKey = "chat" | "truth" | "gpu" | "credits";

interface ProviderEntry {
  provider_id: string;
  name: string;
  trust_score: number;
  canary_breached: boolean;
  is_seeded: boolean;
  ready?: boolean;
  payout_wallet?: string | null;
  model_creator_wallet?: string | null;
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
}

interface RoyaltyEntry {
  wallet_address: string;
  role: string;
  earned_micros: number;
  earned_usd: number;
  settled_requests: number;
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

const VIEW_TITLES: Record<ViewKey, string> = {
  chat: "Verified Zero-Retention Chat",
  truth: "Shadow API Truth Board & Creator Royalties",
  gpu: "Onboard External GPU Provider & Model Author",
  credits: "USDC Vault & Developer MCP",
};

export function TruthBoardClient() {
  const [view, setView] = useState<ViewKey>("chat");
  const [wallet, setWallet] = useState<string | null>(null);
  const [apiKey, setApiKey] = useState<string>("");
  const [balanceUsd, setBalanceUsd] = useState<number>(0.5);
  const [pointsAccrued, setPointsAccrued] = useState<number>(0);

  const [providers, setProviders] = useState<ProviderEntry[]>([]);
  const [models, setModels] = useState<ModelEntry[]>([]);
  const [audits, setAudits] = useState<AuditEntry[]>([]);
  const [royalties, setRoyalties] = useState<RoyaltyEntry[]>([]);
  const [disclosures, setDisclosures] = useState<Disclosures | null>(null);

  const [selectedModel, setSelectedModel] = useState<string>("sunroute-demo-free");
  const [prompt, setPrompt] = useState<string>(
    "Explain in 2 crisp sentences how SunRoute catches AI providers that secretly log user prompts."
  );
  const [messages, setMessages] = useState<ChatItem[]>([
    {
      role: "assistant",
      text: "Pick any Ready model above and send a prompt. Select sunroute-demo-paid to watch real-time 3-way micro-USD settlement (GPU host + 5% open-weight model creator royalty + 3% $SUNR burn treasury) and Ed25519 receipts accrue, or click + Live AI Keys on the left rail to paste a free Google AI Studio key.",
    },
  ]);
  const [sending, setSending] = useState<boolean>(false);

  const [keyModalOpen, setKeyModalOpen] = useState<boolean>(false);
  const [geminiKey, setGeminiKey] = useState<string>("");
  const [groqKey, setGroqKey] = useState<string>("");
  const [openrouterKey, setOpenrouterKey] = useState<string>("");
  const [adminToken, setAdminToken] = useState<string>("");

  const [regName, setRegName] = useState<string>("");
  const [regEndpoint, setRegEndpoint] = useState<string>("");
  const [regWallet, setRegWallet] = useState<string>(
    "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU"
  );
  const [regCreatorWallet, setRegCreatorWallet] = useState<string>("");
  const [regSlug, setRegSlug] = useState<string>("sunroute-solana-alpha-9b");
  const [regUpstream, setRegUpstream] = useState<string>("sunroute/solana-alpha-9b");
  const [regPrice, setRegPrice] = useState<number>(120000);

  const [banner, setBanner] = useState<{
    kind: "ok" | "warn" | "err";
    text: string;
    linkUrl?: string;
    linkLabel?: string;
  } | null>(null);
  const [toppingUp, setToppingUp] = useState<boolean>(false);
  const [manualTxSig, setManualTxSig] = useState<string>("");
  const [consoleOutput, setConsoleOutput] = useState<string>(
    "// x-provider-id, x-trust-score, x-charged-micros, x-creator-royalty-micros, and x-sunroute-receipt-sig appear here."
  );

  function switchView(next: ViewKey) {
    setView(next);
    if (typeof window !== "undefined") {
      window.history.replaceState(null, "", `#${next}`);
    }
  }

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
      const [mRes, lbRes, aRes, rRes] = await Promise.all([
        fetch("/v1/models"),
        fetch("/v1/providers/leaderboard"),
        fetch("/v1/audits"),
        fetch("/v1/royalties/leaderboard").catch(() => null),
      ]);
      const mJson = await mRes.json();
      const lbJson = await lbRes.json();
      const aJson = await aRes.json();
      const rJson = rRes && rRes.ok ? await rRes.json() : { earnings: [] };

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
      setRoyalties(rJson.earnings || []);
    } catch (err) {
      setConsoleOutput(`Gateway connection error: ${String(err)}`);
    }
  }, [selectedModel]);

  useEffect(() => {
    if (typeof window !== "undefined") {
      const hash = window.location.hash.replace("#", "") as ViewKey;
      if (hash && hash in VIEW_TITLES) setView(hash);
      const savedWallet = window.localStorage.getItem("vr_wallet");
      if (savedWallet) {
        setWallet(savedWallet);
        setRegWallet(savedWallet);
      }
      void ensureSessionKey(false, savedWallet);
    }
    void refreshBoard();
  }, [ensureSessionKey, refreshBoard]);

  async function connectWallet() {
    try {
      const pk = await connectSolanaBrowserWallet();
      setWallet(pk);
      setRegWallet(pk);
      window.localStorage.setItem("vr_wallet", pk);
      await ensureSessionKey(false, pk);
      setBanner({ kind: "ok", text: `Connected Devnet wallet ${pk.slice(0, 6)}...${pk.slice(-4)}.` });
    } catch {
      setBanner({
        kind: "warn",
        text: "No Phantom or Solflare extension detected — your $0.5000 Devnet USDC session is already active.",
      });
    }
  }

  async function handlePhantomDevnetTopup(amountUsd: number) {
    if (!apiKey || toppingUp) return;
    setToppingUp(true);
    try {
      const result = await topUpWithDevnetUsdc({
        apiKey,
        amountUsd,
        preferredWallet: wallet,
      });
      setWallet(result.payerWallet);
      setRegWallet(result.payerWallet);
      if (typeof window !== "undefined") {
        window.localStorage.setItem("vr_wallet", result.payerWallet);
      }
      await ensureSessionKey(false, result.payerWallet);
      setBanner({
        kind: "ok",
        text: `Confirmed +${result.creditedUsd.toFixed(2)} Devnet USDC on Solana (new balance: $${result.newBalanceUsd.toFixed(4)} USDC).`,
        linkUrl: result.explorerUrl,
        linkLabel: "View on Solana Explorer",
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setBanner({ kind: "warn", text: msg });
    } finally {
      setToppingUp(false);
    }
  }

  async function handleSandboxCreditGrant() {
    if (!apiKey || toppingUp) return;
    setToppingUp(true);
    try {
      const res = await grantTestnetSandboxCredit({ apiKey, amountUsd: 2 });
      await ensureSessionKey(false, wallet);
      setBanner({
        kind: "ok",
        text: `Added +$${res.creditedUsd.toFixed(2)} Testnet USDC sandbox balance (new balance: $${res.newBalanceUsd.toFixed(4)} USDC).`,
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setBanner({ kind: "err", text: msg });
    } finally {
      setToppingUp(false);
    }
  }

  async function handleManualSigVerify(e: React.FormEvent) {
    e.preventDefault();
    if (!apiKey || !manualTxSig.trim() || toppingUp) return;
    setToppingUp(true);
    try {
      const result = await settleManualUsdcSignature({ apiKey, txSignature: manualTxSig });
      setManualTxSig("");
      await ensureSessionKey(false, wallet);
      setBanner({
        kind: "ok",
        text: `Verified +${result.creditedUsd.toFixed(2)} Devnet USDC transfer on-chain.`,
        linkUrl: result.explorerUrl,
        linkLabel: "View on Solana Explorer",
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setBanner({ kind: "err", text: msg });
    } finally {
      setToppingUp(false);
    }
  }

  async function saveLiveKeys() {
    const headers: Record<string, string> = { "Content-Type": "application/json" };
    if (adminToken.trim()) {
      headers["x-admin-token"] = adminToken.trim();
    }
    const res = await fetch("/v1/admin/provider-keys", {
      method: "POST",
      headers,
      body: JSON.stringify({
        gemini_api_key: geminiKey.trim() || null,
        groq_api_key: groqKey.trim() || null,
        openrouter_api_key: openrouterKey.trim() || null,
      }),
    });
    const data = await res.json();
    if (!res.ok) {
      setBanner({
        kind: "err",
        text: data.error?.message || "Operator key update requires a valid x-admin-token.",
      });
      return;
    }
    setKeyModalOpen(false);
    await refreshBoard();
    if (data.configured?.gemini) {
      setSelectedModel("gemini-2.5-flash");
      setBanner({ kind: "ok", text: "Live Gemini 2.5 Flash key active." });
    } else {
      setBanner({ kind: "ok", text: "Provider keyring updated." });
    }
  }

  async function resetDemoBoard() {
    await fetch("/v1/demo/reset-providers", { method: "POST" });
    await refreshBoard();
    setBanner({ kind: "ok", text: "All seeded nodes restored to 94–100/100 trust." });
  }

  async function runCanaryProbe(providerId: string, providerName: string) {
    const matching = models.find((m) => m.owned_by === providerId);
    const slug = matching ? matching.id : "sunroute-demo-free";
    const res = await fetch("/v1/audits/run", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ provider_id: providerId, model_slug: slug, auditor_wallet: wallet }),
    });
    const data = await res.json();
    if (!res.ok) {
      setBanner({ kind: "warn", text: data.error?.message || "Connect an upstream API key first." });
      return null;
    }
    await refreshBoard();
    setBanner({
      kind: "ok",
      text: `${providerName} passed rotating dynamic probe in ${data.latency_ms} ms — Ed25519 receipt signed.`,
    });
    return data;
  }

  async function simulateLeak(trapPath: string, providerName: string) {
    await fetch(trapPath);
    await refreshBoard();
    setBanner({
      kind: "err",
      text: `Canary Breach Caught: ${providerName} fetched honeypot URL — slashed to 0/100 and severed.`,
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
      setBanner({ kind: "warn", text: "All ready nodes already quarantined — click Restore Demo Nodes." });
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
      const creatorRoyaltyMicros = Number(res.headers.get("x-creator-royalty-micros") || "0");
      const receiptSig = res.headers.get("x-sunroute-receipt-sig") || "";
      const responseSha256 = res.headers.get("x-response-sha256") || "";
      setConsoleOutput(
        JSON.stringify(
          {
            status: res.status,
            routedProvider,
            trustScore,
            chargedMicros,
            creatorRoyaltyMicros,
            receiptSig: receiptSig ? `${receiptSig.slice(0, 20)}...` : null,
            responseSha256: responseSha256 ? `${responseSha256.slice(0, 16)}...` : null,
            body,
          },
          null,
          2
        )
      );

      if (!res.ok) {
        setMessages((prev) => [...prev, { role: "assistant", text: `⚠ ${body.error?.message || "Request failed"}` }]);
        if (res.status === 400) setKeyModalOpen(true);
        return;
      }
      const answer = body.choices?.[0]?.message?.content || "(Empty response)";
      const costStr = chargedMicros === 0 ? "$0.0000 Free" : `$${(chargedMicros / 1_000_000).toFixed(4)} USDC`;
      const royaltyBadge =
        creatorRoyaltyMicros > 0
          ? `  ·  Creator +$${(creatorRoyaltyMicros / 1_000_000).toFixed(6)}`
          : "";
      const sigBadge = receiptSig ? `  ·  Ed25519 ${receiptSig.slice(0, 10)}…` : "";
      setMessages((prev) => [
        ...prev,
        {
          role: "assistant",
          text: answer,
          receipt: `✓ ${routedProvider}  ·  Trust ${trustScore}/100  ·  Zero-Retention  ·  ${costStr}${royaltyBadge}${sigBadge}`,
        },
      ]);
      await Promise.all([ensureSessionKey(false), refreshBoard()]);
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
        model_creator_wallet: regCreatorWallet.trim() || null,
        model_slug: regSlug,
        upstream_model_id: regUpstream,
        price_micros_per_million: Number(regPrice),
        supports_zero_retention: true,
      }),
    });
    const data = await res.json();
    if (!res.ok) {
      setBanner({ kind: "err", text: `SSRF / Validation Blocked: ${data.error?.message || "Invalid endpoint"}` });
      return;
    }
    setBanner({
      kind: "ok",
      text: `${regName} registered at 85/100 probationary trust${regCreatorWallet.trim() ? " with 5% open-weight creator royalty active" : ""}.`,
    });
    setRegName("");
    setRegEndpoint("");
    await refreshBoard();
    switchView("truth");
  }

  const visibleLanes = providers.slice(0, 5);
  const svgHeight = Math.max(250, visibleLanes.length * 54 + 44);
  const midY = Math.round(svgHeight / 2);

  return (
    <div style={{ display: "grid", gridTemplateColumns: "256px minmax(0, 1fr)", minHeight: "100svh" }}>
      {/* Slim Left Workspace Rail */}
      <aside
        style={{
          background: "var(--rail)",
          borderRight: "1px solid var(--border)",
          padding: "18px 14px",
          display: "flex",
          flexDirection: "column",
          justifyContent: "space-between",
          gap: 16,
        }}
      >
        <div>
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              padding: "4px 8px 14px",
              borderBottom: "1px solid var(--border)",
            }}
          >
            <a href="/" style={{ display: "inline-flex", alignItems: "center", gap: 9, color: "var(--text)", fontWeight: 600, fontSize: 16 }}>
              <SunRouteLogo size={24} />
              SunRoute
            </a>
            <span style={{ fontFamily: "var(--mono)", fontSize: 11, padding: "2px 7px", borderRadius: 99, background: "var(--emerald-dim)", color: "var(--emerald)" }}>
              devnet
            </span>
          </div>

          <nav style={{ display: "grid", gap: 4, marginTop: 12 }}>
            {(
              [
                ["chat", "Verified Chat"],
                ["truth", "Shadow API Truth Board"],
                ["gpu", "List GPU Node"],
                ["credits", "Credits & List GPU"],
              ] as const
            ).map(([k, label]) => (
              <button
                key={k}
                onClick={() => switchView(k)}
                style={{
                  textAlign: "left",
                  padding: "10px 12px",
                  borderRadius: 10,
                  border: view === k ? "1px solid var(--border)" : "1px solid transparent",
                  background: view === k ? "var(--panel-2)" : "transparent",
                  color: view === k ? "var(--text)" : "var(--muted)",
                  fontSize: 14,
                  fontWeight: 500,
                  cursor: "pointer",
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                }}
              >
                <span>{label}</span>
                {view === k && <span style={{ width: 6, height: 6, borderRadius: "50%", background: "var(--emerald)" }} />}
              </button>
            ))}
          </nav>
        </div>

        <div style={{ display: "grid", gap: 8, paddingTop: 14, borderTop: "1px solid var(--border)" }}>
          <div style={{ background: "var(--bg)", border: "1px solid var(--border)", borderRadius: 10, padding: "10px 12px", fontFamily: "var(--mono)", fontSize: 12 }}>
            <div style={{ color: "var(--emerald)", fontWeight: 600, fontSize: 14 }}>${balanceUsd.toFixed(4)} USDC</div>
            <span style={{ color: "var(--cyan)" }}>{pointsAccrued} PTS</span> · <a href="/" style={{ color: "var(--muted)" }}>Home</a>
          </div>
          <button
            onClick={() => void handlePhantomDevnetTopup(1)}
            disabled={toppingUp}
            style={{ padding: "9px 14px", borderRadius: 999, border: "1px solid var(--emerald)", background: "var(--emerald-dim)", color: "var(--emerald)", fontWeight: 600, cursor: "pointer" }}
          >
            {toppingUp ? "Confirming..." : "+ Top Up Devnet USDC"}
          </button>
          <button
            onClick={() => setKeyModalOpen(true)}
            style={{ padding: "9px 14px", borderRadius: 999, border: "1px solid var(--border)", background: "var(--panel-2)", color: "var(--text)", cursor: "pointer" }}
          >
            + Live AI Keys
          </button>
          <button
            onClick={connectWallet}
            style={{ padding: "9px 14px", borderRadius: 999, border: "none", background: "var(--emerald)", color: "#06150f", fontWeight: 600, cursor: "pointer" }}
          >
            {wallet ? `${wallet.slice(0, 4)}...${wallet.slice(-4)}` : "Connect Wallet"}
          </button>
        </div>
      </aside>

      {/* Main Workspace Stage */}
      <main style={{ display: "flex", flexDirection: "column", minHeight: "100svh" }}>
        <header style={{ padding: "14px 28px", borderBottom: "1px solid var(--border)", display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <span style={{ fontSize: 15, fontWeight: 500 }}>{VIEW_TITLES[view]}</span>
          <button
            onClick={resetDemoBoard}
            style={{ padding: "7px 14px", borderRadius: 999, border: "1px solid var(--border)", background: "var(--panel-2)", color: "var(--text)", cursor: "pointer", fontSize: 13 }}
          >
            Restore Demo Nodes
          </button>
        </header>

        {banner && (
          <div
            style={{
              margin: "14px 28px 0",
              padding: "11px 16px",
              borderRadius: 10,
              fontSize: 13.5,
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              gap: 12,
              background: banner.kind === "ok" ? "var(--emerald-dim)" : banner.kind === "warn" ? "var(--amber-dim)" : "var(--crimson-dim)",
              border: `1px solid ${banner.kind === "ok" ? "var(--emerald)" : banner.kind === "warn" ? "var(--amber)" : "var(--crimson)"}`,
            }}
          >
            <span>
              {banner.text}{" "}
              {banner.linkUrl && (
                <a
                  href={banner.linkUrl}
                  target="_blank"
                  rel="noreferrer"
                  style={{ color: "var(--emerald)", textDecoration: "underline", fontWeight: 600, marginLeft: 6 }}
                >
                  {banner.linkLabel || "Explorer"}
                </a>
              )}
            </span>
            <button onClick={() => setBanner(null)} style={{ background: "transparent", border: "1px solid var(--border)", color: "var(--text)", borderRadius: 999, padding: "4px 10px", cursor: "pointer" }}>
              Dismiss
            </button>
          </div>
        )}

        <div style={{ flex: 1, padding: "24px 28px 40px", maxWidth: 1080, width: "100%", margin: "0 auto", display: "flex", flexDirection: "column" }}>
          {view === "chat" && (
            <>
              <div style={{ display: "flex", gap: 8, overflowX: "auto", paddingBottom: 12 }}>
                {models.map((m) => (
                  <button
                    key={`${m.owned_by}:${m.id}`}
                    onClick={() => {
                      setSelectedModel(m.id);
                      if (m.ready === false) setKeyModalOpen(true);
                    }}
                    style={{
                      flex: "0 0 auto",
                      padding: "8px 13px",
                      borderRadius: 12,
                      background: selectedModel === m.id ? "var(--emerald-dim)" : "var(--panel)",
                      border: selectedModel === m.id ? "1px solid var(--emerald)" : "1px solid var(--border)",
                      color: "var(--text)",
                      fontSize: 13,
                      cursor: "pointer",
                      display: "flex",
                      gap: 8,
                      alignItems: "center",
                    }}
                  >
                    <span>{m.id}</span>
                    <span style={{ fontFamily: "var(--mono)", fontSize: 11, color: (m.ready ?? true) ? "var(--emerald)" : "var(--amber)" }}>
                      {(m.ready ?? true) ? m.trust_score : "Key"}
                    </span>
                  </button>
                ))}
              </div>

              <div style={{ flex: 1, minHeight: 360, padding: "18px 0", display: "flex", flexDirection: "column", gap: 18 }}>
                {messages.map((m, idx) => (
                  <div
                    key={idx}
                    style={
                      m.role === "user"
                        ? { alignSelf: "flex-end", maxWidth: "76%", background: "var(--panel-2)", border: "1px solid var(--border)", padding: "12px 16px", borderRadius: "16px 16px 4px 16px", fontSize: 15 }
                        : { alignSelf: "flex-start", maxWidth: "86%", fontSize: 15.5, lineHeight: 1.6, whiteSpace: "pre-wrap" }
                    }
                  >
                    {m.text}
                    {m.receipt && (
                      <div style={{ marginTop: 8, fontFamily: "var(--mono)", fontSize: 12, color: "var(--emerald)" }}>
                        {m.receipt}
                      </div>
                    )}
                  </div>
                ))}
              </div>

              <div style={{ background: "var(--panel)", border: "1px solid var(--border-strong)", borderRadius: 18, padding: "10px 12px", display: "flex", gap: 10 }}>
                <input
                  value={prompt}
                  onChange={(e) => setPrompt(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void runVerifiedInference();
                  }}
                  placeholder="Message highest-trust verified provider..."
                  style={{ flex: 1, background: "transparent", border: "none", color: "var(--text)", fontSize: 15, outline: "none" }}
                />
                <button
                  onClick={runVerifiedInference}
                  disabled={sending}
                  style={{ padding: "9px 18px", borderRadius: 999, border: "none", background: "var(--emerald)", color: "#06150f", fontWeight: 600, cursor: "pointer" }}
                >
                  {sending ? "Routing..." : "Send"}
                </button>
              </div>

              <pre style={{ marginTop: 14, background: "var(--rail)", border: "1px solid var(--border)", borderRadius: 10, padding: 12, fontFamily: "var(--mono)", fontSize: 12, overflowX: "auto" }}>
                {consoleOutput}
              </pre>
            </>
          )}

          {view === "truth" && (
            <>
              <div style={{ background: "var(--panel)", border: "1px solid var(--border)", borderRadius: 16, padding: "18px 20px", marginBottom: 24 }}>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12, marginBottom: 12 }}>
                  <h2 style={{ margin: 0, fontSize: 18, fontWeight: 500 }}>Live Routing Pulse Visualizer</h2>
                  <button
                    onClick={triggerLiveBreachDemo}
                    style={{ padding: "8px 14px", borderRadius: 999, border: "1px solid rgba(255,59,92,0.35)", background: "var(--crimson-dim)", color: "var(--crimson)", cursor: "pointer" }}
                  >
                    Simulate Live Privacy Breach
                  </button>
                </div>
                <svg viewBox={`0 0 900 ${svgHeight}`} width="100%" height={svgHeight} role="img" aria-label="Live Routing Pulse Visualizer">
                  <path d={`M 135 ${midY} L 175 ${midY}`} stroke="#00e599" strokeWidth={2} className="pulse-line" />
                  {visibleLanes.map((p, idx) => {
                    const y = 42 + idx * 52;
                    const stroke = p.canary_breached ? "#ff3b5c" : (p.ready ?? true) ? "#00e599" : "#f59e0b";
                    const cls = !p.canary_breached && (p.ready ?? true) ? "pulse-line" : undefined;
                    return (
                      <g key={p.provider_id}>
                        <path d={`M 280 ${midY} C 345 ${midY}, 355 ${y}, 420 ${y}`} fill="none" stroke={stroke} strokeWidth={1.8} className={cls} />
                        {!p.canary_breached ? (
                          <path d={`M 630 ${y} C 685 ${y}, 695 ${midY}, 745 ${midY}`} fill="none" stroke={stroke} strokeWidth={1.6} className={cls} />
                        ) : (
                          <text x={645} y={y + 4} fill="#ff3b5c" fontFamily="monospace" fontSize={11.5}>✕ SEVERED</text>
                        )}
                        <g transform={`translate(420, ${y - 19})`}>
                          <rect width={210} height={38} rx={9} fill="#111317" stroke={stroke} strokeWidth={1.2} />
                          <text x={11} y={16} fill="#f2f4f3" fontSize={12} fontWeight={500}>{p.name.slice(0, 24)}</text>
                          <text x={11} y={30} fill={stroke} fontFamily="monospace" fontSize={10}>
                            {p.canary_breached ? "QUARANTINED · 0/100" : `VERIFIED · ${p.trust_score}/100`}
                          </text>
                        </g>
                      </g>
                    );
                  })}
                  <g transform={`translate(10, ${midY - 26})`}>
                    <rect width={125} height={52} rx={10} fill="#111317" stroke="rgba(255,255,255,0.14)" />
                    <text x={12} y={22} fill="#00e599" fontFamily="monospace" fontSize={10}>PROMPT</text>
                    <text x={12} y={38} fill="#f2f4f3" fontSize={12}>+ Canary</text>
                  </g>
                  <g transform={`translate(175, ${midY - 28})`}>
                    <rect width={105} height={56} rx={11} fill="#15181d" stroke="#00e599" />
                    <text x={12} y={23} fill="#00e599" fontFamily="monospace" fontSize={10}>ROUTER</text>
                    <text x={12} y={40} fill="#f2f4f3" fontSize={12.5} fontWeight={600}>SunRoute</text>
                  </g>
                  <g transform={`translate(745, ${midY - 26})`}>
                    <rect width={140} height={52} rx={10} fill="#111317" stroke="#38bdf8" />
                    <text x={12} y={22} fill="#38bdf8" fontFamily="monospace" fontSize={10}>SOLANA</text>
                    <text x={12} y={38} fill="#f2f4f3" fontSize={12}>Ed25519 Receipt</text>
                  </g>
                </svg>
              </div>

              <h2 style={{ margin: "0 0 10px", fontSize: 18, fontWeight: 500 }}>Shadow API Truth Board</h2>
              <ul style={{ listStyle: "none", padding: 0, margin: 0, borderTop: "1px solid var(--border)" }}>
                {providers.map((p) => (
                  <li key={p.provider_id} style={{ display: "flex", justifyContent: "space-between", alignItems: "center", padding: "14px 4px", borderBottom: "1px solid var(--border)" }}>
                    <div>
                      <div style={{ fontWeight: 500 }}>{p.name}</div>
                      <div style={{ fontFamily: "var(--mono)", fontSize: 12, color: "var(--muted)" }}>
                        {p.provider_id} · Trust {p.trust_score}/100
                        {p.model_creator_wallet ? ` · 5% Royalty → ${p.model_creator_wallet.slice(0, 4)}…${p.model_creator_wallet.slice(-4)}` : ""}
                      </div>
                    </div>
                    {p.canary_breached ? (
                      <button onClick={resetDemoBoard} style={{ padding: "7px 14px", borderRadius: 999, border: "1px solid var(--border)", background: "var(--panel-2)", color: "var(--text)", cursor: "pointer" }}>
                        Restore
                      </button>
                    ) : (
                      <button onClick={() => runCanaryProbe(p.provider_id, p.name)} style={{ padding: "7px 14px", borderRadius: 999, border: "none", background: "var(--emerald)", color: "#06150f", fontWeight: 600, cursor: "pointer" }}>
                        Test Honesty
                      </button>
                    )}
                  </li>
                ))}
              </ul>

              <h3 style={{ margin: "28px 0 8px", fontSize: 16, fontWeight: 500 }}>Open-Weight Model Creator Royalties &amp; Compute Split</h3>
              <p style={{ margin: "0 0 12px", fontSize: 13.5, color: "var(--muted)" }}>
                Every settled paid request splits micro-USD atomically across the GPU host (95% of upstream compute), the open-weight model creator wallet (5% royalty), and the protocol $SUNR burn treasury (3% fee).
              </p>
              {royalties.length === 0 ? (
                <div style={{ background: "var(--panel)", border: "1px solid var(--border)", borderRadius: 12, padding: "14px 16px", fontSize: 13, color: "var(--muted)" }}>
                  Send a paid prompt on <code>sunroute-demo-paid</code> in Verified Chat to populate live 3-way settlement balances.
                </div>
              ) : (
                <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))", gap: 12 }}>
                  {royalties.map((r) => (
                    <div key={`${r.role}:${r.wallet_address}`} style={{ background: "var(--panel)", border: "1px solid var(--border)", borderRadius: 12, padding: "12px 14px" }}>
                      <div style={{ fontFamily: "var(--mono)", fontSize: 11, color: "var(--emerald)", textTransform: "uppercase", marginBottom: 4 }}>
                        {r.role.replace("_", " ")}
                      </div>
                      <div style={{ fontFamily: "var(--mono)", fontSize: 13, fontWeight: 600 }}>
                        ${r.earned_usd.toFixed(6)} USDC
                      </div>
                      <div style={{ fontFamily: "var(--mono)", fontSize: 11.5, color: "var(--muted)", marginTop: 4 }}>
                        {r.wallet_address.slice(0, 6)}…{r.wallet_address.slice(-4)} · {r.settled_requests} reqs
                      </div>
                    </div>
                  ))}
                </div>
              )}

              <h3 style={{ margin: "28px 0 12px", fontSize: 16, fontWeight: 500 }}>Signed Solana Audit Receipts</h3>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(320px, 1fr))", gap: 16 }}>
                {audits.map((a) => (
                  <div key={a.audit_id} style={{ background: "var(--panel)", border: "1px solid var(--border)", borderRadius: 14, padding: 12 }}>
                    <img
                      src={`/v1/receipts/${encodeURIComponent(a.audit_id)}/og.svg?t=${a.canary_breached ? 1 : 0}`}
                      alt={`Audit receipt for ${a.provider_name}`}
                      style={{ width: "100%", height: "auto", borderRadius: 9, marginBottom: 10 }}
                    />
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                      <span style={{ fontFamily: "var(--mono)", fontSize: 12, color: "var(--muted)" }}>
                        {a.model_slug} · {a.latency_ms} ms
                      </span>
                      {!a.canary_breached && (
                        <button
                          onClick={() => simulateLeak(a.canary_trap_path, a.provider_name)}
                          style={{ padding: "5px 11px", borderRadius: 999, border: "1px solid var(--crimson)", background: "var(--crimson-dim)", color: "var(--crimson)", fontSize: 12, cursor: "pointer" }}
                        >
                          Simulate Privacy Leak
                        </button>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            </>
          )}

          {view === "gpu" && (
            <form
              onSubmit={handleRegisterProvider}
              style={{ background: "var(--panel)", border: "1px solid var(--border)", borderRadius: 16, padding: 24, maxWidth: 720, display: "grid", gap: 14 }}
            >
              <h2 style={{ margin: 0, fontSize: 20, fontWeight: 500 }}>Onboard External GPU Provider</h2>
              <input required value={regName} onChange={(e) => setRegName(e.target.value)} placeholder="Provider Display Name (e.g., Helius DePIN vLLM Node)" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
              <input required value={regEndpoint} onChange={(e) => setRegEndpoint(e.target.value)} placeholder="Enter public HTTPS /v1 endpoint" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
              <input required value={regWallet} onChange={(e) => setRegWallet(e.target.value)} placeholder="GPU Host Solana Payout Wallet (95% of upstream compute)" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
              <input value={regCreatorWallet} onChange={(e) => setRegCreatorWallet(e.target.value)} placeholder="Optional Open-Weight Model Creator Wallet (5% automatic royalty split)" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 10 }}>
                <input required value={regSlug} onChange={(e) => setRegSlug(e.target.value)} placeholder="Public Model Slug" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
                <input required value={regUpstream} onChange={(e) => setRegUpstream(e.target.value)} placeholder="Upstream HF/vLLM ID" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
                <input type="number" min={0} required value={regPrice} onChange={(e) => setRegPrice(Number(e.target.value))} placeholder="Micro-USD / 1M tok" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
              </div>
              <button type="submit" style={{ justifySelf: "end", padding: "10px 20px", borderRadius: 999, border: "none", background: "var(--emerald)", color: "#06150f", fontWeight: 600, cursor: "pointer" }}>
                Register GPU Node
              </button>
            </form>
          )}

          {view === "credits" && (
            <div style={{ display: "grid", gap: 18, maxWidth: 760 }}>
              <div style={{ background: "var(--panel)", border: "1px solid var(--border)", borderRadius: 16, padding: 24 }}>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "baseline", flexWrap: "wrap", gap: 8, marginBottom: 8 }}>
                  <h2 style={{ margin: 0, fontSize: 20, fontWeight: 500 }}>Solana Devnet USDC Top-Up (x402)</h2>
                  <span style={{ fontFamily: "var(--mono)", fontSize: 12, color: "var(--emerald)" }}>
                    Balance: ${balanceUsd.toFixed(4)} USDC · {pointsAccrued} $SUNR PTS
                  </span>
                </div>
                <p style={{ fontSize: 14, color: "var(--muted)", margin: "0 0 16px", lineHeight: 1.55 }}>
                  Sign a real Solana Devnet SPL USDC transfer with Phantom or Solflare to test end-to-end x402 on-chain verification, anti-replay protection, and instant compute balance crediting.
                </p>
                <div style={{ display: "flex", flexWrap: "wrap", gap: 10, marginBottom: 16 }}>
                  <button
                    onClick={() => void handlePhantomDevnetTopup(1)}
                    disabled={toppingUp}
                    style={{ padding: "10px 18px", borderRadius: 999, border: "none", background: "var(--emerald)", color: "#06150f", fontWeight: 600, fontSize: 13.5, cursor: "pointer" }}
                  >
                    {toppingUp ? "Confirming on Devnet..." : "Top Up 1.00 Devnet USDC (Phantom)"}
                  </button>
                  <button
                    onClick={() => void handlePhantomDevnetTopup(5)}
                    disabled={toppingUp}
                    style={{ padding: "10px 18px", borderRadius: 999, border: "1px solid var(--emerald)", background: "var(--emerald-dim)", color: "var(--emerald)", fontWeight: 600, fontSize: 13.5, cursor: "pointer" }}
                  >
                    Top Up 5.00 Devnet USDC
                  </button>
                  <button
                    onClick={() => void handleSandboxCreditGrant()}
                    disabled={toppingUp}
                    style={{ padding: "10px 16px", borderRadius: 999, border: "1px solid var(--border)", background: "var(--panel-2)", color: "var(--text)", fontSize: 13, cursor: "pointer" }}
                  >
                    + $2.00 Testnet USDC (No Wallet)
                  </button>
                </div>
                <div style={{ display: "flex", flexWrap: "wrap", gap: 14, fontSize: 12.5, color: "var(--muted)", marginBottom: 16 }}>
                  <span>Need free test tokens?</span>
                  <a href="https://faucet.solana.com" target="_blank" rel="noreferrer" style={{ color: "var(--emerald)", textDecoration: "underline" }}>
                    1. Solana Devnet SOL Faucet (Gas)
                  </a>
                  <a href="https://faucet.circle.com" target="_blank" rel="noreferrer" style={{ color: "var(--emerald)", textDecoration: "underline" }}>
                    2. Circle Devnet USDC Faucet
                  </a>
                </div>
                <form onSubmit={handleManualSigVerify} style={{ display: "flex", gap: 8 }}>
                  <input
                    value={manualTxSig}
                    onChange={(e) => setManualTxSig(e.target.value)}
                    placeholder="Or paste a confirmed Solana Devnet USDC tx signature..."
                    style={{ flex: 1, padding: "9px 12px", borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)", fontFamily: "var(--mono)", fontSize: 12.5 }}
                  />
                  <button
                    type="submit"
                    disabled={toppingUp || !manualTxSig.trim()}
                    style={{ padding: "9px 16px", borderRadius: 999, border: "1px solid var(--border)", background: "var(--panel-2)", color: "var(--text)", fontSize: 13, cursor: "pointer" }}
                  >
                    Verify Tx
                  </button>
                </form>
              </div>

              <div style={{ background: "var(--panel)", border: "1px solid var(--border)", borderRadius: 16, padding: 24 }}>
                <h2 style={{ margin: "0 0 8px", fontSize: 18, fontWeight: 500 }}>Developer Bearer Key (OpenAI SDK &amp; MCP)</h2>
                {disclosures && <p style={{ fontSize: 13.5, color: "var(--muted)", margin: "0 0 14px" }}>{disclosures.credit_terms}</p>}
                <input readOnly value={apiKey} style={{ width: "100%", padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)", fontFamily: "var(--mono)", fontSize: 13, marginBottom: 14 }} />
                <a href="/api/actions/topup" target="_blank" rel="noreferrer" style={{ display: "inline-block", padding: "9px 18px", borderRadius: 999, border: "1px solid var(--border)", background: "var(--panel-2)", color: "var(--text)", fontWeight: 500, fontSize: 13 }}>
                  Inspect Solana Blink Spec
                </a>
              </div>
            </div>
          )}
        </div>
      </main>

      {keyModalOpen && (
        <div style={{ position: "fixed", inset: 0, zIndex: 60, background: "rgba(5,7,10,0.78)", display: "flex", alignItems: "center", justifyContent: "center", padding: 20 }}>
          <div style={{ width: "100%", maxWidth: 480, background: "var(--panel)", border: "1px solid var(--border-strong)", borderRadius: 18, padding: 24, display: "grid", gap: 10 }}>
            <h2 style={{ margin: 0, fontSize: 18, fontWeight: 500 }}>Connect Live Upstream AI Keys</h2>
            <input type="password" value={geminiKey} onChange={(e) => setGeminiKey(e.target.value)} placeholder="Google Gemini Key (AIzaSy...)" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
            <input type="password" value={groqKey} onChange={(e) => setGroqKey(e.target.value)} placeholder="Groq Key (gsk_...)" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
            <input type="password" value={openrouterKey} onChange={(e) => setOpenrouterKey(e.target.value)} placeholder="OpenRouter Key (sk-or-...)" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
            <input type="password" value={adminToken} onChange={(e) => setAdminToken(e.target.value)} placeholder="Optional Admin Token (x-admin-token, if locked)" style={{ padding: 11, borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg)", color: "var(--text)" }} />
            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, marginTop: 6 }}>
              <button onClick={() => setKeyModalOpen(false)} style={{ padding: "8px 14px", borderRadius: 999, border: "1px solid var(--border)", background: "var(--panel-2)", color: "var(--text)", cursor: "pointer" }}>
                Cancel
              </button>
              <button onClick={saveLiveKeys} style={{ padding: "8px 16px", borderRadius: 999, border: "none", background: "var(--emerald)", color: "#06150f", fontWeight: 600, cursor: "pointer" }}>
                Save &amp; Activate
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
