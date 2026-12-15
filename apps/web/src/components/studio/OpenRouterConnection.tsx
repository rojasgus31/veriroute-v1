"use client";

import { useState, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { MessageMarkdown } from "./chat/Markdown";

type Model = {
  id: string;
  name: string;
  status: "free" | "paid" | "unknown" | "unsupported";
  input_per_million: number | null;
  output_per_million: number | null;
};

const statusLabel = {
  free: "Free",
  paid: "Paid",
  unknown: "Price unavailable",
  unsupported: "Doesn’t support plain chat",
};
const dollars = new Intl.NumberFormat("en-US", {
  style: "currency", currency: "USD", maximumFractionDigits: 6,
});

async function request<T>(action: "models" | "chat", key: string, body?: object): Promise<T> {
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

export function OpenRouterConnection() {
  const [key, setKey] = useState("");
  const [models, setModels] = useState<Model[] | null>(null);
  const [selection, setSelection] = useState("");
  const [query, setQuery] = useState("");
  const [prompt, setPrompt] = useState("");
  const [messages, setMessages] = useState<{ prompt: string; reply: string; model: string }[]>([]);
  const [busy, setBusy] = useState<"catalog" | "chat" | null>(null);
  const [error, setError] = useState("");
  const term = query.trim().toLowerCase();
  const matching = models?.filter((model) => `${model.name} ${model.id}`.toLowerCase().includes(term)) ?? [];
  const selected = matching.find((model) => model.id === selection && model.status === "free");
  const freeCount = models?.filter((model) => model.status === "free").length ?? 0;
  const promptTooLong = new TextEncoder().encode(prompt).length > 16_000;

  async function connect(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!key.trim() || busy) return;
    setBusy("catalog");
    setError("");
    try {
      const { data } = await request<{ data: Model[] }>("models", key.trim());
      setModels(data);
      setSelection((current) => data.some((model) => model.id === current && model.status === "free")
        ? current : data.find((model) => model.status === "free")?.id ?? "");
      setQuery("");
    } catch (err) {
      setModels(null);
      setError(err instanceof Error ? err.message : "Could not load models");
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
      const { text: reply } = await request<{ text: string }>("chat", key.trim(), { model: selected.id, prompt: text });
      setMessages((current) => [...current, { prompt: text, reply, model: selected.name }]);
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
        <CardTitle>Connect OpenRouter</CardTitle>
        <CardDescription>Paste your key to find chat models and prices for your account. No wallet or model ID needed.</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-5">
        <form onSubmit={connect} className="grid gap-3">
          <label className="grid gap-2 text-sm">
            OpenRouter API key
            <Input type="password" autoComplete="off" spellCheck={false} required maxLength={128}
              value={key} disabled={!!busy} onChange={(event) => {
                setKey(event.target.value);
                setModels(null);
                setSelection("");
                setMessages([]);
                setError("");
              }} />
          </label>
          <div className="flex flex-wrap gap-2">
            <Button type="submit" disabled={!key.trim() || !!busy}>
              {busy === "catalog" ? "Finding models…" : models ? "Refresh models" : "Find models"}
            </Button>
            {key && <Button type="button" variant="outline" disabled={!!busy} onClick={() => {
              setKey("");
              setModels(null);
              setSelection("");
              setMessages([]);
              setError("");
            }}>Clear key</Button>}
          </div>
          <p className="m-0 text-xs text-muted-foreground">This key stays in this panel and is used only for OpenRouter requests. It isn’t saved to your provider list.</p>
        </form>
        {models && <form onSubmit={send} className="grid gap-3 border-t border-border pt-4">
          <p role="status" className="m-0 text-sm text-muted-foreground">
            {models.length} chat models found · {freeCount} free to select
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
            {matching.length ? "Prices are USD per million tokens. Paid models and models without a confirmed free price are disabled." : "No models match your search."}
          </p>
          <label className="grid gap-2 text-sm">Prompt
            <Textarea value={prompt} onChange={(event) => setPrompt(event.target.value)} placeholder="Ask the selected free model" />
          </label>
          {promptTooLong && <p role="status" className="m-0 text-sm text-destructive">Prompts can be up to 16,000 bytes.</p>}
          <Button type="submit" className="justify-self-start" disabled={!selected || !prompt.trim() || !!busy || promptTooLong}>
            {busy === "chat" ? "Waiting for OpenRouter…" : "Send free request"}
          </Button>
        </form>}
        {error && <p role="alert" className="m-0 text-sm text-destructive">{error}</p>}
        <div className="grid min-w-0 gap-4" aria-live="polite">
          {messages.map((message, index) => (
            <div key={index} className="grid gap-2 border-t border-border pt-4">
              <p className="m-0 whitespace-pre-wrap break-words text-sm">{message.prompt}</p>
              <span className="text-xs text-muted-foreground">{message.model} · OpenRouter</span>
              <MessageMarkdown>{message.reply}</MessageMarkdown>
            </div>
          ))}
        </div>
      </CardContent>
    </Card>
  );
}
