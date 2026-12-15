"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { MessageSquareIcon, RefreshCwIcon } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";
import { EmptyState } from "../parts";
import { marketplaceApi } from "../marketplaceApi";
import type { IssuedReceipt, ReplyDetails } from "../openRouterApi";
import type { ChatItem } from "../useStudio";
import { ChatSurface } from "./ChatView";

type Session = { api_key: string; expires_at: number };
type Listing = {
  id: string;
  model_slug: string;
  provider_name: string;
  price_basis: "provider_declared_free" | "verified_free";
};
type Reply = {
  model?: string;
  choices?: { message?: { content?: string } }[];
  usage?: { prompt_tokens?: number; completion_tokens?: number };
  signed_receipt?: IssuedReceipt;
};

const SESSION_STORAGE = "sunroute_marketplace_session";
const newId = () => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
const basisLabel = (l: Listing) => (l.price_basis === "verified_free" ? "Independently verified free" : "Provider-declared free");

function savedSession(): Session | null {
  try {
    const saved = JSON.parse(window.sessionStorage.getItem(SESSION_STORAGE) || "null") as Session | null;
    return saved && saved.expires_at > Date.now() / 1000 ? saved : null;
  } catch {
    window.sessionStorage.removeItem(SESSION_STORAGE);
    return null;
  }
}

/**
 * Chat with a free marketplace listing, in the same conversation layout as gateway chat. A free
 * session opens on the first send. Each reply carries a signed receipt about the request.
 */
export function MarketplaceChat({ wallet, source }: { wallet: string | null; source?: React.ReactNode }) {
  const [listings, setListings] = useState<Listing[] | null>(null);
  const [selection, setSelection] = useState("");
  const [loading, setLoading] = useState(true);
  const [sending, setSending] = useState(false);
  const [items, setItems] = useState<ChatItem[]>([]);
  const [error, setError] = useState("");
  const history = useRef<{ role: "user" | "assistant"; content: string }[]>([]);

  const selected = (listings ?? []).find((l) => l.id === selection);

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const { data } = await marketplaceApi<{ data: Listing[] }>("models");
      setListings(data);
      setSelection((cur) => (data.some((l) => l.id === cur) ? cur : data[0]?.id ?? ""));
    } catch (e) {
      setListings(null);
      setError(e instanceof Error ? e.message : "Could not load listings");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { void load(); }, [load]);

  async function startSession() {
    const existing = savedSession();
    if (existing) return existing.api_key;
    const next = await marketplaceApi<Session>("sessions", { method: "POST" });
    window.sessionStorage.setItem(SESSION_STORAGE, JSON.stringify(next));
    return next.api_key;
  }

  async function send(text: string) {
    if (!selected) return;
    setItems((cur) => [...cur, { id: newId(), role: "user", text }]);
    setSending(true);
    setError("");
    try {
      const token = await startSession();
      const messages = [...history.current, { role: "user" as const, content: text }];
      const started = performance.now();
      const reply = await marketplaceApi<Reply>("chat/completions", {
        token, method: "POST",
        body: { model: selected.id, max_tokens: 1024, messages, ...(wallet && { wallet }) },
      });
      const latency = Math.round(performance.now() - started);
      const answer = reply.choices?.[0]?.message?.content || "The provider returned no text";
      history.current = [...messages, { role: "assistant", content: answer }];
      const details: ReplyDetails = {
        requested_model: selected.id,
        reported_model: reply.model ?? null,
        reported_provider: null,
        generation_id: null,
        prompt_tokens: reply.usage?.prompt_tokens ?? null,
        completion_tokens: reply.usage?.completion_tokens ?? null,
        latency_ms: latency,
        zdr_requested: false,
      };
      setItems((cur) => [...cur, { id: newId(), role: "assistant", text: answer, details, issued: reply.signed_receipt }]);
    } catch (e) {
      setItems((cur) => [...cur, {
        id: newId(), role: "assistant", error: true,
        text: e instanceof Error ? e.message : "Could not get a reply",
      }]);
    } finally {
      setSending(false);
    }
  }

  const options = (listings ?? []).map((l) => ({ value: l.id, label: `${l.model_slug} — ${l.provider_name}` }));

  const toolbar = (
    <div className="mb-5 grid gap-3">
      <div className="flex flex-col gap-1.5 sm:flex-row sm:items-center sm:gap-3">
        {source}
        <span id="model-label" className="shrink-0 text-sm text-muted-foreground">Model</span>
        {loading ? (
          <Skeleton className="h-11 w-full rounded-lg sm:h-9 sm:w-80" />
        ) : options.length === 0 ? (
          <span className="text-sm text-muted-foreground">No eligible free listings yet</span>
        ) : (
          <Select items={options} value={selection} onValueChange={(v) => v && setSelection(v)}>
            <SelectTrigger aria-labelledby="model-label" className="h-11 w-full sm:h-9 sm:w-80">
              <SelectValue placeholder="Choose a model" />
            </SelectTrigger>
            <SelectContent>
              {(listings ?? []).map((l) => (
                <SelectItem key={l.id} value={l.id}>
                  <span className="flex min-w-0 flex-col">
                    <span className="truncate">{l.model_slug} — {l.provider_name}</span>
                    <span className="text-xs text-muted-foreground">{basisLabel(l)}</span>
                  </span>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
        <Button variant="ghost" size="icon" className="size-11 sm:size-9" aria-label="Refresh listings"
          disabled={loading} onClick={() => void load()}>
          <RefreshCwIcon className={cn(loading && "animate-spin")} />
        </Button>
        {selected && <Badge variant="secondary">{basisLabel(selected)}</Badge>}
      </div>
      <p className="m-0 rounded-lg border border-border p-3 text-xs text-muted-foreground">
        A free session opens without a wallet when you send your first message. A free declaration is supplied by the provider.
        A canary check can detect a specific leak; it cannot prove zero retention. SunRoute does not save prompts or replies.
      </p>
      {error && <p role="alert" className="m-0 text-sm text-destructive">{error}</p>}
    </div>
  );

  return (
    <ChatSurface
      title="Chat"
      description="Chat with a free marketplace listing. Each reply comes with a signed receipt."
      toolbar={toolbar}
      items={items}
      sending={sending}
      thinkingModel={selected?.model_slug ?? ""}
      canSend={!!selected && !loading}
      onSend={(text) => void send(text)}
      empty={
        <EmptyState icon={MessageSquareIcon} title="Ask anything">
          Free listings only. Each reply comes with a signed receipt you can verify or anchor on devnet.
        </EmptyState>
      }
      booting={loading}
      maxBytes={16_000}
    />
  );
}
