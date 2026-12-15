"use client";

import { useCallback, useEffect, useState } from "react";
import { KeyRoundIcon, MessageSquareIcon, RefreshCwIcon } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";
import { EmptyState, TAP } from "../parts";
import {
  PRIVACY_SETTING, fetchModels, openRouterRequest, routeBadge,
  type IssuedReceipt, type OpenRouterModel, type ReplyDetails,
} from "../openRouterApi";
import { forgetOpenRouterKey, loadOpenRouterKey } from "../openRouterKeyStore";
import type { ChatItem, WalletAction } from "../useStudio";
import { ChatSurface } from "./ChatView";

const newId = () => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
const TONE = { good: "secondary", warn: "outline", muted: "outline" } as const;

/**
 * Chat with the user's own OpenRouter key, in the same conversation layout as gateway chat.
 * Standard mode lists every free model with a badge for its route; Strict mode asks OpenRouter to
 * restrict routing and only offers models with a listed zero-retention route.
 */
export function PersonalChat({
  wallet, cluster, onManage, onConnection, source, onUseGateway,
}: {
  wallet: string | null;
  cluster?: string;
  onManage: () => void;
  onConnection: (count: number | null) => void;
  source?: React.ReactNode;
  onUseGateway?: () => void;
}) {
  const [key, setKey] = useState("");
  const [models, setModels] = useState<OpenRouterModel[] | null>(null);
  const [selection, setSelection] = useState("");
  const [strict, setStrict] = useState(false);
  const [walletTools, setWalletTools] = useState(false);
  const walletToolsAvailable = !!wallet && cluster === "devnet";
  const [loading, setLoading] = useState(true);
  const [sending, setSending] = useState(false);
  const [items, setItems] = useState<ChatItem[]>([]);
  const [error, setError] = useState("");

  const free = (models ?? []).filter((m) => m.status === "free");
  const selected = free.find((m) => m.id === selection);

  const load = useCallback(async (secret: string, wantStrict: boolean) => {
    setLoading(true);
    setError("");
    try {
      const data = await fetchModels(secret, wantStrict);
      setModels(data);
      const usable = data.filter((m) => m.status === "free");
      onConnection(usable.length);
      setSelection((current) => (usable.some((m) => m.id === current) ? current : usable[0]?.id ?? ""));
    } catch (e) {
      setModels(null);
      onConnection(null);
      const message = e instanceof Error ? e.message : "Could not load models";
      setError(message);
      // A key OpenRouter rejects will fail every model; forget it so the connect prompt returns.
      if (message.includes("rejected this API key")) {
        await forgetOpenRouterKey().catch(() => undefined);
        setKey("");
      }
    } finally {
      setLoading(false);
    }
  }, [onConnection]);

  useEffect(() => {
    let active = true;
    const wantStrict = window.localStorage.getItem(PRIVACY_SETTING) === "1";
    setStrict(wantStrict);
    void (async () => {
      try {
        const stored = await loadOpenRouterKey();
        if (!active) return;
        if (!stored) { setLoading(false); return; }
        setKey(stored);
        await load(stored, wantStrict);
      } catch (e) {
        if (!active) return;
        setError(e instanceof Error ? e.message : "Could not restore the OpenRouter connection");
        setLoading(false);
      }
    })();
    return () => { active = false; };
  }, [load]);

  function chooseMode(next: boolean) {
    if (next === strict || loading || sending) return;
    setStrict(next);
    window.localStorage.setItem(PRIVACY_SETTING, next ? "1" : "0");
    if (key) void load(key, next);
  }

  async function send(text: string) {
    if (!selected) return;
    setItems((cur) => [...cur, { id: newId(), role: "user", text }]);
    setSending(true);
    setError("");
    try {
      const result = await openRouterRequest<{ text: string; receipt: ReplyDetails; signed_receipt?: IssuedReceipt; wallet_action?: WalletAction }>(
        "chat", key, {
          model: selected.id, prompt: text, zdr_requested: strict,
          ...(wallet && { wallet }),
          ...(walletTools && wallet && walletToolsAvailable ? { wallet_tools: true } : {}),
        },
      );
      setItems((cur) => [...cur, {
        id: newId(), role: "assistant", text: result.text,
        details: result.receipt, issued: result.signed_receipt,
        walletAction: result.wallet_action,
      }]);
    } catch (e) {
      setItems((cur) => [...cur, {
        id: newId(), role: "assistant", error: true,
        text: e instanceof Error ? e.message : "Could not get a reply",
      }]);
    } finally {
      setSending(false);
    }
  }

  const options = free.map((m) => ({ value: m.id, label: m.id }));
  const badge = selected ? routeBadge(selected) : null;

  const toolbar = (
    <div className="mb-5 grid gap-3">
      <div className="flex flex-col gap-1.5 sm:flex-row sm:items-center sm:gap-3">
        {source}
        <span id="model-label" className="shrink-0 text-sm text-muted-foreground">Model</span>
        {loading ? (
          <Skeleton className="h-11 w-full rounded-lg sm:h-9 sm:w-80" />
        ) : free.length === 0 ? (
          <span className="text-sm text-muted-foreground">
            {key ? (strict ? "No free models with a listed zero-retention route" : "No free models available") : "Not connected"}
          </span>
        ) : (
          <Select items={options} value={selection} onValueChange={(v) => v && setSelection(v)}>
            <SelectTrigger aria-labelledby="model-label" className="h-11 w-full sm:h-9 sm:w-80">
              <SelectValue placeholder="Choose a model" />
            </SelectTrigger>
            <SelectContent>
              {free.map((m) => {
                const b = routeBadge(m);
                return (
                  <SelectItem key={m.id} value={m.id}>
                    <span className="flex min-w-0 flex-col">
                      <span className="truncate">{m.id}</span>
                      <span className="text-xs text-muted-foreground">{b.label}</span>
                    </span>
                  </SelectItem>
                );
              })}
            </SelectContent>
          </Select>
        )}
        {key && (
          <Button variant="ghost" size="icon" className="size-11 sm:size-9" aria-label="Refresh models"
            disabled={loading} onClick={() => void load(key, strict)}>
            <RefreshCwIcon className={cn(loading && "animate-spin")} />
          </Button>
        )}
        <Button variant="ghost" className={cn(TAP, "sm:ml-auto")} onClick={onManage}>Manage connection</Button>
      </div>

      <div className="grid gap-2 rounded-lg border border-border p-3 text-sm">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-muted-foreground">Privacy</span>
          <div role="group" aria-label="Privacy mode" className="inline-flex rounded-lg border border-border p-0.5">
            {([false, true] as const).map((mode) => (
              <Button key={String(mode)} size="sm" variant={strict === mode ? "secondary" : "ghost"}
                aria-pressed={strict === mode} disabled={loading || sending} onClick={() => chooseMode(mode)}>
                {mode ? "Strict" : "Standard"}
              </Button>
            ))}
          </div>
          {badge && <Badge variant={TONE[badge.tone]}>{badge.label}</Badge>}
        </div>
        <p className="m-0 text-xs text-muted-foreground">
          {strict
            ? "Strict asks OpenRouter to restrict routing to zero-retention endpoints and only offers models with such a route listed. If none is available the request fails."
            : "Standard lists every free model and never asks for retention routing. Badges show what OpenRouter lists for each route."}
          {" "}Neither mode proves a prompt was not stored. SunRoute does not save prompts or replies.
        </p>
      </div>
      {walletToolsAvailable && (
        <div className="grid gap-2 rounded-lg border border-border p-3 text-sm">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-muted-foreground">Wallet tools</span>
            <div role="group" aria-label="Wallet tools" className="inline-flex rounded-lg border border-border p-0.5">
              <Button size="sm" variant={!walletTools ? "secondary" : "ghost"}
                aria-pressed={!walletTools} disabled={sending} onClick={() => setWalletTools(false)}>Off</Button>
              <Button size="sm" variant={walletTools ? "secondary" : "ghost"}
                aria-pressed={walletTools} disabled={sending} onClick={() => setWalletTools(true)}>On</Button>
            </div>
          </div>
          <p className="m-0 text-xs text-muted-foreground">
            Lets the model propose devnet actions. Your connected wallet is used automatically — you don't need to paste your own address. Nothing is sent without your approval.
          </p>
        </div>
      )}
      {error && <p role="alert" className="m-0 text-sm text-destructive">{error}</p>}
    </div>
  );

  const empty = !key && !loading ? (
    <EmptyState icon={KeyRoundIcon} title="Connect OpenRouter"
      action={(
        <div className="flex flex-wrap justify-center gap-2">
          <Button className={TAP} onClick={onManage}>Connect OpenRouter</Button>
          {onUseGateway && <Button variant="outline" className={TAP} onClick={onUseGateway}>Use Gateway chat</Button>}
        </div>
      )}>
      This chat uses an OpenRouter key kept only in this browser, separate from Provider keys. Models you add under Providers → Add (with your API key) appear in the Gateway source of Chat.
    </EmptyState>
  ) : (
    <EmptyState icon={MessageSquareIcon} title="Ask anything">
      Free models only. Each reply comes with a signed receipt you can verify or anchor on devnet.
    </EmptyState>
  );

  return (
    <ChatSurface
      title="Chat"
      description="Chat with a free model through your own OpenRouter connection."
      toolbar={toolbar}
      items={items}
      sending={sending}
      thinkingModel={selection}
      canSend={!!selected && !loading}
      onSend={(text) => void send(text)}
      empty={empty}
      booting={loading && !key}
      maxBytes={16_000}
    />
  );
}
