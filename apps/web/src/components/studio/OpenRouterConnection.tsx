"use client";

import { useCallback, useEffect, useState, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { MessageMarkdown } from "./chat/Markdown";
import { forgetOpenRouterKey, loadOpenRouterKey, saveOpenRouterKey } from "./openRouterKeyStore";

type Model = {
  id: string;
  name: string;
  status: "free" | "paid" | "unknown" | "unsupported" | "retention_unavailable" | "retention_degraded";
  input_per_million: number | null;
  output_per_million: number | null;
};

type Receipt = {
  requested_model: string;
  reported_model: string | null;
  reported_provider: string | null;
  generation_id: string | null;
  prompt_tokens: number | null;
  completion_tokens: number | null;
  latency_ms: number;
  zdr_requested: boolean;
};

const statusLabel = {
  free: "Free",
  paid: "Paid",
  unknown: "Price unavailable",
  unsupported: "Doesn’t support plain chat",
  retention_unavailable: "No advertised retention-restricted route",
  retention_degraded: "Zero-retention endpoint is down right now",
};
const PRIVACY_SETTING = "sunroute_openrouter_zdr";
const dollars = new Intl.NumberFormat("en-US", {
  style: "currency", currency: "USD", maximumFractionDigits: 6,
});

async function request<T>(action: "models" | "models?zdr=true" | "chat", key: string, body?: object): Promise<T> {
  const response = await fetch(`/v1/studio/openrouter/${action}`, {
    method: body ? "POST" : "GET",
    cache: "no-store",
    headers: {
      Authorization: `Bearer ${key}`,
      ...(body && { "Content-Type": "application/json" }),
    },
    body: body && JSON.stringify(body),
  });
  const data = await response.json().catch(() => null);
  if (!response.ok || !data) {
    const message = data?.error?.message;
    throw new Error(typeof message === "string" ? message : `OpenRouter request failed (${response.status})`);
  }
  return data as T;
}

function showPrice(value: number | null) {
  if (value === null) return "—";
  if (value > 0 && value < 0.000001) return "< $0.000001";
  return dollars.format(value);
}

async function fetchModels(key: string, retention: boolean) {
  const result = await request<{ data: Model[] }>(retention ? "models?zdr=true" : "models", key);
  return result.data;
}

export function OpenRouterConnection({ mode, saved, onConnection, onForget, onChat, onManage }: {
  mode: "setup" | "chat";
  saved: boolean;
  onConnection: (count: number | null) => void;
  onForget: () => void;
  onChat: () => void;
  onManage: () => void;
}) {
  const [key, setKey] = useState("");
  const [models, setModels] = useState<Model[] | null>(null);
  const [selection, setSelection] = useState("");
  const [query, setQuery] = useState("");
  const [prompt, setPrompt] = useState("");
  const [messages, setMessages] = useState<{ prompt: string; reply: string; receipt: Receipt }[]>([]);
  const [zdrRequested, setZdrRequested] = useState(false);
  const [busy, setBusy] = useState<"catalog" | "chat" | "disconnect" | null>("catalog");
  const [error, setError] = useState("");
  const term = query.trim().toLowerCase();
  const matching = models?.filter((model) => `${model.name} ${model.id}`.toLowerCase().includes(term)) ?? [];
  const selected = matching.find((model) => model.id === selection && model.status === "free");
  const freeCount = models?.filter((model) => model.status === "free").length ?? 0;
  const promptTooLong = new TextEncoder().encode(prompt).length > 16_000;

  const applyModels = useCallback((data: Model[]) => {
    setModels(data);
    onConnection(data.filter((model) => model.status === "free").length);
    setSelection((current) => data.some((model) => model.id === current && model.status === "free")
      ? current : data.find((model) => model.status === "free")?.id ?? "");
    setQuery("");
  }, [onConnection]);

  useEffect(() => {
    let active = true;
    const retention = localStorage.getItem(PRIVACY_SETTING) === "1";
    setZdrRequested(retention);
    void (async () => {
      try {
        const storedKey = await loadOpenRouterKey();
        if (!active || !storedKey) return;
        setKey(storedKey);
        const data = await fetchModels(storedKey, retention);
        if (active) applyModels(data);
      } catch (err) {
        if (active) setError(err instanceof Error ? err.message : "Could not restore the OpenRouter connection");
      } finally {
        if (active) setBusy(null);
      }
    })();
    return () => { active = false; };
  }, [applyModels]);

  async function updateModels(retention: boolean, saveKey: boolean) {
    const secret = key.trim();
    if (!secret || busy) return;
    setBusy("catalog");
    setModels(null);
    setError("");
    try {
      const data = await fetchModels(secret, retention);
      if (saveKey) {
        try {
          await saveOpenRouterKey(secret);
        } catch {
          setError("Connected for this tab, but the browser couldn’t save the key. Use localhost or HTTPS with browser storage enabled.");
        }
      }
      applyModels(data);
    } catch (err) {
      setModels(null);
      onConnection(null);
      setError(err instanceof Error ? err.message : "Could not load models");
    } finally {
      setBusy(null);
    }
  }

  async function disconnect() {
    setBusy("disconnect");
    setError("");
    try {
      await forgetOpenRouterKey();
      setKey("");
      setModels(null);
      setSelection("");
      setMessages([]);
      onForget();
    } catch {
      setError("Couldn’t remove the saved key from this browser. Try disconnecting again.");
    } finally {
      setBusy(null);
    }
  }

  async function send(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const text = prompt.trim();
    if (!selected || !text || busy || promptTooLong) return;
    setBusy("chat");
    setError("");
    try {
      const { text: reply, receipt } = await request<{ text: string; receipt: Receipt }>("chat", key.trim(), {
        model: selected.id, prompt: text, zdr_requested: zdrRequested,
      });
      setMessages((current) => [...current, { prompt: text, reply, receipt }]);
      setPrompt("");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not get a reply");
    } finally {
      setBusy(null);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>{mode === "setup" ? "Connect OpenRouter" : "Chat"}</CardTitle>
        <CardDescription>{mode === "setup"
          ? "Connect your account here, then choose a model and send prompts in Chat."
          : "Choose one of the free models available to your OpenRouter connection."}</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-5">
        {mode === "setup" && <form onSubmit={(event) => {
          event.preventDefault();
          void updateModels(zdrRequested, true);
        }} className="grid gap-3">
          <label className="grid gap-2 text-sm">
            OpenRouter API key
            <Input type="password" autoComplete="off" spellCheck={false} required maxLength={128}
              value={key} disabled={!!busy} onChange={(event) => {
                setKey(event.target.value);
                setModels(null);
                setSelection("");
                setMessages([]);
                setError("");
                onConnection(null);
              }} />
          </label>
          <div className="flex flex-wrap gap-2">
            <Button type="submit" disabled={!key.trim() || !!busy}>
              {busy === "catalog" ? "Finding models…" : models ? "Refresh models" : "Find models"}
            </Button>
            {(key || saved) && <Button type="button" variant="outline" disabled={!!busy} onClick={() => void disconnect()}>Disconnect</Button>}
            {models && <Button type="button" variant="ghost" onClick={onChat}>Open Chat</Button>}
          </div>
          <p className="m-0 text-xs text-muted-foreground">The key is saved encrypted in this browser. SunRoute restores the connection and refreshes models when you return. Disconnect removes the saved key.</p>
        </form>}
        {mode === "chat" && <>
          <div className="flex flex-wrap gap-2">
            {key && <Button variant="outline" disabled={!!busy} onClick={() => void updateModels(zdrRequested, false)}>Refresh models</Button>}
            <Button variant="ghost" onClick={onManage}>Manage connection</Button>
          </div>
          {!models && <p role="status" className="m-0 text-sm text-muted-foreground">
            {busy === "catalog" ? "Loading your OpenRouter models…" : "No models loaded. Refresh the list or check your connection."}
          </p>}
          <section aria-labelledby="openrouter-privacy" className="grid gap-2 rounded-lg border border-border p-4 text-sm">
          <h2 id="openrouter-privacy" className="m-0 font-medium">Prompt privacy</h2>
          <p className="m-0 text-muted-foreground">SunRoute forwards these prompts to OpenRouter and doesn’t save them to its database. OpenRouter and the serving provider apply their own policies. This connection has no independent retention audit.</p>
          <label className="flex items-start gap-2">
            <input type="checkbox" checked={zdrRequested} onChange={(event) => {
              const enabled = event.target.checked;
              setZdrRequested(enabled);
              localStorage.setItem(PRIVACY_SETTING, enabled ? "1" : "0");
              if (models) void updateModels(enabled, false);
            }} disabled={!!busy} />
            Request zero-data-retention routing
          </label>
          <p className="m-0 text-xs text-muted-foreground">This asks OpenRouter to restrict the route. Your OpenRouter settings can still allow Safety Retention. If no route meets your settings, the request fails. A reply is not proof that the prompt was never stored.</p>
          <a className="justify-self-start underline" href="https://openrouter.ai/docs/guides/features/zdr" target="_blank" rel="noreferrer">OpenRouter retention policy</a>
        </section>
        {models && <form onSubmit={send} className="grid gap-3 border-t border-border pt-4">
          <p role="status" className="m-0 text-sm text-muted-foreground">
            {models.length} chat models found · {freeCount} free to select
            {zdrRequested && ` · ${models.filter((model) => model.status === "retention_unavailable").length} free models unavailable because their free endpoint may keep prompts; turn off retention routing to use them. Models marked down have an unhealthy zero-retention endpoint right now.`}
          </p>
          <label className="grid gap-2 text-sm">Search models
            <Input type="search" value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Search by model or provider" />
          </label>
          <label className="grid gap-2 text-sm">Model
            <select className="min-h-10 min-w-0 rounded-lg border border-input bg-card px-3 text-foreground"
              value={selected?.id ?? ""} onChange={(event) => setSelection(event.target.value)} disabled={!!busy} aria-describedby="openrouter-prices">
              <option value="">Choose a free model</option>
              {matching.map((model) => (
                <option key={model.id} value={model.id} disabled={model.status !== "free"}>
                  {model.name} · {statusLabel[model.status]} · {showPrice(model.input_per_million)} in / {showPrice(model.output_per_million)} out
                </option>
              ))}
            </select>
          </label>
          <p id="openrouter-prices" className="m-0 text-xs text-muted-foreground">
            {matching.length
              ? zdrRequested
                ? "Only free models with an advertised retention-restricted route can be selected. Live availability can still change."
                : "Prices are USD per million tokens. Paid models and models without a confirmed free price are disabled."
              : "No models match your search."}
          </p>
          <label className="grid gap-2 text-sm">Prompt
            <Textarea value={prompt} onChange={(event) => setPrompt(event.target.value)} placeholder="Ask the selected free model" />
          </label>
          {promptTooLong && <p role="status" className="m-0 text-sm text-destructive">Prompts can be up to 16,000 bytes.</p>}
          <Button type="submit" className="justify-self-start" disabled={!selected || !prompt.trim() || !!busy || promptTooLong}>
            {busy === "chat" ? "Waiting for OpenRouter…" : "Send free request"}
          </Button>
        </form>}
        <div className="grid min-w-0 gap-4" aria-live="polite">
          {messages.map((message, index) => (
            <div key={index} className="grid gap-2 border-t border-border pt-4">
              <p className="m-0 whitespace-pre-wrap break-words text-sm">{message.prompt}</p>
              <MessageMarkdown>{message.reply}</MessageMarkdown>
              <details className="rounded-lg border border-border p-3 text-sm">
                <summary className="cursor-pointer font-medium">Request details · {message.receipt.latency_ms} ms upstream</summary>
                <dl className="mb-0 mt-3 grid gap-2 text-muted-foreground">
                  <div><dt className="inline font-medium text-foreground">Requested model: </dt><dd className="m-0 inline break-all">{message.receipt.requested_model}</dd></div>
                  <div><dt className="inline font-medium text-foreground">Reported model: </dt><dd className="m-0 inline break-all">{message.receipt.reported_model ?? "Not reported"}</dd></div>
                  <div><dt className="inline font-medium text-foreground">Reported serving provider: </dt><dd className="m-0 inline break-all">{message.receipt.reported_provider ?? "Not reported"}</dd></div>
                  <div><dt className="inline font-medium text-foreground">Generation ID: </dt><dd className="m-0 inline break-all">{message.receipt.generation_id ?? "Not reported"}</dd></div>
                  <div><dt className="inline font-medium text-foreground">Reported tokens: </dt><dd className="m-0 inline">{message.receipt.prompt_tokens ?? "—"} in / {message.receipt.completion_tokens ?? "—"} out</dd></div>
                  <div><dt className="inline font-medium text-foreground">Zero-data-retention routing: </dt><dd className="m-0 inline">{message.receipt.zdr_requested ? "Requested from OpenRouter" : "Account defaults used"} · Not independently verified</dd></div>
                </dl>
              </details>
            </div>
          ))}
        </div>
        </>}
        {error && <p role="alert" className="m-0 text-sm text-destructive">{error}</p>}
      </CardContent>
    </Card>
  );
}
