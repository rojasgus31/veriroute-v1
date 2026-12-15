"use client";

import { useCallback, useEffect, useState } from "react";
import type { IssuedReceipt, ReplyDetails } from "./openRouterApi";

export interface Provider {
  provider_id: string;
  name: string;
  endpoint_url: string;
  trust_score: number;
  canary_breached: boolean;
  is_seeded: boolean;
  marketplace_managed?: boolean;
  ready?: boolean;
  samples?: number;
  unrated?: boolean;
  success_rate?: number | null;
  p50_latency_ms?: number | null;
}

export interface Model {
  id: string;
  owned_by: string;
  provider_name: string;
  price_micros_per_million: number;
  trust_score: number;
  supports_zero_retention?: boolean;
  ready?: boolean;
}

export interface Audit {
  audit_id: string;
  provider_id: string;
  provider_name: string;
  model_slug: string;
  canary_trap_path: string;
  canary_breached: boolean;
  latency_ms: number;
}

/** What the gateway told us about one reply. Every field comes from its response headers. */
export interface ChatReceipt {
  provider: string;
  trust: number | null;
  chargedMicros: number;
  model: string;
}

export type Proposal = {
  token: string;
  expires_at: number;
  summary: string;
  kind: string;
  to?: string | null;
  amount_display: string;
  fee_payer: string;
  extra_rent_lamports: number;
  payer_lamports_change?: number | null;
  simulation_logs: string[];
  transaction_base64: string;
  message_base58?: string | null;
  caip2_chain: string;
};

export type WalletAction =
  | { type: "read"; title: string; rows: [string, string][] }
  | ({ type: "proposal" } & Proposal)
  | { type: "blocked"; reason: string }
  | { type: "rejected"; reason: string };

export interface ChatItem {
  /** Personal OpenRouter replies carry a signed receipt and what OpenRouter reported. */
  issued?: IssuedReceipt;
  details?: ReplyDetails;
  /** Wallet action proposed by the model (wallet tools only). */
  walletAction?: WalletAction;
  id: string;
  role: "user" | "assistant";
  text: string;
  /** Set when the request failed. The text is then the error message. */
  error?: boolean;
  receipt?: ChatReceipt;
}

const newId = () => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;

/** The outcome of one provider check, as the gateway reported it. Shown inline on the provider row. */
export interface CheckResult {
  providerId: string;
  providerName: string;
  modelSlug: string;
  ok: boolean;
  auditId?: string;
  latencyMs?: number;
  trust?: number;
  fingerprintPassed?: boolean;
  canaryBreached?: boolean;
  /** Why the check did not run or failed, when ok is false. */
  message?: string;
  at: number;
}

export type Notice = { kind: "ok" | "warn" | "err"; text: string } | null;

export type WalletKind = "phantom" | "solflare";

interface SolanaProvider {
  publicKey?: { toString: () => string } | null;
  connect: () => Promise<unknown>;
  disconnect?: () => Promise<void>;
}

declare global {
  interface Window {
    solana?: SolanaProvider;
    solflare?: SolanaProvider;
    phantom?: { solana?: SolanaProvider };
  }
}

interface SolanaProvider2 extends SolanaProvider {
  isBraveWallet?: boolean;
}

/** Brave injects its own window.solana. Never treat it as Phantom. */
function walletProvider(kind: WalletKind): SolanaProvider | undefined {
  if (kind === "solflare") return window.solflare;
  if (window.phantom?.solana) return window.phantom.solana;
  const generic = window.solana as SolanaProvider2 | undefined;
  return generic?.isBraveWallet ? undefined : generic;
}

export interface WalletEnv {
  phantom: boolean;
  solflare: boolean;
  /** Brave Wallet owns window.solana and no Phantom provider is exposed. */
  braveShadow: boolean;
}

/** Wallet extensions inject late, so check on mount and once more after a short delay. */
export function useWalletEnv(): WalletEnv {
  const [env, setEnv] = useState<WalletEnv>({ phantom: false, solflare: false, braveShadow: false });
  useEffect(() => {
    const read = () => {
      const phantom = Boolean(walletProvider("phantom"));
      const brave = (window.solana as SolanaProvider2 | undefined)?.isBraveWallet === true;
      setEnv({ phantom, solflare: Boolean(window.solflare), braveShadow: brave && !phantom });
    };
    read();
    const t = window.setTimeout(read, 800);
    return () => window.clearTimeout(t);
  }, []);
  return env;
}

const KEY_STORE = "vr_api_key";
const WALLET_STORE = "vr_wallet";

async function api(path: string, init?: RequestInit) {
  const res = await fetch(path, init);
  const body = await res.json().catch(() => ({}));
  return { res, body };
}

function authJson(token: string) {
  return { "Content-Type": "application/json", Authorization: `Bearer ${token}` };
}

export function useStudio() {
  const [demoMode, setDemoMode] = useState<boolean | null>(null);
  /** True until the first gateway snapshot and session restore settle. Drives skeletons. */
  const [booting, setBooting] = useState(true);
  const [cluster, setCluster] = useState("devnet");
  const [gatewayDown, setGatewayDown] = useState(false);

  const [wallet, setWallet] = useState<string | null>(null);
  const [apiKey, setApiKey] = useState("");
  const [balanceUsd, setBalanceUsd] = useState(0);

  const [providers, setProviders] = useState<Provider[]>([]);
  const [models, setModels] = useState<Model[]>([]);
  const [audits, setAudits] = useState<Audit[]>([]);

  const [selectedModel, setSelectedModel] = useState("");
  const [messages, setMessages] = useState<ChatItem[]>([]);
  const [sending, setSending] = useState(false);
  const [notice, setNotice] = useState<Notice>(null);
  const [checks, setChecks] = useState<Record<string, CheckResult>>({});

  const refresh = useCallback(async () => {
    try {
      const [m, lb, a, h] = await Promise.all([
        api("/v1/models"),
        api("/v1/providers/leaderboard"),
        api("/v1/audits"),
        api("/health"),
      ]);
      const nextModels: Model[] = (m.body.data || [])
        .slice()
        .sort((x: Model, y: Model) => Number(!!y.ready) - Number(!!x.ready));
      setModels(nextModels);
      setSelectedModel((cur) => (nextModels.some((x) => x.id === cur) ? cur : nextModels[0]?.id ?? ""));
      setProviders(lb.body.providers || []);
      setAudits(a.body.audits || []);
      setDemoMode(Boolean(h.body.free_tier_demo_mode));
      setCluster(String(h.body.cluster || "devnet"));
      setGatewayDown(false);
    } catch {
      setGatewayDown(true);
    }
  }, []);

  const loadBalance = useCallback(async (key: string) => {
    const { res, body } = await api("/v1/credits/balance", {
      headers: { Authorization: `Bearer ${key}` },
    });
    if (!res.ok) return false;
    setApiKey(key);
    setBalanceUsd(Number(body.balance_usd ?? 0));
    return true;
  }, []);

  /** Demo mode issues a key freely; live mode needs the operator token and a wallet. */
  const startSession = useCallback(
    async (walletAddr: string | null, operatorToken?: string) => {
      const headers: Record<string, string> = { "Content-Type": "application/json" };
      if (operatorToken) headers.Authorization = `Bearer ${operatorToken}`;
      const { res, body } = await api("/v1/demo/issue-key", {
        method: "POST",
        headers,
        body: JSON.stringify({ owner_wallet: walletAddr }),
      });
      if (!res.ok || !body.api_key) {
        setNotice({ kind: "err", text: body.error?.message || "Could not start a session." });
        return false;
      }
      window.localStorage.setItem(KEY_STORE, body.api_key);
      setApiKey(body.api_key);
      setBalanceUsd(Number(body.balance_usd ?? 0));
      setNotice({ kind: "ok", text: "Session started." });
      return true;
    },
    []
  );

  useEffect(() => {
    const savedWallet = window.localStorage.getItem(WALLET_STORE);
    const savedKey = window.localStorage.getItem(KEY_STORE);
    if (savedWallet) setWallet(savedWallet);
    void (async () => {
      try {
        await refresh();
        if (savedKey && (await loadBalance(savedKey))) return;
        const { body } = await api("/health");
        if (body.free_tier_demo_mode) await startSession(savedWallet);
      } catch {
        setGatewayDown(true);
      } finally {
        setBooting(false);
      }
    })();
  }, [refresh, loadBalance, startSession]);

  async function connectWallet(kind: WalletKind) {
    const provider = walletProvider(kind);
    if (!provider) {
      setNotice({ kind: "warn", text: `${kind === "solflare" ? "Solflare" : "Phantom"} is not installed in this browser.` });
      return;
    }
    try {
      await provider.connect();
      const pk = provider.publicKey?.toString();
      if (!pk) throw new Error("no key");
      setWallet(pk);
      window.localStorage.setItem(WALLET_STORE, pk);
      // A key is bound to a wallet, so a new wallet needs a new session.
      window.localStorage.removeItem(KEY_STORE);
      setApiKey("");
      setBalanceUsd(0);
      if (demoMode) await startSession(pk);
      else setNotice({ kind: "ok", text: "Wallet connected. Start a session in Account." });
    } catch {
      setNotice({ kind: "warn", text: "Wallet connection was cancelled." });
    }
  }

  async function disconnectWallet() {
    await Promise.all([walletProvider("phantom"), walletProvider("solflare")].map((w) => w?.disconnect?.().catch(() => undefined)));
    window.localStorage.removeItem(WALLET_STORE);
    window.localStorage.removeItem(KEY_STORE);
    setWallet(null);
    setApiKey("");
    setBalanceUsd(0);
  }

  async function send(prompt: string) {
    const text = prompt.trim();
    if (!text || sending || !selectedModel) return;
    const model = selectedModel;
    const selected = models.find((m) => m.id === model);
    setMessages((m) => [...m, { id: newId(), role: "user", text }]);
    setSending(true);
    try {
      const { res, body } = await (async () => {
        const r = await fetch("/v1/chat/completions", {
          method: "POST",
          headers: authJson(apiKey),
          body: JSON.stringify({
            model,
            zero_retention: selected?.supports_zero_retention === true,
            messages: [{ role: "user", content: text }],
          }),
        });
        return { res: r, body: await r.json().catch(() => ({})) };
      })();
      if (!res.ok) {
        const msg = body.error?.message || `Request failed (${res.status})`;
        setMessages((m) => [...m, { id: newId(), role: "assistant", text: msg, error: true }]);
        return;
      }
      const trustHeader = res.headers.get("x-trust-score");
      const trust = trustHeader === null || trustHeader === "" ? null : Number(trustHeader);
      setMessages((m) => [
        ...m,
        {
          id: newId(),
          role: "assistant",
          text: body.choices?.[0]?.message?.content || "(empty response)",
          receipt: {
            provider: res.headers.get("x-provider-id") || "unknown",
            trust: trust !== null && Number.isFinite(trust) ? trust : null,
            chargedMicros: Number(res.headers.get("x-charged-micros") || 0),
            model,
          },
        },
      ]);
      await loadBalance(apiKey);
    } catch {
      setMessages((m) => [
        ...m,
        { id: newId(), role: "assistant", text: "Cannot reach the gateway on port 8080.", error: true },
      ]);
    } finally {
      setSending(false);
    }
  }

  async function saveProviderKey(p: Provider, key: string, operatorToken: string) {
    const { res, body } = await api("/v1/admin/provider-keys", {
      method: "POST",
      headers: operatorToken ? authJson(operatorToken) : { "Content-Type": "application/json" },
      body: JSON.stringify({ provider_id: p.provider_id, endpoint_url: p.endpoint_url, api_key: key }),
    });
    if (!res.ok) return body.error?.message || "Update failed.";
    await refresh();
    if (body.warning) setNotice({ kind: "warn", text: `Key saved, but check it: ${body.warning}` });
    else setNotice({ kind: "ok", text: key ? "Provider key saved." : "Provider key cleared." });
    return null;
  }

  async function audit(p: Provider) {
    const at = Date.now();
    const slugs = models.filter((m) => m.owned_by === p.provider_id).map((m) => m.id);
    const first = slugs[0];
    let ran = first;
    const record = (r: Omit<CheckResult, "providerId" | "providerName" | "modelSlug" | "at">) =>
      setChecks((c) => ({
        ...c,
        [p.provider_id]: { providerId: p.provider_id, providerName: p.name, modelSlug: ran ?? "", at, ...r },
      }));
    if (!first) {
      const message = "Register a model for this provider first.";
      record({ ok: false, message });
      setNotice({ kind: "warn", text: message });
      return;
    }
    // A rate-limited free model says nothing about honesty: try the provider's next model.
    const run = (slug: string) =>
      api("/v1/audits/run", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ provider_id: p.provider_id, model_slug: slug, auditor_wallet: wallet }),
      });
    let { res, body } = await run(first);
    for (let i = 1; res.status === 429 && i < Math.min(slugs.length, 5); i++) {
      await new Promise((r) => setTimeout(r, 1500));
      ran = slugs[i];
      ({ res, body } = await run(ran));
    }
    if (!res.ok) {
      ran = first;
      const message = body.error?.message || `Check failed (${res.status}).`;
      record({ ok: false, message });
      setNotice({ kind: "warn", text: message });
      return;
    }
    record({
      ok: !body.canary_breached,
      auditId: body.audit_id,
      latencyMs: body.latency_ms,
      trust: body.updated_trust_score,
      fingerprintPassed: body.fingerprint_passed,
      canaryBreached: body.canary_breached,
      message: body.canary_breached ? "The provider fetched the canary link and was removed from routing." : undefined,
    });
    await refresh();
    setNotice({
      kind: "ok",
      text: `${p.name} checked in ${body.latency_ms} ms. Receipt signed.${ran !== first ? ` Checked ${first} → ran on ${ran}.` : ""}`,
    });
  }

  function dismissCheck(providerId: string) {
    setChecks((c) => {
      const next = { ...c };
      delete next[providerId];
      return next;
    });
  }

  async function simulateLeak(a: Audit) {
    await fetch(a.canary_trap_path);
    await refresh();
    setNotice({ kind: "err", text: `${a.provider_name} fetched the canary link and was removed from routing.` });
  }

  async function resetDemo() {
    await fetch("/v1/demo/reset-providers", { method: "POST" });
    await refresh();
  }

  return {
    booting, demoMode, cluster, gatewayDown, wallet, apiKey, balanceUsd,
    providers, models, audits, selectedModel, setSelectedModel,
    messages, sending, notice, setNotice, checks, dismissCheck,
    refresh, startSession, connectWallet, disconnectWallet, send,
    saveProviderKey, audit, simulateLeak, resetDemo,
  };
}

export type Studio = ReturnType<typeof useStudio>;
