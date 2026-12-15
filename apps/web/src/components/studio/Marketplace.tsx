"use client";

import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { PageHeader } from "./parts";
import { MarketplaceProvider } from "./MarketplaceProvider";
import { marketplaceApi } from "./marketplaceApi";

type Session = { api_key: string; expires_at: number };
type Listing = {
  id: string;
  owned_by: string;
  model_slug: string;
  provider_name: string;
  price_basis: "provider_declared_free" | "verified_free";
  observed_requests: number;
  observed_completed: number;
  observation_window_secs: number;
};
type Check = {
  audit_id: string;
  model_slug: string;
  fingerprint_passed: boolean;
  canary_breached: boolean;
  latency_ms: number;
  created_at: number;
};
type RequestRecord = {
  id: string;
  upstream_model_id: string;
  provider_id: string;
  requested_at: number;
  outcome: string;
  latency_ms: number | null;
  charged_micros: number;
};

const SESSION_STORAGE = "sunroute_marketplace_session";
const control = "min-h-10 rounded-lg border border-input bg-card px-3 text-sm text-foreground";

export function Marketplace({ onTry }: { onTry?: () => void } = {}) {
  const [session, setSession] = useState<Session | null>(null);
  const [listings, setListings] = useState<Listing[]>([]);
  const [selection, setSelection] = useState("");
  const [history, setHistory] = useState<RequestRecord[]>([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const selected = listings.find((listing) => listing.id === selection);
  const providerId = selected?.owned_by;
  const [evidence, setEvidence] = useState<{ provider: string; checks: Check[] | null }>();
  const [evidenceRevision, setEvidenceRevision] = useState(0);

  async function loadListings() {
    const { data } = await marketplaceApi<{ data: Listing[] }>("models");
    setListings(data);
    setSelection((current) => data.some((item) => item.id === current) ? current : data[0]?.id ?? "");
  }

  useEffect(() => {
    try {
      const saved = JSON.parse(sessionStorage.getItem(SESSION_STORAGE) || "null") as Session | null;
      if (saved && saved.expires_at > Date.now() / 1000) setSession(saved);
    } catch {
      sessionStorage.removeItem(SESSION_STORAGE);
    }
    void loadListings().catch((err: Error) => setError(err.message)).finally(() => setLoading(false));
  }, []);

  async function startSession() {
    if (session && session.expires_at > Date.now() / 1000) return session.api_key;
    const next = await marketplaceApi<Session>("sessions", { method: "POST" });
    sessionStorage.setItem(SESSION_STORAGE, JSON.stringify(next));
    setSession(next);
    return next.api_key;
  }

  async function loadHistory(token: string) {
    const { data } = await marketplaceApi<{ data: RequestRecord[] }>("requests", { token });
    setHistory(data);
  }

  useEffect(() => {
    if (!session) return;
    void loadHistory(session.api_key).catch((err: Error) => setError(err.message));
  }, [session]);

  useEffect(() => {
    if (!providerId) return;
    let active = true;
    void marketplaceApi<{ data: Check[] }>(`providers/${encodeURIComponent(providerId)}/evidence`)
      .then(({ data }) => { if (active) setEvidence({ provider: providerId, checks: data }); })
      .catch(() => { if (active) setEvidence({ provider: providerId, checks: null }); });
    return () => { active = false; };
  }, [providerId, evidenceRevision]);

  const checks = evidence && evidence.provider === providerId ? evidence.checks : undefined;
  return (
    <div className="grid gap-8">
      <PageHeader title="Free inference marketplace" description="Compare free listings, try a model, or list an endpoint you operate" />
      <section aria-labelledby="marketplace-listings" className="grid gap-3">
        <h2 id="marketplace-listings" className="m-0 text-base font-medium">Compare listings</h2>
        <div className="overflow-x-auto rounded-xl border border-border bg-card">
          <table className="w-full border-collapse text-left text-sm">
            <thead className="text-muted-foreground">
              <tr>{["Model", "Provider", "Price", "Observed reliability"].map((label) =>
                <th className="px-4 py-3 font-medium" scope="col" key={label}>{label}</th>)}</tr>
            </thead>
            <tbody>
              {listings.map((listing) => (
                <tr key={listing.id} className="border-t border-border">
                  <th scope="row" className="px-4 py-3 font-mono font-medium">{listing.model_slug}</th>
                  <td className="px-4 py-3">{listing.provider_name}</td>
                  <td className="px-4 py-3">{listing.price_basis === "verified_free" ? "Independently verified free" : "Provider-declared free"}</td>
                  <td className="px-4 py-3">
                    {listing.observed_requests === 0 ? "No observations" :
                      `${listing.observed_completed}/${listing.observed_requests} completed · ${listing.observation_window_secs / 86400} days`}
                  </td>
                </tr>
              ))}
              {listings.length === 0 && <tr><td colSpan={4} className="border-t border-border p-4 text-muted-foreground">
                {loading ? "Loading listings…" : "No eligible free listings yet"}
              </td></tr>}
            </tbody>
          </table>
        </div>
        <p className="m-0 text-sm text-muted-foreground">A free declaration is supplied by the provider. Eligibility does not indicate live upstream capacity.</p>
      </section>
      <section aria-labelledby="marketplace-chat" className="grid gap-3 rounded-xl border border-border bg-card p-4 sm:p-6">
        <h2 id="marketplace-chat" className="m-0 text-base font-medium">Try a free model</h2>
        <p className="m-0 text-sm text-muted-foreground">Chat with a listing in Chat. A free session opens without a wallet, and each reply comes with a signed receipt.</p>
        {onTry && <Button className="justify-self-start" onClick={onTry}>Open Chat on the marketplace</Button>}
        <label className="grid gap-2 text-sm">Provider to inspect
          <select className={control} value={selection} onChange={(event) => setSelection(event.target.value)} disabled={!listings.length}>
            {!listings.length && <option value="">No eligible listings</option>}
            {listings.map((listing) => <option key={listing.id} value={listing.id}>{listing.model_slug} — {listing.provider_name}</option>)}
          </select>
        </label>
        {error && <p role="alert" className="m-0 text-sm text-destructive">{error}</p>}
        {selected && <div className="grid gap-2 border-t border-border pt-4 text-sm">
          <h3 className="m-0 font-medium">Evidence for {selected.provider_name}</h3>
          <p className="m-0 text-muted-foreground">A canary can detect a specific leak; it cannot prove zero retention.</p>
          {checks?.map((check) => <a key={check.audit_id} href={`/v1/receipts/${encodeURIComponent(check.audit_id)}/og.svg`} className="underline">
            {check.model_slug} · {new Date(check.created_at * 1000).toLocaleDateString()} · {check.latency_ms} ms · {check.fingerprint_passed ? "Fingerprint check passed" : "Fingerprint check failed"} · {check.canary_breached ? "Canary triggered" : "No canary trigger observed"}
          </a>)}
          {!checks?.length && <span className="text-muted-foreground">
            {checks === undefined ? "Loading evidence…" : checks === null ? "Evidence unavailable" : "No audit receipts available"}
          </span>}
        </div>}
      </section>
      <section aria-labelledby="marketplace-history" className="grid gap-3">
        <h2 id="marketplace-history" className="m-0 text-base font-medium">Your request records</h2>
        <p className="m-0 text-sm text-muted-foreground">Gateway metadata for this session</p>
        {history.length === 0 && <p className="m-0 text-sm text-muted-foreground">No requests in this session</p>}
        {history.map((record) => <div key={record.id} className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border px-4 py-3 text-sm">
          <div className="grid min-w-0 gap-1">
            <span className="break-words">{record.upstream_model_id} · {record.outcome.replaceAll("_", " ")}</span>
            <span className="break-all font-mono text-xs text-muted-foreground">
              {record.provider_id} · {new Date(record.requested_at * 1000).toLocaleString()} · {record.latency_ms ?? "—"} ms · ${(record.charged_micros / 1e6).toFixed(6)}
            </span>
          </div>
          <Button variant="ghost" onClick={() => {
            if (!session) return;
            void marketplaceApi(`requests/${encodeURIComponent(record.id)}`, { token: session.api_key, method: "DELETE" })
              .then(() => loadHistory(session.api_key)).catch((err: Error) => setError(err.message));
          }}>Delete record</Button>
        </div>)}
      </section>
      <MarketplaceProvider startSession={startSession} onChange={async () => {
        await loadListings();
        setEvidenceRevision((revision) => revision + 1);
      }} />
    </div>
  );
}
