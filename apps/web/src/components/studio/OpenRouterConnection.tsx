"use client";

import { useEffect, useState, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { PRIVACY_SETTING, fetchModels } from "./openRouterApi";
import { forgetOpenRouterKey, loadOpenRouterKey, saveOpenRouterKey } from "./openRouterKeyStore";

/** Enter the OpenRouter key once. Chat itself lives in the Chat tab. */
export function OpenRouterConnection({ saved, onConnection, onForget, onChat }: {
  saved: boolean;
  onConnection: (count: number | null) => void;
  onForget: () => void;
  onChat: () => void;
}) {
  const [key, setKey] = useState("");
  const [count, setCount] = useState<number | null>(null);
  const [busy, setBusy] = useState<"catalog" | "disconnect" | null>("catalog");
  const [error, setError] = useState("");

  // Restore a saved key so a returning user sees they are connected.
  useEffect(() => {
    let active = true;
    void (async () => {
      try {
        const stored = await loadOpenRouterKey();
        if (!active || !stored) return;
        setKey(stored);
        const models = await fetchModels(stored, false);
        const free = models.filter((m) => m.status === "free").length;
        if (active) { setCount(free); onConnection(free); }
      } catch (err) {
        if (!active) return;
        const message = err instanceof Error ? err.message : "Could not restore the OpenRouter connection";
        setError(message);
        if (message.includes("rejected this API key")) {
          await forgetOpenRouterKey().catch(() => undefined);
          if (active) setKey("");
        }
      } finally {
        if (active) setBusy(null);
      }
    })();
    return () => { active = false; };
  }, [onConnection]);

  async function connect(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const secret = key.trim();
    if (!secret || busy) return;
    setBusy("catalog");
    setError("");
    try {
      const models = await fetchModels(secret, false);
      try {
        await saveOpenRouterKey(secret);
      } catch {
        setError("Connected for this tab, but the browser couldn’t save the key. Use localhost or HTTPS with browser storage enabled.");
      }
      const free = models.filter((m) => m.status === "free").length;
      setCount(free);
      onConnection(free);
    } catch (err) {
      setCount(null);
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
      window.localStorage.removeItem(PRIVACY_SETTING);
      setKey("");
      setCount(null);
      onForget();
    } catch {
      setError("Couldn’t remove the saved key from this browser. Try disconnecting again.");
    } finally {
      setBusy(null);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Connect OpenRouter</CardTitle>
        <CardDescription>Connect your account once, then choose a free model in Chat.</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4">
        <form onSubmit={connect} className="grid gap-3">
          <label className="grid gap-2 text-sm">
            OpenRouter API key
            <Input type="password" autoComplete="off" spellCheck={false} required maxLength={128}
              value={key} disabled={!!busy} onChange={(event) => { setKey(event.target.value); setCount(null); setError(""); }} />
          </label>
          <div className="flex flex-wrap gap-2">
            <Button type="submit" disabled={!key.trim() || !!busy}>
              {busy === "catalog" ? "Finding models…" : count !== null ? "Refresh models" : "Connect"}
            </Button>
            {(key || saved) && <Button type="button" variant="outline" disabled={!!busy} onClick={() => void disconnect()}>Disconnect</Button>}
            {count !== null && <Button type="button" variant="ghost" onClick={onChat}>Open Chat</Button>}
          </div>
          {count !== null && <p role="status" className="m-0 text-sm text-muted-foreground">Connected · {count} free chat models available.</p>}
          <p className="m-0 text-xs text-muted-foreground">The key is saved encrypted in this browser and reused when you return. Disconnect removes it.</p>
        </form>
        {error && <p role="alert" className="m-0 text-sm text-destructive">{error}</p>}
      </CardContent>
    </Card>
  );
}
