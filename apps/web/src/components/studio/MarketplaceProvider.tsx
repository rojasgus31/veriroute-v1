"use client";

import { useState, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { marketplaceApi } from "./marketplaceApi";

type ManagedListing = { model_slug: string; upstream_model_id: string; enabled: boolean; eligible: boolean };

export function MarketplaceProvider({ startSession, onChange }: {
  startSession: () => Promise<string>;
  onChange: () => Promise<void>;
}) {
  const [name, setName] = useState("");
  const [endpoint, setEndpoint] = useState("");
  const [provider, setProvider] = useState("");
  const [key, setKey] = useState("");
  const [issuedKey, setIssuedKey] = useState("");
  const [listings, setListings] = useState<ManagedListing[] | null>(null);
  const [slug, setSlug] = useState("");
  const [upstream, setUpstream] = useState("");
  const [enabled, setEnabled] = useState(true);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const base = `providers/${encodeURIComponent(provider.trim())}`;

  async function act(fn: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    setNotice("");
    setError("");
    try {
      await fn();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Provider request failed");
    } finally {
      setBusy(false);
    }
  }

  async function load() {
    const { data } = await marketplaceApi<{ data: ManagedListing[] }>(`${base}/manage`, { token: key.trim() });
    setListings(data);
  }

  function register(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void act(async () => {
      const result = await marketplaceApi<{ provider_id: string; management_key: string }>("providers", {
        method: "POST", token: await startSession(), body: { name, endpoint_url: endpoint },
      });
      setProvider(result.provider_id);
      setKey(result.management_key);
      setIssuedKey(result.management_key);
      setListings([]);
      setNotice("Provider registered");
    });
  }

  function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void act(async () => {
      await marketplaceApi(`${base}/models/${encodeURIComponent(slug.trim())}`, {
        method: "PUT", token: key.trim(), body: { upstream_model_id: upstream, enabled },
      });
      setNotice("Listing saved");
      await Promise.all([load(), onChange()]);
    });
  }

  return (
    <section aria-labelledby="marketplace-provider" className="grid gap-4 border-t border-border pt-6">
      <h2 id="marketplace-provider" className="m-0 scroll-mt-20 text-base font-medium">List free inference</h2>
      <p className="m-0 text-sm text-muted-foreground">Register a public HTTPS endpoint you operate that accepts chat requests without a gateway key. No payout wallet is needed.</p>
      <details className="rounded-xl border border-border bg-card p-4">
        <summary className="cursor-pointer text-sm font-medium">Register an endpoint</summary>
        <form onSubmit={register} className="mt-4 grid gap-3">
          <label className="grid gap-2 text-sm">Provider name<Input required value={name} maxLength={100} onChange={(e) => setName(e.target.value)} /></label>
          <label className="grid gap-2 text-sm">HTTPS API base URL<Input required type="url" value={endpoint} onChange={(e) => setEndpoint(e.target.value)} /></label>
          <Button type="submit" disabled={busy} className="justify-self-start">Register provider</Button>
        </form>
      </details>
      {issuedKey && (
        <div className="grid gap-2 rounded-lg border border-border p-4 text-sm">
          <span>Save your provider ID and management key now. The key cannot be retrieved later.</span>
          <code className="break-all text-muted-foreground">{provider}<br />{issuedKey}</code>
          <Button variant="outline" className="justify-self-start" onClick={() => setIssuedKey("")}>Hide key</Button>
        </div>
      )}
      <details open={listings !== null ? true : undefined} className="rounded-xl border border-border bg-card p-4">
        <summary className="cursor-pointer text-sm font-medium">Manage listings</summary>
        <form className="mt-4 grid gap-3" onSubmit={(event) => {
          event.preventDefault();
          void act(load);
        }}>
          <label className="grid gap-2 text-sm">Provider ID<Input required value={provider} onChange={(e) => { setProvider(e.target.value); setListings(null); setIssuedKey(""); }} /></label>
          <label className="grid gap-2 text-sm">Management key<Input required type="password" autoComplete="off" value={key} onChange={(e) => { setKey(e.target.value); setListings(null); }} /></label>
          <Button type="submit" variant="outline" disabled={busy} className="justify-self-start">Load listings</Button>
        </form>
        {listings && <div className="mt-4 grid gap-4 border-t border-border pt-4">
          {listings.map((listing) => <div key={listing.model_slug} className="flex flex-wrap items-center justify-between gap-2 text-sm">
            <span className="break-all">{listing.model_slug} · {listing.eligible ? "Eligible" : listing.enabled ? "Unavailable" : "Disabled"}</span>
            <div className="flex flex-wrap gap-2">
              <Button variant="ghost" onClick={() => {
                setSlug(listing.model_slug);
                setUpstream(listing.upstream_model_id);
                setEnabled(listing.enabled);
              }}>Edit listing</Button>
              <Button variant="outline" disabled={busy || !listing.eligible} onClick={() => void act(async () => {
                await marketplaceApi(`${base}/checks`, {
                  method: "POST", token: key.trim(), body: { model_slug: listing.model_slug },
                });
                setNotice("Check recorded in provider evidence");
                await Promise.all([load(), onChange()]);
              })}>Run check</Button>
            </div>
          </div>)}
          <form onSubmit={save} className="grid gap-3">
            <label className="grid gap-2 text-sm">Listing name<Input required pattern="[A-Za-z0-9_.\-]+" value={slug} onChange={(e) => setSlug(e.target.value)} /></label>
            <label className="grid gap-2 text-sm">Exact upstream model ID<Input required value={upstream} onChange={(e) => setUpstream(e.target.value)} /></label>
            <p className="m-0 text-xs text-muted-foreground">Use a new listing name for a different upstream model to keep their evidence separate.</p>
            <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={enabled} onChange={(e) => setEnabled(e.target.checked)} /> List as provider-declared free</label>
            <Button type="submit" disabled={busy} className="justify-self-start">Save listing</Button>
          </form>
          <div className="flex flex-wrap gap-2">
            <Button variant="outline" disabled={busy} onClick={() => void act(async () => {
              const result = await marketplaceApi<{ management_key: string }>(`${base}/manage`, { token: key.trim(), method: "POST" });
              setKey(result.management_key);
              setIssuedKey(result.management_key);
              setNotice("Management key replaced");
            })}>Rotate key</Button>
            <Button variant="outline" disabled={busy} onClick={() => {
              if (!window.confirm("Revoke this key and permanently disable all listings for this provider?")) return;
              void act(async () => {
                await marketplaceApi(`${base}/manage`, { token: key.trim(), method: "DELETE" });
                setKey("");
                setIssuedKey("");
                setListings(null);
                setNotice("Management key revoked and listings disabled");
                await onChange();
              });
            }}>Revoke key</Button>
          </div>
        </div>}
      </details>
      {notice && <p role="status" className="m-0 text-sm text-muted-foreground">{notice}</p>}
      {error && <p role="alert" className="m-0 text-sm text-destructive">{error}</p>}
    </section>
  );
}
