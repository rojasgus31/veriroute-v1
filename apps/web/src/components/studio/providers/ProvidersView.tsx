"use client";

import { useState } from "react";
import { FileTextIcon, NetworkIcon, ShieldCheckIcon, TriangleAlertIcon } from "lucide-react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { cn } from "@/lib/utils";
import { ActionButton, EmptyState, Field, PageHeader, PendingButton, TAP } from "../parts";
import { RouteMap } from "../RouteMap";
import type { CheckResult, Provider, Studio } from "../useStudio";

const OPENROUTER = "https://openrouter.ai/api/v1";
const SANDBOX = "seed_sunroute_sandbox";

type Status = "ready" | "needs-key" | "removed";

const statusOf = (p: Provider): Status => (p.canary_breached ? "removed" : p.ready === false ? "needs-key" : "ready");

const STATUS: Record<Status, { label: string; dot: string }> = {
  ready: { label: "Ready", dot: "bg-primary" },
  "needs-key": { label: "Needs key", dot: "bg-muted-foreground" },
  removed: { label: "Removed", dot: "bg-destructive" },
};

/* ------------------------------- Pieces ------------------------------- */

function StatusLabel({ status }: { status: Status }) {
  return (
    <span className="inline-flex shrink-0 items-center gap-2 whitespace-nowrap text-sm">
      <span aria-hidden className={cn("size-1.5 shrink-0 rounded-full", STATUS[status].dot)} />
      {STATUS[status].label}
    </span>
  );
}

function TrustMeter({ p }: { p: Provider }) {
  if (p.unrated) return <span className="text-sm text-muted-foreground">Unrated</span>;
  const value = Math.max(0, Math.min(100, p.trust_score));
  return (
    <div className="flex items-center gap-3">
      <span className="w-8 font-mono text-sm tabular-nums">{p.trust_score}</span>
      <Progress value={value} aria-label={`Trust ${p.trust_score} of 100`} className="w-24 gap-0" />
    </div>
  );
}

/** The checks a provider's row can have: the Run check result, shown as a structured record. */
function CheckPanel({
  check, onDismiss, onReceipts,
}: { check: CheckResult; onDismiss: () => void; onReceipts: () => void }) {
  const title = check.ok
    ? "Check passed"
    : check.canaryBreached
      ? "Removed after a canary leak"
      : "Check did not run";
  return (
    <Alert
      variant={check.ok ? "default" : "destructive"}
      className="animate-in fade-in-0 slide-in-from-top-1 duration-300"
    >
      {check.ok ? <ShieldCheckIcon /> : <TriangleAlertIcon />}
      <AlertTitle>{title}</AlertTitle>
      <AlertDescription className="grid gap-3">
        {check.ok ? (
          <dl className="m-0 grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-1.5 text-xs text-foreground">
            <dt className="text-muted-foreground">Model</dt>
            <dd className="m-0 min-w-0 truncate font-mono">{check.modelSlug}</dd>
            <dt className="text-muted-foreground">Latency</dt>
            <dd className="m-0 font-mono tabular-nums">{check.latencyMs} ms</dd>
            <dt className="text-muted-foreground">Trust after check</dt>
            <dd className="m-0 font-mono tabular-nums">{check.trust ?? "–"}/100</dd>
            <dt className="text-muted-foreground">Fingerprint</dt>
            <dd className="m-0">{check.fingerprintPassed ? "Matches the advertised model" : "Does not match"}</dd>
            {check.auditId && (
              <>
                <dt className="text-muted-foreground">Receipt</dt>
                <dd className="m-0 min-w-0 truncate font-mono">{check.auditId}</dd>
              </>
            )}
          </dl>
        ) : (
          <p className="m-0">{check.message}</p>
        )}
        <div className="flex flex-wrap gap-2">
          {check.ok && check.auditId && (
            <Button variant="outline" size="sm" onClick={onReceipts}>
              <FileTextIcon data-icon="inline-start" />
              View receipt
            </Button>
          )}
          <Button variant="ghost" size="sm" onClick={onDismiss}>Dismiss</Button>
        </div>
      </AlertDescription>
    </Alert>
  );
}

function RowActions({
  s, p, onKey,
}: { s: Studio; p: Provider; onKey: (p: Provider) => void }) {
  const status = statusOf(p);
  const blocked = status !== "ready";
  return (
    <div className="flex justify-end gap-2">
      {p.provider_id !== SANDBOX && (
        <Button variant="outline" className={TAP} onClick={() => onKey(p)}>API key</Button>
      )}
      <PendingButton
        variant={status === "ready" ? "default" : "outline"}
        disabled={status === "removed" || (status === "needs-key")}
        pendingLabel="Checking"
        onAction={() => s.audit(p)}
        aria-label={blocked ? `Run check on ${p.name} (unavailable)` : `Run check on ${p.name}`}
      >
        Run check
      </PendingButton>
    </div>
  );
}

/* ------------------------------- Lists ------------------------------- */

function ProviderTableRows({
  s, p, check, onKey, onReceipts,
}: { s: Studio; p: Provider; check?: CheckResult; onKey: (p: Provider) => void; onReceipts: () => void }) {
  const status = statusOf(p);
  return (
    <>
      <TableRow>
        <TableCell className="py-3 whitespace-normal">
          <div className="grid min-w-0 gap-0.5">
            <span className="font-medium">{p.name}</span>
            <span className="max-w-sm truncate font-mono text-xs text-muted-foreground">{p.endpoint_url}</span>
          </div>
        </TableCell>
        <TableCell><StatusLabel status={status} /></TableCell>
        <TableCell><TrustMeter p={p} /></TableCell>
        <TableCell className="text-right"><RowActions s={s} p={p} onKey={onKey} /></TableCell>
      </TableRow>
      {check && (
        <TableRow className="hover:bg-transparent">
          <TableCell colSpan={4} className="whitespace-normal pb-4">
            <CheckPanel check={check} onDismiss={() => s.dismissCheck(p.provider_id)} onReceipts={onReceipts} />
          </TableCell>
        </TableRow>
      )}
    </>
  );
}

function ProviderMobileItem({
  s, p, check, onKey, onReceipts,
}: { s: Studio; p: Provider; check?: CheckResult; onKey: (p: Provider) => void; onReceipts: () => void }) {
  const status = statusOf(p);
  return (
    <li className="grid gap-3 px-4 py-4">
      <div className="flex flex-wrap items-start justify-between gap-x-3 gap-y-1">
        <div className="grid min-w-0 flex-1 gap-0.5">
          <span className="font-medium">{p.name}</span>
          <span className="truncate font-mono text-xs text-muted-foreground">{p.endpoint_url}</span>
        </div>
        <StatusLabel status={status} />
      </div>
      <TrustMeter p={p} />
      {check && (
        <CheckPanel check={check} onDismiss={() => s.dismissCheck(p.provider_id)} onReceipts={onReceipts} />
      )}
      <RowActions s={s} p={p} onKey={onKey} />
    </li>
  );
}

function ListSkeleton() {
  return (
    <div aria-hidden className="grid gap-4 p-4">
      {[0, 1, 2].map((i) => (
        <div key={i} className="grid gap-2">
          <Skeleton className="h-4 w-40" />
          <Skeleton className="h-3 w-3/4" />
        </div>
      ))}
    </div>
  );
}

function ProviderSummary({ providers }: { providers: Provider[] }) {
  const count = (st: Status) => providers.filter((p) => statusOf(p) === st).length;
  const items: { label: string; value: number }[] = [
    { label: "Ready", value: count("ready") },
    { label: "Needs key", value: count("needs-key") },
    { label: "Removed", value: count("removed") },
  ];
  return (
    <dl className="m-0 grid grid-cols-3 divide-x overflow-hidden rounded-xl border bg-card">
      {items.map((i) => (
        <div key={i.label} className="grid gap-1 px-4 py-3">
          <dt className="text-xs text-muted-foreground">{i.label}</dt>
          <dd className="m-0 font-mono text-2xl tabular-nums">{i.value}</dd>
        </div>
      ))}
    </dl>
  );
}

/* ------------------------------- Add ------------------------------- */

function FormSection({ title, description, children }: { title: string; description: string; children: React.ReactNode }) {
  return (
    <section className="grid gap-4 border-t pt-6 first:border-t-0 first:pt-0">
      <div className="grid gap-1">
        <h2 className="m-0 text-sm font-medium">{title}</h2>
        <p className="m-0 text-xs text-muted-foreground">{description}</p>
      </div>
      {children}
    </section>
  );
}

function AddProviderForm({ s, onRegistered }: { s: Studio; onRegistered: (p: Provider) => void }) {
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
      onRegistered({
        provider_id: id, name: f.name, endpoint_url: f.endpoint_url.replace(/\/+$/, ""),
        trust_score: 85, canary_breached: false, is_seeded: false, ready: false,
      });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Register a provider</CardTitle>
        <CardDescription>Any OpenAI-compatible endpoint over HTTPS. You add its API key right after.</CardDescription>
      </CardHeader>
      <CardContent>
        <form onSubmit={submit} className="grid max-w-2xl gap-6">
          <FormSection title="Endpoint" description="Where requests are sent. The name is what you see in this Studio.">
            <div className="grid gap-4 sm:grid-cols-2">
              <Field id="n" label="Provider name">
                <Input id="n" required className="h-11 sm:h-9" value={f.name} onChange={set("name")} />
              </Field>
              <Field id="e" label="API base URL (HTTPS)">
                <Input id="e" required type="url" className="h-11 sm:h-9" value={f.endpoint_url} onChange={set("endpoint_url")} placeholder="https://api.openai.com/v1" />
              </Field>
            </div>
            <div>
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => setF({ ...f, name: f.name || "OpenRouter", endpoint_url: OPENROUTER })}
              >
                Use OpenRouter preset
              </Button>
            </div>
          </FormSection>

          <FormSection title="Model" description="The name callers send, and the provider's own ID for the same model.">
            <div className="grid gap-4 sm:grid-cols-2">
              <Field id="s" label="Model name in SunRoute">
                <Input id="s" required className="h-11 sm:h-9" value={f.model_slug} onChange={set("model_slug")} placeholder="gemma-26b-free" />
              </Field>
              <Field id="u" label="Provider's exact model ID" hint="Copy it from the provider's model list. It is not the provider's name.">
                <Input id="u" className="h-11 sm:h-9" value={f.upstream_model_id} onChange={set("upstream_model_id")} placeholder="google/gemma-4-26b-a4b-it:free" />
              </Field>
            </div>
          </FormSection>

          <FormSection title="Payout and price" description="Earnings go to this Solana wallet. Price is in micro-USD per million tokens; 0 means free.">
            <div className="grid gap-4 sm:grid-cols-2">
              <Field id="w" label="Payout wallet (Solana)">
                <Input id="w" required value={wallet} onChange={set("payout_wallet")} className="h-11 font-mono sm:h-9" />
              </Field>
              <Field id="p" label="Price per million tokens">
                <Input id="p" type="number" min={0} required inputMode="numeric" className="h-11 tabular-nums sm:h-9" value={f.price} onChange={set("price")} />
              </Field>
            </div>
          </FormSection>

          <div className="flex flex-col-reverse gap-3 border-t pt-5 sm:flex-row sm:items-center sm:justify-between">
            <p className="m-0 text-xs text-muted-foreground">Registering does not start routing. The key comes next.</p>
            <ActionButton type="submit" pending={busy} pendingLabel="Registering" className="w-full sm:w-auto">
              Register provider
            </ActionButton>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}

/* ------------------------------- Receipts ------------------------------- */

function AuditCard({ s, a }: { s: Studio; a: Studio["audits"][number] }) {
  const [loaded, setLoaded] = useState(false);
  return (
    <Card size="sm" className="gap-0 py-0">
      <div className="relative aspect-[1200/630] overflow-hidden border-b bg-muted">
        {!loaded && <Skeleton className="absolute inset-0 rounded-none" />}
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img
          src={`/v1/receipts/${encodeURIComponent(a.audit_id)}/og.svg?t=${a.canary_breached ? 1 : 0}`}
          alt={`Check receipt for ${a.provider_name}`}
          onLoad={() => setLoaded(true)}
          onError={() => setLoaded(true)}
          className={cn("absolute inset-0 h-full w-full object-cover transition-opacity duration-300", loaded ? "opacity-100" : "opacity-0")}
        />
      </div>
      <CardContent className="grid gap-3 py-4">
        <div className="flex items-center justify-between gap-2">
          <span className="min-w-0 truncate text-sm font-medium">{a.provider_name}</span>
          <Badge variant={a.canary_breached ? "destructive" : "secondary"} className="shrink-0">
            {a.canary_breached ? "Removed" : "Clean"}
          </Badge>
        </div>
        <dl className="m-0 grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1 text-xs">
          <dt className="text-muted-foreground">Model</dt>
          <dd className="m-0 min-w-0 truncate font-mono">{a.model_slug}</dd>
          <dt className="text-muted-foreground">Latency</dt>
          <dd className="m-0 font-mono tabular-nums">{a.latency_ms} ms</dd>
        </dl>
        {s.demoMode && !a.canary_breached && (
          <PendingButton
            variant="destructive"
            className="h-9 justify-self-start sm:h-8"
            pendingLabel="Simulating"
            onAction={() => s.simulateLeak(a)}
          >
            Simulate leak
          </PendingButton>
        )}
      </CardContent>
    </Card>
  );
}

/* ------------------------------- View ------------------------------- */

export function ProvidersView({ s, onKey, onOpenRouter, onOpenChat, openRouterSaved, openRouterModels }: {
  s: Studio;
  onKey: (p: Provider) => void;
  onOpenRouter: () => void;
  onOpenChat: () => void;
  openRouterSaved: boolean;
  openRouterModels: number | null;
}) {
  const [tab, setTab] = useState("list");
  const shown = s.providers.filter((p) => !p.marketplace_managed && (p.provider_id !== SANDBOX || s.demoMode));
  const withCheck = (p: Provider) => s.checks[p.provider_id];

  return (
    <div className="grid gap-6">
      <PageHeader title="Providers" description="Who can serve requests, and the signed checks that keep them honest." />

      <Tabs value={tab} onValueChange={(v) => setTab(String(v))} className="flex-col gap-6">
        <TabsList className="h-11 w-full sm:h-9 sm:w-fit">
          <TabsTrigger value="list" className="min-h-9 gap-2">
            Providers
            {!s.booting && <span className="font-mono text-xs tabular-nums text-muted-foreground">{shown.length}</span>}
          </TabsTrigger>
          <TabsTrigger value="add" className="min-h-9">Add</TabsTrigger>
          <TabsTrigger value="receipts" className="min-h-9 gap-2">
            Receipts
            {!s.booting && <span className="font-mono text-xs tabular-nums text-muted-foreground">{s.audits.length}</span>}
          </TabsTrigger>
        </TabsList>

        <TabsContent value="list" className="grid gap-6">
          {openRouterSaved && (
            <Card>
              <CardHeader>
                <CardTitle>OpenRouter</CardTitle>
                <CardDescription>
                  Personal connection · {openRouterModels === null ? "Reconnect to load models" : `${openRouterModels} free chat models available`}
                </CardDescription>
              </CardHeader>
              <CardContent>
                <Button variant="outline" className={TAP} onClick={openRouterModels === null ? onOpenRouter : onOpenChat}>
                  {openRouterModels === null ? "Manage connection" : "Open Chat"}
                </Button>
              </CardContent>
            </Card>
          )}
          {s.booting ? (
            <>
              <Skeleton className="h-20 w-full rounded-xl" />
              <Skeleton className="h-48 w-full rounded-xl" />
              <Card className="py-0"><ListSkeleton /></Card>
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
              <ProviderSummary providers={shown} />
              <div className="hidden sm:block">
                <RouteMap providers={shown} />
              </div>

              <Card className="gap-0 py-0">
                <CardHeader className="border-b px-4 py-3 sm:px-5">
                  <CardTitle className="text-sm">Registered providers</CardTitle>
                  <CardDescription className="text-xs">Run a check to get a signed receipt. Trust moves with each check.</CardDescription>
                </CardHeader>
                <div className="hidden sm:block">
                  <Table>
                    <TableHeader>
                      <TableRow className="hover:bg-transparent">
                        <TableHead className="px-5">Provider</TableHead>
                        <TableHead>Status</TableHead>
                        <TableHead>Trust</TableHead>
                        <TableHead className="px-5 text-right">Actions</TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {shown.map((p) => (
                        <ProviderTableRows
                          key={p.provider_id}
                          s={s}
                          p={p}
                          check={withCheck(p)}
                          onKey={onKey}
                          onReceipts={() => setTab("receipts")}
                        />
                      ))}
                    </TableBody>
                  </Table>
                </div>
                <ul className="m-0 grid list-none divide-y p-0 sm:hidden">
                  {shown.map((p) => (
                    <ProviderMobileItem
                      key={p.provider_id}
                      s={s}
                      p={p}
                      check={withCheck(p)}
                      onKey={onKey}
                      onReceipts={() => setTab("receipts")}
                    />
                  ))}
                </ul>
              </Card>
            </>
          )}
          {s.demoMode && (
            <PendingButton variant="ghost" className="justify-self-start" pendingLabel="Restoring" onAction={() => s.resetDemo()}>
              Restore demo providers
            </PendingButton>
          )}
        </TabsContent>

        <TabsContent value="add" className="grid gap-6">
          <Card>
            <CardHeader>
              <CardTitle>Connect OpenRouter</CardTitle>
              <CardDescription>Find the models and prices available to your API key.</CardDescription>
            </CardHeader>
            <CardContent>
              <Button className={TAP} onClick={onOpenRouter}>{openRouterSaved ? "Manage OpenRouter" : "Connect OpenRouter"}</Button>
            </CardContent>
          </Card>
          <AddProviderForm
            s={s}
            onRegistered={(p) => {
              setTab("list");
              onKey(p);
            }}
          />
        </TabsContent>

        <TabsContent value="receipts">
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
              {s.audits.map((a) => <AuditCard key={a.audit_id} s={s} a={a} />)}
            </div>
          )}
        </TabsContent>
      </Tabs>
    </div>
  );
}

