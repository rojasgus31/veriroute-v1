"use client";

import { useState } from "react";
import { CheckIcon, CopyIcon, FileTextIcon, NetworkIcon, TriangleAlertIcon } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { cn } from "@/lib/utils";
import { EmptyState, Field, PageHeader, PendingButton, Spinner, TAP } from "./parts";
import { RouteMap } from "./RouteMap";
import { useWalletEnv, type Provider, type Studio } from "./useStudio";


/* -------------------------------- Providers -------------------------------- */

function ProviderRow({ s, p, onKey }: { s: Studio; p: Provider; onKey: (p: Provider) => void }) {
  const removed = p.canary_breached;
  const needsKey = !removed && p.ready === false;
  return (
    <li className="flex flex-col gap-3 px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-2">
          <span className="font-medium">{p.name}</span>
          <Badge variant={removed ? "destructive" : needsKey ? "secondary" : "default"}>
            {removed ? "Removed" : needsKey ? "Needs key" : "Ready"}
          </Badge>
        </div>
        <div className="mt-1 truncate font-mono text-xs text-muted-foreground">{p.endpoint_url}</div>
        <div className="mt-0.5 flex items-center gap-2 text-xs text-muted-foreground">
          <span className="tabular-nums">
            {p.unrated
              ? "Unrated, not enough checks yet"
              : p.samples === undefined
                ? `Trust ${p.trust_score}/100`
                : `Trust ${p.trust_score}/100 from ${p.samples} checks`}
          </span>
          <span aria-hidden className="h-1 w-16 overflow-hidden rounded-full bg-muted">
            <span className={cn("block h-full", removed ? "bg-destructive" : "bg-primary")} style={{ width: `${Math.max(0, Math.min(100, p.trust_score))}%` }} />
          </span>
        </div>
      </div>
      <div className="flex gap-2">
        {p.provider_id !== "seed_sunroute_sandbox" && (
          <Button variant="outline" className={cn(TAP, "flex-1 sm:flex-none")} onClick={() => onKey(p)}>API key</Button>
        )}
        <PendingButton className="flex-1 sm:flex-none" disabled={removed || needsKey} onAction={() => s.audit(p)}>
          Run check
        </PendingButton>
      </div>
    </li>
  );
}

function RowSkeletons() {
  return (
    <ul aria-hidden className="m-0 grid list-none divide-y p-0">
      {[0, 1, 2].map((i) => (
        <li key={i} className="grid gap-2 px-4 py-3.5">
          <Skeleton className="h-4 w-40" />
          <Skeleton className="h-3 w-3/4" />
          <Skeleton className="h-3 w-24" />
        </li>
      ))}
    </ul>
  );
}

function AddProvider({ s, onKey }: { s: Studio; onKey: (p: Provider) => void }) {
  const [f, setF] = useState({
    name: "", endpoint_url: "", payout_wallet: s.wallet ?? "",
    model_slug: "", upstream_model_id: "", price: "",
  });
  const [busy, setBusy] = useState(false);
  const set = (k: keyof typeof f) => (e: React.ChangeEvent<HTMLInputElement>) => setF({ ...f, [k]: e.target.value });
  const wallet = f.payout_wallet || s.wallet || "";

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    try {
      const id = await s.registerProvider({
        name: f.name, endpoint_url: f.endpoint_url, payout_wallet: wallet,
        model_slug: f.model_slug, upstream_model_id: f.upstream_model_id || f.model_slug,
        price_micros_per_million: Math.round(Number(f.price) * 1_000_000),
      });
      if (!id) return;
      onKey({ provider_id: id, name: f.name, endpoint_url: f.endpoint_url.replace(/\/+$/, ""), trust_score: 85, canary_breached: false, is_seeded: false, ready: false });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Register a provider</CardTitle>
        <CardDescription>Any OpenAI-compatible endpoint over HTTPS. You add its API key next.</CardDescription>
      </CardHeader>
      <CardContent>
        <form onSubmit={submit} className="grid max-w-xl gap-4">
          <Field id="n" label="Provider name"><Input id="n" required className="h-11 sm:h-9" value={f.name} onChange={set("name")} /></Field>
          <Field id="e" label="API base URL (HTTPS)"><Input id="e" required type="url" className="h-11 sm:h-9" value={f.endpoint_url} onChange={set("endpoint_url")} placeholder="https://api.openai.com/v1" /></Field>
          <Field id="w" label="Payout wallet (Solana)"><Input id="w" required value={wallet} onChange={set("payout_wallet")} className="h-11 font-mono sm:h-9" /></Field>
          <div className="grid gap-4 sm:grid-cols-2">
            <Field id="s" label="Model name in SunRoute"><Input id="s" required className="h-11 sm:h-9" value={f.model_slug} onChange={set("model_slug")} placeholder="gemma-26b-free" /></Field>
            <Field id="u" label="Provider's exact model ID"><Input id="u" className="h-11 sm:h-9" value={f.upstream_model_id} onChange={set("upstream_model_id")} placeholder="google/gemma-4-26b-a4b-it:free" />
              <p className="m-0 text-xs text-muted-foreground">Copy it from the provider's model list. It is not the provider's name.</p></Field>
          </div>
          <Field id="p" label="USD per million tokens" hint="Use the rate published by your provider. Enter 0 only if the model is free.">
            <Input id="p" type="number" min={0} max={1_000_000} step={0.000001} required inputMode="decimal" className="h-11 tabular-nums sm:h-9" value={f.price} onChange={set("price")} />
          </Field>
          <Button type="submit" disabled={busy} className={cn(TAP, "justify-self-start")}>
            {busy && <Spinner />}
            Register provider
          </Button>
        </form>
      </CardContent>
    </Card>
  );
}

function Receipt({ s, a }: { s: Studio; a: Studio["audits"][number] }) {
  const [loaded, setLoaded] = useState(false);
  return (
    <Card size="sm">
      <CardContent className="grid gap-3">
        <div className="relative aspect-[1200/630] overflow-hidden rounded-lg bg-muted">
          {!loaded && <Skeleton className="absolute inset-0 rounded-none" />}
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img
            src={`/v1/receipts/${encodeURIComponent(a.audit_id)}/og.svg?t=${a.canary_breached ? 1 : 0}`}
            alt={`Check receipt for ${a.provider_name}`}
            onLoad={() => setLoaded(true)}
            onError={() => setLoaded(true)}
            className={cn("absolute inset-0 h-full w-full object-cover transition-opacity", loaded ? "opacity-100" : "opacity-0")}
          />
        </div>
        <div className="flex items-center justify-between gap-2 text-xs text-muted-foreground">
          <span className="min-w-0 truncate font-mono tabular-nums">{a.model_slug} · {a.latency_ms} ms</span>
          {s.demoMode && !a.canary_breached && (
            <PendingButton size="sm" variant="destructive" className="h-9 shrink-0 sm:h-7" onAction={() => s.simulateLeak(a)}>
              Simulate leak
            </PendingButton>
          )}
        </div>
      </CardContent>
    </Card>
  );
}

export function ProvidersView({ s, onKey, onOpenRouter, onOpenChat, openRouterSaved, openRouterModels }: {
  s: Studio;
  onKey: (p: Provider) => void;
  onOpenRouter: () => void;
  onOpenChat: () => void;
  openRouterSaved: boolean;
  openRouterModels: number | null;
}) {
  const [tab, setTab] = useState("list");
  const shown = s.providers.filter((p) => !p.marketplace_managed && (p.provider_id !== "seed_sunroute_sandbox" || s.demoMode));
  return (
    <div>
      <PageHeader title="Providers" description="Who can serve requests, and the signed checks that keep them honest." />
      <Tabs value={tab} onValueChange={(v) => setTab(String(v))} className="flex-col">
        <TabsList className="h-11 w-full sm:h-9 sm:w-fit">
          <TabsTrigger value="list" className="min-h-9">Providers</TabsTrigger>
          <TabsTrigger value="add" className="min-h-9">Add</TabsTrigger>
          <TabsTrigger value="receipts" className="min-h-9">Receipts</TabsTrigger>
        </TabsList>

        <TabsContent value="list" className="grid gap-4 pt-4">
          {openRouterSaved && <Card>
            <CardHeader>
              <CardTitle>OpenRouter</CardTitle>
              <CardDescription>Personal connection · {openRouterModels === null
                ? "Reconnect to load models" : `${openRouterModels} free chat models available`}</CardDescription>
            </CardHeader>
            <CardContent>
              <Button variant="outline" onClick={openRouterModels === null ? onOpenRouter : onOpenChat}>
                {openRouterModels === null ? "Manage connection" : "Open Chat"}
              </Button>
            </CardContent>
          </Card>}
          {s.booting ? (
            <>
              <Skeleton className="h-48 w-full rounded-xl" />
              <Card className="py-0"><RowSkeletons /></Card>
            </>
          ) : shown.length === 0 && openRouterSaved ? null : shown.length === 0 ? (
            <EmptyState
              icon={NetworkIcon}
              title="No providers yet"
              action={<Button className={TAP} onClick={() => setTab("add")}>Add a provider</Button>}
            >
              Add an OpenAI-compatible endpoint to start routing requests.
            </EmptyState>
          ) : (
            <>
              <div className="hidden sm:block"><RouteMap providers={shown} /></div>
              <Card className="py-0">
                <ul className="m-0 grid list-none divide-y p-0">
                  {shown.map((p) => <ProviderRow key={p.provider_id} s={s} p={p} onKey={onKey} />)}
                </ul>
              </Card>
            </>
          )}
          {s.demoMode && (
            <PendingButton variant="ghost" className="justify-self-start" onAction={() => s.resetDemo()}>
              Restore demo providers
            </PendingButton>
          )}
        </TabsContent>

        <TabsContent value="add" className="grid gap-4 pt-4">
          <Card>
            <CardHeader>
              <CardTitle>Connect OpenRouter</CardTitle>
              <CardDescription>Find the models and prices available to your API key.</CardDescription>
            </CardHeader>
            <CardContent>
              <Button onClick={onOpenRouter}>{openRouterSaved ? "Manage OpenRouter" : "Connect OpenRouter"}</Button>
            </CardContent>
          </Card>
          <details className="rounded-xl border border-border p-4">
            <summary className="cursor-pointer text-sm font-medium">Advanced: register a custom endpoint</summary>
            <div className="mt-4">
              <AddProvider s={s} onKey={(p) => { setTab("list"); onKey(p); }} />
            </div>
          </details>
        </TabsContent>

        <TabsContent value="receipts" className="pt-4">
          {s.booting ? (
            <div className="grid gap-4 sm:grid-cols-2">
              {[0, 1].map((i) => <Skeleton key={i} className="aspect-[1200/630] w-full rounded-xl" />)}
            </div>
          ) : s.audits.length === 0 ? (
            <EmptyState
              icon={FileTextIcon}
              title="No receipts yet"
              action={<Button variant="outline" className={TAP} onClick={() => setTab("list")}>Go to providers</Button>}
            >
              Run a check on a ready provider to create a signed receipt.
            </EmptyState>
          ) : (
            <div className="grid gap-4 sm:grid-cols-2">
              {s.audits.map((a) => <Receipt key={a.audit_id} s={s} a={a} />)}
            </div>
          )}
        </TabsContent>
      </Tabs>
    </div>
  );
}

/* --------------------------------- Account --------------------------------- */

function CopyButton({ value }: { value: string }) {
  const [done, setDone] = useState(false);
  return (
    <Button
      type="button"
      variant="outline"
      aria-label="Copy API key"
      className="size-11 shrink-0 sm:size-9"
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(value);
          setDone(true);
          window.setTimeout(() => setDone(false), 1500);
        } catch { /* clipboard blocked */ }
      }}
    >
      {done ? <CheckIcon /> : <CopyIcon />}
    </Button>
  );
}

function Hint({ children }: { children: React.ReactNode }) {
  return (
    <div role="note" className="flex gap-2 rounded-lg border bg-muted/40 p-3 text-xs leading-relaxed text-muted-foreground">
      <TriangleAlertIcon aria-hidden className="mt-0.5 size-3.5 shrink-0" />
      <div className="grid gap-1">{children}</div>
    </div>
  );
}

export function AccountView({
  s, operatorToken, setOperatorToken,
}: { s: Studio; operatorToken: string; setOperatorToken: (v: string) => void }) {
  const env = useWalletEnv();
  const short = s.wallet ? `${s.wallet.slice(0, 4)}…${s.wallet.slice(-4)}` : null;
  return (
    <div>
      <PageHeader title="Account" description="Your wallet, session and credit balance." />
      <div className="grid max-w-xl gap-4">
        <Card>
          <CardHeader>
            <CardTitle>Wallet</CardTitle>
            <CardDescription>
              Use Solana <span className="font-mono">{s.cluster}</span>. Devnet tokens have no value.
            </CardDescription>
          </CardHeader>
          <CardContent className="grid gap-4 text-sm">
            <div className="grid gap-1">
              <span className="text-xs text-muted-foreground">Connected address</span>
              {s.booting ? (
                <Skeleton className="h-5 w-48" />
              ) : (
                <p className="m-0 break-all font-mono text-xs" title={s.wallet ?? undefined}>
                  {s.wallet ?? "Not connected"}
                </p>
              )}
            </div>
            <div className="grid gap-2 sm:grid-cols-2">
              <PendingButton variant={s.wallet || !env.phantom ? "outline" : "default"} onAction={() => s.connectWallet("phantom")}>
                {env.phantom ? "Connect Phantom" : "Phantom not found"}
              </PendingButton>
              <PendingButton variant="outline" onAction={() => s.connectWallet("solflare")}>
                {env.solflare ? "Connect Solflare" : "Solflare not found"}
              </PendingButton>
            </div>
            {s.wallet && (
              <PendingButton variant="ghost" className="justify-self-start" onAction={() => s.disconnectWallet()}>
                Disconnect {short}
              </PendingButton>
            )}
            {env.braveShadow && (
              <Hint>
                <p className="m-0 font-medium text-foreground">Brave Wallet is blocking Phantom</p>
                <p className="m-0">In Brave, open Settings, then Web3, and set the default Solana wallet to your extension. Reload this page afterwards.</p>
              </Hint>
            )}
            {s.cluster === "devnet" && (
              <Hint>
                <p className="m-0">For Devnet in Phantom, open Settings, then Developer Settings, and turn on Testnet Mode.</p>
              </Hint>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>Session</CardTitle>
            <CardDescription>The API key is bound to your wallet.</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-4 text-sm">
            <div className="flex items-baseline justify-between gap-3 border-b pb-3">
              <span className="text-muted-foreground">Credit balance</span>
              {s.booting ? <Skeleton className="h-6 w-24" /> : <span className="font-mono text-lg tabular-nums">${s.balanceUsd.toFixed(4)}</span>}
            </div>
            {s.booting ? (
              <Skeleton className="h-11 w-full sm:h-9" />
            ) : s.apiKey ? (
              <Field id="k" label="Your SunRoute API key">
                <div className="flex gap-2">
                  <Input id="k" readOnly value={s.apiKey} className="h-11 min-w-0 flex-1 font-mono sm:h-9" />
                  <CopyButton value={s.apiKey} />
                </div>
              </Field>
            ) : s.demoMode === false ? (
              <>
                <Field id="t" label="Operator token">
                  <Input id="t" type="password" autoComplete="off" className="h-11 sm:h-9" value={operatorToken} onChange={(e) => setOperatorToken(e.target.value)} />
                  <p className="m-0 text-xs text-muted-foreground">The password you set for this gateway, <span className="font-mono">SUNROUTE_OPERATOR_TOKEN</span> in the <span className="font-mono">.env</span> file. Only the operator can start sessions and change provider keys.</p>
                </Field>
                <PendingButton className="justify-self-start" disabled={!s.wallet || !operatorToken} onAction={() => s.startSession(s.wallet, operatorToken)}>
                  Start session
                </PendingButton>
                {!s.wallet && <p className="m-0 text-muted-foreground">Connect a wallet first.</p>}
              </>
            ) : (
              <PendingButton className="justify-self-start" onAction={() => s.startSession(s.wallet)}>
                Start demo session
              </PendingButton>
            )}
          </CardContent>
        </Card>
      </div>
    </div>
  );
}
