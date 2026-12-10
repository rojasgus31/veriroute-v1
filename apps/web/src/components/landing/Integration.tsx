"use client";

import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Check, Copy } from "lucide-react";
import { cn } from "@/lib/utils";

const snippets = {
  sdk: {
    label: "Your existing code",
    file: "chat.ts",
    code: `import OpenAI from "openai";

const client = new OpenAI({
  baseURL: "https://<your-solroute-host>/v1",
  apiKey: process.env.SOLROUTE_KEY,
});

const reply = await client.chat.completions.create({
  model: "<model-id>",
  messages: [{ role: "user", content: "Audit treasury multisig diff" }],
});`,
  },
  mcp: {
    label: "Your editor",
    file: "terminal",
    code: `$ cargo run -p app-mcp
→ server ready
→ 4 checked tools available

Point Cursor or Claude at the local binary and call
the same checked providers from your editor.`,
  },
} as const;

type Key = keyof typeof snippets;

export function Integration() {
  const [tab, setTab] = useState<Key>("sdk");
  const [copied, setCopied] = useState(false);
  const current = snippets[tab];

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(current.code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      /* clipboard unavailable: the code stays selectable */
    }
  };

  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-10">
      <div className="min-w-0">
        <p className="m-0 max-w-[30rem] text-[17px] leading-[1.6] text-[var(--ink-text-2)]">
          If your code already calls OpenAI, swap the address it points at. The checks run on every
          request from then on.
        </p>

        <div role="tablist" aria-label="How to connect" className="mt-8 inline-flex rounded-[var(--radius-control)] border border-[var(--ink-hair-strong)] p-1">
          {(Object.keys(snippets) as Key[]).map((k) => (
            <button
              key={k}
              role="tab"
              type="button"
              aria-selected={tab === k}
              onClick={() => setTab(k)}
              className={cn(
                "relative rounded-[6px] border border-transparent bg-transparent px-4 py-2 text-[14px] font-medium outline-none transition-colors duration-200",
                tab === k ? "text-[var(--ink-text)]" : "text-[var(--ink-text-2)] hover:text-[var(--ink-text)]",
              )}
            >
              {tab === k && (
                <motion.span
                  layoutId="integration-tab"
                  className="absolute inset-0 rounded-[6px] bg-[var(--ink-raised)]"
                  transition={{ duration: 0.3, ease: [0.16, 1, 0.3, 1] }}
                />
              )}
              <span className="relative">{snippets[k].label}</span>
            </button>
          ))}
        </div>
      </div>

      <div className="min-w-0">
        <div className="overflow-hidden rounded-[10px] border border-[var(--ink-hair-strong)] bg-[var(--ink-canvas)]">
          <div className="flex h-12 items-center justify-between border-b border-[var(--ink-hair)] px-4">
            <span className="font-mono text-[12.5px] text-[var(--ink-text-2)]">{current.file}</span>
            <button
              type="button"
              onClick={copy}
              className="press inline-flex h-8 items-center gap-2 rounded-[6px] border border-transparent bg-transparent px-2.5 text-[13px] text-[var(--ink-text-2)] transition-colors duration-200 hover:bg-[var(--ink-raised)] hover:text-[var(--ink-text)]"
            >
              <AnimatePresence mode="wait" initial={false}>
                <motion.span
                  key={copied ? "done" : "copy"}
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.14 }}
                  className="inline-flex items-center gap-2"
                >
                  {copied ? (
                    <Check className="size-4 text-[var(--ink-accent)]" strokeWidth={2} aria-hidden="true" />
                  ) : (
                    <Copy className="size-4" strokeWidth={1.8} aria-hidden="true" />
                  )}
                  {copied ? "Copied" : "Copy"}
                </motion.span>
              </AnimatePresence>
            </button>
          </div>
          <AnimatePresence mode="wait" initial={false}>
            <motion.pre
              key={tab}
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.2, ease: [0.16, 1, 0.3, 1] }}
              className="overflow-x-auto p-5 font-mono text-[13.5px] leading-7 text-[var(--ink-text-2)]"
            >
              <code>{current.code}</code>
            </motion.pre>
          </AnimatePresence>
        </div>
      </div>
    </div>
  );
}
