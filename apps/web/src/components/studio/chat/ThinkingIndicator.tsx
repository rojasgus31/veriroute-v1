"use client";

import { useEffect, useState } from "react";
import { BotIcon } from "lucide-react";
import { Avatar, AvatarFallback } from "@/components/ui/avatar";

/** Above this, the request has been in flight a while and the status says so. */
const ROUTING_MS = 1500;

/**
 * Shown while a request is in flight. It mounts when the send starts, so the timer is the
 * real elapsed time. The label changes once the request has been out for a moment.
 * Only the progress bar moves; the text stays still.
 */
export function ThinkingIndicator({ model }: { model: string }) {
  const [startedAt] = useState(() => Date.now());
  const [now, setNow] = useState(startedAt);

  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 100);
    return () => window.clearInterval(t);
  }, []);

  const elapsed = (now - startedAt) / 1000;
  const label =
    now - startedAt < ROUTING_MS
      ? "Routing to the most trusted ready provider"
      : `Waiting for ${model} to reply`;

  return (
    <div className="flex gap-3 duration-300 animate-in fade-in-0 slide-in-from-bottom-1">
      <Avatar className="mt-0.5 size-8 bg-muted">
        <AvatarFallback className="bg-transparent text-primary">
          <BotIcon className="size-4" />
        </AvatarFallback>
      </Avatar>
      <div aria-busy="true" className="grid min-w-0 max-w-md flex-1 grid-cols-[minmax(0,1fr)] gap-3 rounded-xl border bg-card px-4 py-4">
        <div className="flex items-center justify-between gap-3">
          <span role="status" className="min-w-0 text-sm text-foreground">
            {label}
          </span>
          <span aria-hidden className="shrink-0 font-mono text-xs tabular-nums text-muted-foreground">
            {elapsed.toFixed(1)}s
          </span>
        </div>
        <div aria-hidden className="relative h-1 overflow-hidden rounded-full bg-muted">
          <span className="chat-sweep absolute inset-y-0 left-0 w-1/3 rounded-full bg-primary" />
        </div>
        <div aria-hidden className="grid gap-2">
          <span className="chat-shimmer h-3 w-11/12" />
          <span className="chat-shimmer h-3 w-3/5" />
        </div>
      </div>
    </div>
  );
}
