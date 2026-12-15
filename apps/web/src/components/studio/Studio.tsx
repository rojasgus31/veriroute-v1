"use client";

import { useCallback, useEffect, useState } from "react";
import { KeyRoundIcon, MenuIcon, MessageSquareIcon, NetworkIcon, WalletIcon, XIcon, type LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { ActionButton, TAP } from "./parts";
import { AccountView } from "./views";
import { ProvidersView } from "./providers/ProvidersView";
import { ChatView } from "./chat/ChatView";
import { Marketplace } from "./Marketplace";
import { OpenRouterConnection } from "./OpenRouterConnection";
import { MarketplaceChat } from "./chat/MarketplaceChat";
import { PersonalChat } from "./chat/PersonalChat";
import { ReceiptWalletContext } from "./chat/ReceiptPanel";
import { useStudio, type Provider, type Studio as StudioState } from "./useStudio";

type View = "chat" | "providers" | "account";
type ChatSource = "gateway" | "openrouter" | "marketplace";
const CHAT_SOURCES: { id: ChatSource; label: string }[] = [
  { id: "gateway", label: "Gateway" },
  { id: "openrouter", label: "OpenRouter" },
  { id: "marketplace", label: "Free marketplace" },
];
const OPENROUTER_ENTRY = "sunroute_openrouter_provider";
const NAV: { id: View; label: string; icon: LucideIcon }[] = [
  { id: "chat", label: "Chat", icon: MessageSquareIcon },
  { id: "providers", label: "Providers", icon: NetworkIcon },
  { id: "account", label: "Account", icon: WalletIcon },
];

function KeyDialog({
  s, open, onOpenChange, target, operatorToken, setOperatorToken, onAddProvider,
}: {
  s: StudioState; open: boolean; onOpenChange: (o: boolean) => void; target: Provider | null;
  operatorToken: string; setOperatorToken: (v: string) => void; onAddProvider: () => void;
}) {
  const [pid, setPid] = useState("");
  const [secret, setSecret] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState<"save" | "clear" | null>(null);
  const options = s.providers.filter((p) => p.provider_id !== "seed_sunroute_sandbox" && !p.marketplace_managed);
  const items = options.map((p) => ({ value: p.provider_id, label: p.name }));
  const chosen = options.find((p) => p.provider_id === pid) ??
    (target?.provider_id === pid && !target.marketplace_managed ? target : null);

  useEffect(() => {
    if (open) {
      // One provider needs no choosing.
      setPid(target?.provider_id ?? (options.length === 1 ? options[0].provider_id : ""));
      setSecret("");
      setError("");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, target]);

  async function save(clear: boolean) {
    if (!chosen || (!clear && !secret.trim())) {
      setError("Choose a provider and enter the key.");
      return;
    }
    setBusy(clear ? "clear" : "save");
    try {
      const err = await s.saveProviderKey(chosen, clear ? "" : secret.trim(), operatorToken);
      if (err) setError(err);
      else { setSecret(""); onOpenChange(false); }
    } finally {
      setBusy(null);
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[calc(100svh-2rem)] overflow-y-auto">
        <DialogHeader>
          <DialogTitle>Provider API key</DialogTitle>
          <DialogDescription>For providers registered under Providers → Add. Free marketplace listings don’t use gateway API keys.</DialogDescription>
        </DialogHeader>
        {options.length === 0 && !target ? (
          <div className="grid gap-3 text-sm">
            <p className="m-0 text-muted-foreground">No providers that accept a gateway key are registered. Add one here before saving its key.</p>
            <Button className={TAP} onClick={() => { onOpenChange(false); onAddProvider(); }}>Add a provider</Button>
          </div>
        ) : (
        <div className="grid gap-4">
          <div className="grid gap-1.5">
            <Label htmlFor="kp">Provider</Label>
            <Select items={items} value={pid} onValueChange={(v) => setPid(v ?? "")}>
              <SelectTrigger id="kp" className="h-11 w-full sm:h-9"><SelectValue placeholder="Choose provider" /></SelectTrigger>
              <SelectContent>{items.map((i) => <SelectItem key={i.value} value={i.value}>{i.label}</SelectItem>)}</SelectContent>
            </Select>
            {chosen && <p className="m-0 break-all font-mono text-xs text-muted-foreground">{chosen.endpoint_url}</p>}
          </div>
          <div className="grid gap-1.5">
            <Label htmlFor="ko">Operator token</Label>
            <Input id="ko" className="h-11 sm:h-9" type="password" autoComplete="off" value={operatorToken} onChange={(e) => setOperatorToken(e.target.value)} />
            {s.demoMode === false && !operatorToken && <p role="status" className="m-0 text-xs text-destructive">Enter the operator token first.</p>}
            <p className="m-0 text-xs text-muted-foreground">The password you set for this gateway, <span className="font-mono">SUNROUTE_OPERATOR_TOKEN</span> in the <span className="font-mono">.env</span> file. It keeps anyone else from changing keys.</p>
          </div>
          <div className="grid gap-1.5">
            <Label htmlFor="ks">Provider API key</Label>
            <Input id="ks" className="h-11 sm:h-9" type="password" autoComplete="off" value={secret} onChange={(e) => setSecret(e.target.value)} />
          </div>
          {error && <p role="alert" className="m-0 text-sm text-destructive">{error}</p>}
        </div>
        )}
        <DialogFooter className={options.length === 0 && !target ? "hidden" : undefined}>
          <ActionButton variant="outline" disabled={!!busy && busy !== "clear"} pending={busy === "clear"} pendingLabel="Clearing" onClick={() => void save(true)}>
            Clear key
          </ActionButton>
          <ActionButton disabled={!!busy && busy !== "save"} pending={busy === "save"} pendingLabel="Saving" onClick={() => void save(false)}>
            Save key
          </ActionButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function Studio() {
  const s = useStudio();
  const [view, setView] = useState<View>("chat");
  const [menu, setMenu] = useState(false);
  const [keyOpen, setKeyOpen] = useState(false);
  const [keyTarget, setKeyTarget] = useState<Provider | null>(null);
  const [operatorToken, setOperatorTokenState] = useState("");
  const [openRouterSaved, setOpenRouterSaved] = useState(false);
  const [openRouterModels, setOpenRouterModels] = useState<number | null>(null);
  const [chatSource, setChatSource] = useState<ChatSource>("gateway");
  const [providersTab, setProvidersTab] = useState("list");
  /** Which backend answers in Chat. Gateway is the default and the original screen. */
  const sourceControl = (
    <div role="group" aria-label="Chat source" className="inline-flex shrink-0 rounded-lg border border-border p-0.5">
      {CHAT_SOURCES.map((c) => (
        <Button key={c.id} size="sm" variant={chatSource === c.id ? "secondary" : "ghost"}
          aria-pressed={chatSource === c.id} onClick={() => setChatSource(c.id)}>{c.label}</Button>
      ))}
    </div>
  );

  useEffect(() => {
    setOperatorTokenState(window.sessionStorage.getItem("vr_operator") ?? "");
    setOpenRouterSaved(window.localStorage.getItem(OPENROUTER_ENTRY) === "1");
    const h = window.location.hash.slice(1) as View;
    if (NAV.some((n) => n.id === h)) setView(h);
    const onHash = () => {
      const next = window.location.hash.slice(1) as View;
      if (NAV.some((n) => n.id === next)) setView(next);
    };
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  const setOperatorToken = (v: string) => {
    setOperatorTokenState(v);
    window.sessionStorage.setItem("vr_operator", v);
  };
  const go = (v: View) => {
    setView(v);
    setMenu(false);
    window.history.replaceState(null, "", `#${v}`);
  };
  const openPersonalChat = () => {
    setChatSource("openrouter");
    go("chat");
  };
  const openKey = (p: Provider | null) => { setMenu(false); setKeyTarget(p); setKeyOpen(true); };
  const updateOpenRouter = useCallback((count: number | null) => {
    setOpenRouterModels(count);
    if (count !== null) {
      window.localStorage.setItem(OPENROUTER_ENTRY, "1");
      setOpenRouterSaved(true);
    }
  }, []);

  const nav = (
    <nav aria-label="Studio" className="grid gap-1">
      {NAV.map((n) => {
        const active = view === n.id;
        return (
          <Button
            key={n.id}
            variant={active ? "secondary" : "ghost"}
            className={cn("h-11 justify-start gap-3 px-3 lg:h-9", !active && "text-muted-foreground")}
            aria-current={active ? "page" : undefined}
            onClick={() => go(n.id)}
          >
            <n.icon />
            {n.label}
          </Button>
        );
      })}
    </nav>
  );

  const live = s.demoMode === false;
  const status = (
    <div className="grid gap-3 text-sm">
      <div className="grid gap-2 rounded-lg border p-3">
        <div className="flex items-center justify-between gap-2">
          {s.booting ? (
            <Skeleton className="h-5 w-14" />
          ) : (
            <Badge variant={live ? "default" : "secondary"}>{live ? "Live" : "Demo"}</Badge>
          )}
          <span className="font-mono text-xs text-muted-foreground">{s.cluster}</span>
        </div>
        <div className="flex items-baseline justify-between gap-2">
          <span className="text-xs text-muted-foreground">Credit</span>
          {s.booting ? <Skeleton className="h-4 w-16" /> : <span className="font-mono text-sm tabular-nums">${s.balanceUsd.toFixed(4)}</span>}
        </div>
      </div>
      <Button variant="outline" className={cn(TAP, "justify-start gap-2 px-3")} onClick={() => openKey(null)}>
        <KeyRoundIcon /> Provider keys
      </Button>
      <Button className={cn(TAP, "font-mono")} onClick={() => go("account")}>
        {s.wallet ? `${s.wallet.slice(0, 4)}…${s.wallet.slice(-4)}` : <span className="font-sans">Connect wallet</span>}
      </Button>
    </div>
  );

  return (
    <div className="landing min-h-svh lg:grid lg:grid-cols-[15rem_minmax(0,1fr)]">
      <aside className="sticky top-0 hidden h-svh flex-col justify-between border-r bg-card/40 p-4 lg:flex">
        <div className="grid gap-6">
          <a href="/" className="rounded-md px-3 text-base font-semibold text-foreground no-underline outline-none focus-visible:ring-3 focus-visible:ring-ring/50">SunRoute</a>
          {nav}
        </div>
        {status}
      </aside>

      <header className="sticky top-0 z-30 flex h-[calc(3.5rem+env(safe-area-inset-top))] items-center justify-between border-b bg-background px-4 pt-[env(safe-area-inset-top)] lg:hidden">
        <a href="/" className="font-semibold text-foreground no-underline">SunRoute</a>
        <Sheet open={menu} onOpenChange={setMenu}>
          <SheetTrigger render={<Button variant="outline" aria-label="Open menu" className="size-11" />}>
            <MenuIcon />
          </SheetTrigger>
          <SheetContent side="left" className="gap-6 p-4 pb-[max(1rem,env(safe-area-inset-bottom))]">
            <SheetHeader className="p-0"><SheetTitle>SunRoute</SheetTitle></SheetHeader>
            {nav}
            <div className="mt-auto">{status}</div>
          </SheetContent>
        </Sheet>
      </header>

      <main className="mx-auto flex min-h-[calc(100svh-3.5rem-env(safe-area-inset-top))] w-full min-w-0 max-w-4xl flex-col px-4 pt-5 sm:px-6 lg:min-h-svh lg:pt-8">
        {s.gatewayDown && (
          <p role="alert" className="mb-4 rounded-lg border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm">
            The gateway is not reachable on port 8080. Start it with <span className="break-all font-mono">cargo run -p app-gateway</span>.
          </p>
        )}
        {s.notice && (
          <div
            role="status"
            className={cn(
              "mb-4 flex items-start justify-between gap-3 rounded-lg border py-2 pl-4 pr-2 text-sm",
              s.notice.kind === "err" && "border-destructive/40 bg-destructive/10",
              s.notice.kind === "warn" && "border-[color:var(--ink-pending)]/40"
            )}
          >
            <span className="py-1.5">{s.notice.text}</span>
            <Button size="icon" variant="ghost" aria-label="Dismiss" className="size-9 shrink-0" onClick={() => s.setNotice(null)}>
              <XIcon />
            </Button>
          </div>
        )}
        {view === "chat" && (chatSource === "gateway" ? (
          <ChatView s={s} source={sourceControl} onNeedKey={() => openKey(null)} goto={go} />
        ) : (
          <ReceiptWalletContext.Provider value={s.wallet}>
            {chatSource === "openrouter" ? (
              <PersonalChat wallet={s.wallet} cluster={s.cluster} source={sourceControl} onManage={() => { setProvidersTab("add"); go("providers"); }} onConnection={updateOpenRouter} onUseGateway={() => setChatSource("gateway")} />
            ) : (
              <MarketplaceChat wallet={s.wallet} source={sourceControl} onList={() => { setProvidersTab("marketplace"); go("providers"); }} />
            )}
          </ReceiptWalletContext.Provider>
        ))}
        {view !== "chat" && (
          <div className="pb-[max(2rem,env(safe-area-inset-bottom))]">
            {view === "providers" && <ProvidersView s={s} onKey={openKey}
              tab={providersTab} onTab={setProvidersTab}
              onOpenChat={openPersonalChat}
              openRouterSaved={openRouterSaved} openRouterModels={openRouterModels} operatorToken={operatorToken}
              marketplace={<Marketplace onTry={() => { setChatSource("marketplace"); go("chat"); }} />}
              connection={<OpenRouterConnection
                saved={openRouterSaved}
                onChat={openPersonalChat}
                onConnection={updateOpenRouter}
                onForget={() => {
                  window.localStorage.removeItem(OPENROUTER_ENTRY);
                  setOpenRouterSaved(false);
                  setOpenRouterModels(null);
                  setChatSource("gateway");
                }}
              />} />}
            {view === "account" && <AccountView s={s} operatorToken={operatorToken} setOperatorToken={setOperatorToken} />}
          </div>
        )}
      </main>

      <KeyDialog s={s} open={keyOpen} onOpenChange={setKeyOpen} target={keyTarget} operatorToken={operatorToken} setOperatorToken={setOperatorToken} onAddProvider={() => go("providers")} />
    </div>
  );
}
