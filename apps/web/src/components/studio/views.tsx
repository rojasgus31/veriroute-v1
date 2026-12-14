"use client";

import { useEffect, useRef, useState } from "react";
import { ArrowUpIcon, CheckIcon, CopyIcon, FileTextIcon, MessageSquareIcon, NetworkIcon, TriangleAlertIcon } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Textarea } from "@/components/ui/textarea";
import { cn } from "@/lib/utils";
import { EmptyState, Field, PageHeader, PendingButton, Spinner, TAP } from "./parts";
import { RouteMap } from "./RouteMap";
import { useWalletEnv, type Provider, type Studio } from "./useStudio";

const OPENROUTER = "https://openrouter.ai/api/v1";

/* ---------------------------------- Chat ---------------------------------- */

export function ChatView({ s, onNeedKey, goto }: { s: Studio; onNeedKey: () => void; goto: (v: "providers" | "account") => void }) {
  const [prompt, setPrompt] = useState("");
  const endRef = useRef<HTMLDivElement>(null);
  const items = s.models.map((m) => ({
    value: m.id,
    label: `${m.id}${m.ready === false ? " (key needed)" : ""}`,
  }));
  const noSession = !s.apiKey;
  const canSend = !s.sending && !noSession && !!s.selectedModel && !!prompt.trim();

  useEffect(() => {
    endRef.current?.scrollIntoView({ block: "end" });
  }, [s.messages.length, s.sending]);

  function submit() {
    if (!canSend) return;
    const text = prompt;
    setPrompt("");
    void s.send(text);
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PageHeader title="Chat" description="Requests go to the highest-trust provider that is ready." />

      <div className="mb-4 flex flex-col gap-1.5 sm:flex-row sm:items-center sm:gap-3">
        <span id="model-label" className="shrink-0 text-sm text-muted-foreground">Model</span>
        {s.booting ? (
          <Skeleton className="h-11 w-full rounded-lg sm:h-9 sm:w-80" />
        ) : s.models.length === 0 ? (
          <span className="text-sm text-muted-foreground">No models registered</span>
        ) : (
          <Select
            items={items}
            value={s.selectedModel}
            onValueChange={(v) => {
              if (!v) return;
              s.setSelectedModel(v);
              if (s.models.find((m) => m.id === v)?.ready === false) onNeedKey();
            }}
          >
            <SelectTrigger aria-labelledby="model-label" className="h-11 w-full sm:h-9 sm:w-80">
              <SelectValue placeholder="Choose a model" />
            </SelectTrigger>
            <SelectContent>
              {items.map((i) => (
                <SelectItem key={i.value} value={i.value}>{i.label}</SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      </div>

      <div className="flex flex-1 flex-col gap-4 pb-4" aria-live="polite">
        {s.messages.length === 0 && !s.sending && (
          s.booting ? (
            <div className="grid gap-3">
              <Skeleton className="h-4 w-2/3" />
              <Skeleton className="h-4 w-1/2" />
            </div>
          ) : s.models.length === 0 ? (
            <EmptyState
              icon={NetworkIcon}
              title="No models yet"
              action={<Button className={TAP} onClick={() => goto("providers")}>Add a provider</Button>}
            >
              Register a provider, then add its API key. Its models show up here.
            </EmptyState>
          ) : noSession ? (
            <EmptyState
              icon={MessageSquareIcon}
              title="Start a session to chat"
              action={<Button className={TAP} onClick={() => goto("account")}>Open account</Button>}
            >
              A session gives you an API key and a credit balance.
            </EmptyState>
          ) : (
            <EmptyState icon={MessageSquareIcon} title="Ask anything">
              Each reply comes with a receipt showing the provider, its trust score and what it cost.
            </EmptyState>
          )
        )}

        {s.messages.map((m, i) => (
          <div
            key={i}
            className={cn(
              "text-[15px] leading-relaxed",
              m.role === "user"
                ? "max-w-[85%] self-end rounded-2xl rounded-br-md border bg-muted px-4 py-2.5"
                : "max-w-[92%] self-start whitespace-pre-wrap"
            )}
          >
            <span className="whitespace-pre-wrap break-words">{m.text}</span>
            {m.receipt && (
              <div className="mt-2 break-words font-mono text-xs tabular-nums text-muted-foreground">
                <span className="mr-1.5 inline-block size-1.5 rounded-full bg-primary align-middle" />
                {m.receipt}
              </div>
            )}
          </div>
        ))}

        {s.sending && (
          <div role="status" className="flex items-center gap-2 self-start text-sm text-muted-foreground">
            <Spinner />
            Routing your request…
          </div>
        )}
        <div ref={endRef} />
      </div>

      <div className="sticky bottom-0 -mx-4 border-t bg-background px-4 pb-[max(0.75rem,env(safe-area-inset-bottom))] pt-3 sm:-mx-6 sm:px-6 lg:mx-0 lg:px-0">
        {noSession && !s.booting && s.messages.length > 0 && (
          <p className="m-0 mb-2 text-sm text-muted-foreground">Start a session in Account to send messages.</p>
        )}
        <div className="flex items-end gap-2">
          <Textarea
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                submit();
              }
            }}
            placeholder="Message the model"
            aria-label="Message"
            rows={1}
            className="max-h-40 min-h-11 flex-1 resize-none"
          />
          <Button onClick={submit} disabled={!canSend} aria-label="Send message" className="size-11 shrink-0 sm:size-10">
            {s.sending ? <Spinner /> : <ArrowUpIcon />}
          </Button>
        </div>
      </div>
    </div>
  );
}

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
            {p.unrated ? "Unrated, not enough checks yet" : `Trust ${p.trust_score}/100 from ${p.samples ?? 0} checks`}
          </span>
          <span aria-hidden className="h-1 w-16 overflow-hidden rounded-full bg-muted">
            <span className={cn("block h-full", removed ? "bg-destructive" : "bg-primary")} style={{ width: `${Math.max(0, Math.min(100, p.trust_score))}%` }} />
          </span>
        </div>
      </div>
      <div className="flex gap-2">
        {p.provider_id !== "seed_solroute_sandbox" && (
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
    model_slug: "", upstream_model_id: "", price: "0",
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
        price_micros_per_million: Number(f.price),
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
          <Button type="button" variant="outline" className={cn(TAP, "justify-self-start")} onClick={() => setF({ ...f, name: f.name || "OpenRouter", endpoint_url: OPENROUTER })}>
            Use OpenRouter preset
          </Button>
          <Field id="n" label="Provider name"><Input id="n" required className="h-11 sm:h-9" value={f.name} onChange={set("name")} /></Field>
          <Field id="e" label="API base URL (HTTPS)"><Input id="e" required type="url" className="h-11 sm:h-9" value={f.endpoint_url} onChange={set("endpoint_url")} placeholder="https://api.openai.com/v1" /></Field>
          <Field id="w" label="Payout wallet (Solana)"><Input id="w" required value={wallet} onChange={set("payout_wallet")} className="h-11 font-mono sm:h-9" /></Field>
          <div className="grid gap-4 sm:grid-cols-2">
            <Field id="s" label="Model name in SolRoute"><Input id="s" required className="h-11 sm:h-9" value={f.model_slug} onChange={set("model_slug")} placeholder="gemma-26b-free" /></Field>
            <Field id="u" label="Provider's exact model ID"><Input id="u" className="h-11 sm:h-9" value={f.upstream_model_id} onChange={set("upstream_model_id")} placeholder="google/gemma-4-26b-a4b-it:free" />
              <p className="m-0 text-xs text-muted-foreground">Copy it from the provider's model list. It is not the provider's name.</p></Field>
          </div>
          <Field id="p" label="Price per million tokens" hint="In micro-USD. 0 means free.">
            <Input id="p" type="number" min={0} required inputMode="numeric" className="h-11 tabular-nums sm:h-9" value={f.price} onChange={set("price")} />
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

export function ProvidersView({ s, onKey }: { s: Studio; onKey: (p: Provider) => void }) {
  const [tab, setTab] = useState("list");
  const shown = s.providers.filter((p) => p.provider_id !== "seed_solroute_sandbox" || s.demoMode);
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
          {s.booting ? (
            <>
              <Skeleton className="h-48 w-full rounded-xl" />
              <Card className="py-0"><RowSkeletons /></Card>
            </>
          ) : shown.length === 0 ? (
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

        <TabsContent value="add" className="pt-4">
          <AddProvider s={s} onKey={(p) => { setTab("list"); onKey(p); }} />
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
              <Field id="k" label="Your SolRoute API key">
                <div className="flex gap-2">
                  <Input id="k" readOnly value={s.apiKey} className="h-11 min-w-0 flex-1 font-mono sm:h-9" />
                  <CopyButton value={s.apiKey} />
                </div>
              </Field>
            ) : s.demoMode === false ? (
              <>
                <Field id="t" label="Operator token">
                  <Input id="t" type="password" autoComplete="off" className="h-11 sm:h-9" value={operatorToken} onChange={(e) => setOperatorToken(e.target.value)} />
                  <p className="m-0 text-xs text-muted-foreground">The password you set for this gateway, <span className="font-mono">SOLROUTE_OPERATOR_TOKEN</span> in the <span className="font-mono">.env</span> file. Only the operator can start sessions and change provider keys.</p>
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
