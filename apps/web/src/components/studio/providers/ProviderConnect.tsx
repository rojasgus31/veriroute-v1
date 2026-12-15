"use client";

import { useMemo, useRef, useState } from "react";
import { CheckIcon } from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { cn } from "@/lib/utils";
import { ActionButton, Field } from "../parts";
import type { Studio } from "../useStudio";

const PRESETS = [
  { id: "openrouter", name: "OpenRouter", hint: "Many models, free ones included" },
  { id: "groq", name: "Groq", hint: "Fast open models" },
  { id: "gemini", name: "Google Gemini", hint: "Gemini models" },
  { id: "openai", name: "OpenAI", hint: "GPT models, billed to your key" },
] as const;

type Found = { id: string; name: string; free?: boolean };

/** Reads the gateway's `{ error: { message } }` shape. */
async function post(path: string, token: string, payload: unknown) {
  const res = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
    body: JSON.stringify(payload),
  });
  const body = await res.json().catch(() => ({}));
  return { ok: res.ok, body, error: String(body?.error?.message || `Request failed (${res.status}).`) };
}

/**
 * Add a provider in three steps: pick it, paste its key, tick the models. The key lives only in
 * this component's state while the form is open; it is never written to browser storage.
 */
export function ProviderConnect({
  s, operatorToken, onDone,
}: { s: Studio; operatorToken: string; onDone: () => void }) {
  const [provider, setProvider] = useState<string | null>(null);
  const [apiKey, setApiKey] = useState("");
  const [models, setModels] = useState<Found[] | null>(null);
  const [truncated, setTruncated] = useState(false);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState<"find" | "add" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const req = useRef(0);

  const choose = (id: string) => {
    req.current++;
    setBusy(null);
    setProvider(id);
    setApiKey("");
    setModels(null);
    setPicked(new Set());
    setQuery("");
    setError(null);
  };

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = (models ?? []).filter((m) => !q || m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q));
    return list.slice().sort((a, b) => Number(!!b.free) - Number(!!a.free));
  }, [models, query]);

  async function find() {
    if (!provider) return;
    setBusy("find");
    setError(null);
    const mine = ++req.current;
    try {
      const r = await post("/v1/providers/discover", operatorToken, { provider, api_key: apiKey });
      if (mine !== req.current) return;
      if (!r.ok) {
        setError(r.error);
        return;
      }
      setModels((r.body.models as Found[]) ?? []);
      setTruncated(Boolean(r.body.truncated));
      setPicked(new Set());
    } catch {
      if (mine === req.current) setError("Could not reach the gateway.");
    } finally {
      if (mine === req.current) setBusy(null);
    }
  }

  async function add() {
    if (!provider || picked.size === 0) return;
    setBusy("add");
    setError(null);
    const mine = ++req.current;
    try {
      const r = await post("/v1/providers/connect", operatorToken, {
        provider, api_key: apiKey, models: Array.from(picked),
      });
      if (mine !== req.current) return;
      if (!r.ok) {
        setError(r.error);
        return;
      }
      const n = Number(r.body.added ?? picked.size);
      setApiKey("");
      setModels(null);
      setPicked(new Set());
      await s.refresh();
      s.setNotice({ kind: "ok", text: `Added ${n} ${n === 1 ? "model" : "models"}. Open Chat → Gateway to use them.` });
      onDone();
    } catch {
      if (mine === req.current) setError("Could not reach the gateway.");
    } finally {
      if (mine === req.current) setBusy(null);
    }
  }

  const toggle = (id: string) =>
    setPicked((p) => {
      const next = new Set(p);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const freeIds = (models ?? []).filter((m) => m.free).map((m) => m.id);

  return (
    <Card>
      <CardHeader>
        <CardTitle>Add a provider</CardTitle>
        <CardDescription>Pick a provider, paste its API key, and choose the models to offer.</CardDescription>
      </CardHeader>
      <CardContent className="grid max-w-2xl gap-6">
        <section className="grid gap-3" aria-label="Provider">
          <h2 className="m-0 text-sm font-medium">1. Provider</h2>
          <div className="grid gap-3 sm:grid-cols-2">
            {PRESETS.map((p) => (
              <button
                key={p.id}
                type="button"
                aria-pressed={provider === p.id}
                disabled={busy !== null}
                onClick={() => choose(p.id)}
                className={cn(
                  "grid gap-0.5 rounded-xl border px-4 py-3 text-left transition-colors hover:bg-muted/50 focus-visible:outline-2 focus-visible:outline-ring disabled:pointer-events-none disabled:opacity-60",
                  provider === p.id && "border-primary bg-muted/50"
                )}
              >
                <span className="text-sm font-medium">{p.name}</span>
                <span className="text-xs text-muted-foreground">{p.hint}</span>
              </button>
            ))}
          </div>
        </section>

        {provider && (
          <section className="grid gap-3 border-t pt-6" aria-label="API key">
            <h2 className="m-0 text-sm font-medium">2. API key</h2>
            <Field id="pc-key" label="API key" hint="Saved encrypted on the gateway. It is not kept in this browser.">
              <Input
                id="pc-key"
                type="password"
                autoComplete="off"
                disabled={busy !== null}
                className="h-11 font-mono sm:h-9"
                value={apiKey}
                onChange={(e) => {
                  req.current++;
                  setBusy(null);
                  setApiKey(e.target.value);
                  setModels(null);
                  setPicked(new Set());
                  setError(null);
                }}
              />
            </Field>
            <div>
              <ActionButton
                type="button"
                variant="outline"
                pending={busy === "find"}
                pendingLabel="Finding"
                disabled={!apiKey.trim() || busy !== null}
                onClick={find}
              >
                Find models
              </ActionButton>
            </div>
          </section>
        )}

        {models && (
          <section className="grid gap-3 border-t pt-6" aria-label="Models">
            <h2 className="m-0 text-sm font-medium">3. Models</h2>
            {models.length === 0 ? (
              <p className="m-0 text-sm text-muted-foreground">This key has no chat models to add.</p>
            ) : (
              <>
                <div className="flex flex-wrap items-center gap-2">
                  {models.length > 15 && (
                    <Input
                      aria-label="Search models"
                      placeholder="Search models"
                      className="h-11 max-w-xs sm:h-9"
                      value={query}
                      onChange={(e) => setQuery(e.target.value)}
                    />
                  )}
                  {freeIds.length > 0 && (
                    <Button type="button" variant="outline" size="sm" onClick={() => setPicked(new Set(freeIds))}>
                      Select all free
                    </Button>
                  )}
                </div>
                <ul className="m-0 grid max-h-80 list-none gap-1 overflow-y-auto rounded-xl border p-1">
                  {shown.map((m) => (
                    <li key={m.id}>
                      <label className="flex min-h-11 cursor-pointer items-center gap-3 rounded-lg px-3 py-2 hover:bg-muted/50 sm:min-h-9">
                        <input
                          type="checkbox"
                          className="size-4 shrink-0 accent-primary"
                          checked={picked.has(m.id)}
                          onChange={() => toggle(m.id)}
                        />
                        <span className="grid min-w-0 flex-1">
                          <span className="truncate text-sm">{m.name}</span>
                          {m.name !== m.id && <span className="truncate font-mono text-xs text-muted-foreground">{m.id}</span>}
                        </span>
                        {m.free === true && <Badge variant="secondary">Free</Badge>}
                      </label>
                    </li>
                  ))}
                  {shown.length === 0 && <li className="px-3 py-2 text-sm text-muted-foreground">No models match.</li>}
                </ul>
                {truncated && (
                  <p className="m-0 text-xs text-muted-foreground">Showing the first part of a long list. Search to narrow it.</p>
                )}
                <p className="m-0 text-xs text-muted-foreground">
                  New models start unverified for zero retention. Usage is billed by the provider to this key;
                  SunRoute lists these models at price 0.
                </p>
                <div>
                  <ActionButton
                    type="button"
                    pending={busy === "add"}
                    pendingLabel="Adding"
                    disabled={picked.size === 0 || busy !== null}
                    onClick={add}
                  >
                    <CheckIcon data-icon="inline-start" />
                    {picked.size === 0 ? "Add" : `Add ${picked.size} ${picked.size === 1 ? "model" : "models"}`}
                  </ActionButton>
                </div>
              </>
            )}
          </section>
        )}

        {s.demoMode === false && !operatorToken && (
          <p role="status" className="m-0 text-xs text-muted-foreground">
            This gateway needs its operator token. Enter it in Account first.
          </p>
        )}
        {error && (
          <Alert variant="destructive" role="alert">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        )}
      </CardContent>
    </Card>
  );
}
